use crate::commands::Ctx;
use crate::error::{AppError, Result};
use serde_json::{Value, json};

#[path = "upstream_bridge_http.rs"]
mod http;

pub fn input_unicode(
    ctx: &Ctx<'_>,
    text: &str,
    target: Option<&str>,
    clear: bool,
) -> Result<Value> {
    ctx.check_write("input")?;
    if text.is_empty() {
        return Err(AppError::invalid("text cannot be empty"));
    }
    let token = configured_token()?;
    let payload = json!({
        "action": "input",
        "text": text,
        "target": "",
        "clear": clear,
    });
    let mut result = http::request(ctx, "/action", Some(&payload), Some(&token))?;
    if let Some(target) = target {
        result["target"] = json!(target);
    }
    result["verify"] = json!("Take a fresh snapshot to confirm the text reached the focused field");
    Ok(result)
}

pub fn preflight_input(ctx: &Ctx<'_>) -> Result<()> {
    let token = configured_token()?;
    let response = http::request(ctx, "/snapshot", None, Some(&token))?;
    if !response.get("nodes").is_some_and(Value::is_array) {
        return Err(AppError::new(
            "BRIDGE_BAD_RESPONSE",
            "Companion preflight has no node array",
        ));
    }
    Ok(())
}

pub fn snapshot(ctx: &Ctx<'_>) -> Result<Value> {
    let token = configured_token()?;
    let result = http::request(ctx, "/snapshot", None, Some(&token))?;
    if !result.get("nodes").is_some_and(Value::is_array) {
        return Err(AppError::new(
            "BRIDGE_BAD_RESPONSE",
            "Companion snapshot has no node array",
        ));
    }
    Ok(result)
}

pub fn health(ctx: &Ctx<'_>) -> Result<bool> {
    let token = match configured_token() {
        Ok(token) => token,
        Err(error) if error.code == "BRIDGE_TOKEN_MISSING" => return Ok(false),
        Err(error) => return Err(error),
    };
    let result = http::request(ctx, "/health", None, Some(&token))?;
    Ok(result.get("ok") == Some(&Value::Bool(true)))
}

fn configured_token() -> Result<String> {
    token_from_env(std::env::var("AGENT_ANDROID_TOKEN").ok())
}

fn token_from_env(value: Option<String>) -> Result<String> {
    let value = value.ok_or_else(|| {
        AppError::new(
            "BRIDGE_TOKEN_MISSING",
            "Optional companion token is not configured",
        )
        .with_suggestion(
            "Use an already enabled ADBKeyboard for Unicode, or explicitly set AGENT_ANDROID_TOKEN",
        )
    })?;
    if !http::valid_token(&value) {
        return Err(AppError::invalid("AGENT_ANDROID_TOKEN format is invalid"));
    }
    Ok(value)
}

#[cfg(test)]
mod tests {
    use super::token_from_env;

    #[test]
    fn token_must_be_explicit_and_valid() {
        let missing = token_from_env(None).unwrap_err();
        assert_eq!(missing.code, "BRIDGE_TOKEN_MISSING");
        assert!(token_from_env(Some("ABC123".into())).is_ok());
        assert!(token_from_env(Some("ABC\r\nHost: bad".into())).is_err());
    }
}
