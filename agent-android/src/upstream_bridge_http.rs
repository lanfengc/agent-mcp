use crate::commands::Ctx;
use crate::error::{AppError, Result};
use serde_json::Value;
use std::io::{Read, Write};
use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpStream};
use std::time::Duration;

const CONNECT_TIMEOUT: Duration = Duration::from_secs(3);
const IO_TIMEOUT: Duration = Duration::from_secs(15);
const MAX_REPLY: u64 = 8 * 1024 * 1024;

pub(super) fn request(
    ctx: &Ctx<'_>,
    path: &str,
    payload: Option<&Value>,
    token: Option<&str>,
) -> Result<Value> {
    if !matches!(path, "/health" | "/snapshot" | "/action") {
        return Err(AppError::invalid("Unsupported companion HTTP path"));
    }
    let port = forward(ctx)?;
    let tunnel = Tunnel { ctx, port };
    let address = SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), tunnel.port);
    let mut stream = TcpStream::connect_timeout(&address, CONNECT_TIMEOUT).map_err(|error| {
        AppError::new(
            "BRIDGE_UNREACHABLE",
            format!("Companion connection failed: {error}"),
        )
    })?;
    stream
        .set_read_timeout(Some(IO_TIMEOUT))
        .and_then(|_| stream.set_write_timeout(Some(IO_TIMEOUT)))
        .map_err(|error| {
            AppError::new(
                "BRIDGE_UNREACHABLE",
                format!("Companion socket setup failed: {error}"),
            )
        })?;
    let body = payload
        .map(serde_json::to_vec)
        .transpose()
        .map_err(|error| AppError::invalid(format!("Could not encode companion action: {error}")))?
        .unwrap_or_default();
    if body.len() > 1024 * 1024 {
        return Err(AppError::invalid("Companion action exceeds 1 MiB"));
    }
    let method = if payload.is_some() { "POST" } else { "GET" };
    let mut headers = format!(
        "{method} {path} HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\nContent-Type: application/json\r\nContent-Length: {}\r\n",
        body.len()
    );
    if let Some(token) = token {
        if !valid_token(token) {
            return Err(AppError::invalid("Companion token format is invalid"));
        }
        headers.push_str("X-Agent-Token: ");
        headers.push_str(token);
        headers.push_str("\r\n");
    }
    headers.push_str("\r\n");
    stream
        .write_all(headers.as_bytes())
        .and_then(|_| stream.write_all(&body))
        .map_err(|error| {
            AppError::new(
                "BRIDGE_UNREACHABLE",
                format!("Companion request failed: {error}"),
            )
        })?;
    let mut reply = Vec::new();
    stream
        .take(MAX_REPLY + 1)
        .read_to_end(&mut reply)
        .map_err(|error| {
            AppError::new(
                "BRIDGE_UNREACHABLE",
                format!("Companion response failed: {error}"),
            )
        })?;
    if reply.len() as u64 > MAX_REPLY {
        return Err(AppError::new(
            "BRIDGE_RESPONSE_TOO_LARGE",
            "Companion response exceeded 8 MiB",
        ));
    }
    let split = reply
        .windows(4)
        .position(|bytes| bytes == b"\r\n\r\n")
        .ok_or_else(|| {
            AppError::new("BRIDGE_BAD_RESPONSE", "Companion HTTP headers are missing")
        })?;
    let head = std::str::from_utf8(&reply[..split])
        .map_err(|_| AppError::new("BRIDGE_BAD_RESPONSE", "Companion HTTP headers are invalid"))?;
    let status = head
        .lines()
        .next()
        .and_then(|line| line.split_whitespace().nth(1))
        .and_then(|code| code.parse::<u16>().ok())
        .ok_or_else(|| AppError::new("BRIDGE_BAD_RESPONSE", "Companion HTTP status is invalid"))?;
    if status == 401 {
        return Err(AppError::new(
            "BRIDGE_TOKEN_INVALID",
            "Companion rejected its access token",
        ));
    }
    if !(200..300).contains(&status) {
        return Err(AppError::new(
            "BRIDGE_HTTP_ERROR",
            format!("Companion returned HTTP {status}"),
        ));
    }
    let response: Value = serde_json::from_slice(&reply[split + 4..]).map_err(|error| {
        AppError::new(
            "BRIDGE_BAD_RESPONSE",
            format!("Companion JSON is invalid: {error}"),
        )
    })?;
    if response.get("ok") == Some(&Value::Bool(false)) {
        let detail = response
            .get("error")
            .and_then(Value::as_str)
            .unwrap_or("Companion action failed");
        return Err(AppError::new("BRIDGE_ACTION_FAILED", detail));
    }
    Ok(response)
}

fn forward(ctx: &Ctx<'_>) -> Result<u16> {
    let output = ctx
        .adb
        .run_device(&["forward", "tcp:0", "tcp:8377"], Duration::from_secs(10))?;
    output
        .trim()
        .parse::<u16>()
        .ok()
        .filter(|port| *port > 0)
        .ok_or_else(|| {
            AppError::new(
                "BRIDGE_FORWARD_FAILED",
                "adb did not return a loopback forward port",
            )
        })
}

struct Tunnel<'a> {
    ctx: &'a Ctx<'a>,
    port: u16,
}

impl Drop for Tunnel<'_> {
    fn drop(&mut self) {
        let local = format!("tcp:{}", self.port);
        let _ = self
            .ctx
            .adb
            .run_device(&["forward", "--remove", &local], Duration::from_secs(5));
    }
}

pub(super) fn valid_token(token: &str) -> bool {
    (4..=12).contains(&token.len())
        && token
            .chars()
            .all(|character| character.is_ascii_uppercase() || character.is_ascii_digit())
}

#[cfg(test)]
mod tests {
    use super::valid_token;

    #[test]
    fn token_header_cannot_contain_newlines_or_lowercase() {
        assert!(valid_token("ABC123"));
        assert!(!valid_token("ABC\r\nHost:evil"));
        assert!(!valid_token("abc123"));
    }
}
