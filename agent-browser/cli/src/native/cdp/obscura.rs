use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::Duration;

use super::discovery::wait_for_cdp;
use crate::native::browser_process::{self, ChildOutput, LaunchFailure};

const OBSCURA_STARTUP_TIMEOUT: Duration = Duration::from_secs(10);
const OBSCURA_POLL_INTERVAL: Duration = Duration::from_millis(100);
const OBSCURA_DISCOVERY_TIMEOUT: Duration = Duration::from_millis(500);

pub struct ObscuraProcess {
    child: Child,
    pub ws_url: String,
    output: ChildOutput,
}

impl ObscuraProcess {
    #[cfg(test)]
    pub(crate) fn for_test(mut child: Child, ws_url: String) -> Self {
        let output = ChildOutput::capture(&mut child);
        Self {
            child,
            ws_url,
            output,
        }
    }

    pub fn has_exited(&mut self) -> bool {
        self.child.try_wait().ok().flatten().is_some()
    }

    pub fn kill(&mut self) {
        browser_process::kill_process_tree(&mut self.child);
    }
}

impl Drop for ObscuraProcess {
    fn drop(&mut self) {
        self.kill();
    }
}

#[derive(Default)]
pub struct ObscuraLaunchOptions {
    pub executable_path: Option<String>,
    pub proxy: Option<String>,
    pub port: Option<u16>,
    /// Run Obscura with `--stealth` (privacy-first consistent browser
    /// fingerprint and tracker blocking). Requires a stealth-enabled engine build.
    pub stealth: bool,
}

/// Obscura's stealth mode is opt-in via the `AGENT_BROWSER_OBSCURA_STEALTH`
/// environment variable. Accepts `1`, `true`, `yes`, or `on`.
pub fn stealth_from_env() -> bool {
    std::env::var("AGENT_BROWSER_OBSCURA_STEALTH")
        .map(|v| stealth_flag_enabled(&v))
        .unwrap_or(false)
}

fn stealth_flag_enabled(value: &str) -> bool {
    matches!(
        value.trim().to_ascii_lowercase().as_str(),
        "1" | "true" | "yes" | "on"
    )
}

fn build_obscura_serve_args(port: u16, proxy: Option<&str>, stealth: bool) -> Vec<String> {
    let mut args = vec![
        "serve".to_string(),
        "--host".to_string(),
        "127.0.0.1".to_string(),
        "--port".to_string(),
        port.to_string(),
    ];

    if let Some(proxy) = proxy {
        args.push("--proxy".to_string());
        args.push(proxy.to_string());
    }

    if stealth {
        args.push("--stealth".to_string());
    }

    args
}

pub fn find_obscura() -> Option<PathBuf> {
    #[cfg(windows)]
    {
        if let Ok(output) = Command::new("where").arg("obscura").output() {
            if output.status.success() {
                let path = String::from_utf8_lossy(&output.stdout)
                    .lines()
                    .next()
                    .unwrap_or("")
                    .trim()
                    .to_string();
                if !path.is_empty() {
                    return Some(PathBuf::from(path));
                }
            }
        }
    }

    if let Some(home) = std::env::home_dir() {
        let candidates = [
            home.join(".obscura/obscura.exe"),
            home.join(".cargo/bin/obscura.exe"),
        ];
        for c in &candidates {
            if c.exists() {
                return Some(c.clone());
            }
        }
    }

    None
}

pub async fn launch_obscura(options: &ObscuraLaunchOptions) -> Result<ObscuraProcess, String> {
    let binary_path = match &options.executable_path {
        Some(p) => PathBuf::from(p),
        None => find_obscura().ok_or(
            "engine_not_installed: Obscura not found. Install it from https://github.com/h4ckf0r0day/obscura or use --executable-path.",
        )?,
    };

    let (process, _) = browser_process::launch_with_fresh_port(options.port, |port| {
        launch_on_port(&binary_path, port, options)
    })
    .await?;
    Ok(process)
}

async fn launch_on_port(
    binary_path: &Path,
    port: u16,
    options: &ObscuraLaunchOptions,
) -> Result<ObscuraProcess, LaunchFailure> {
    let mut command = Command::new(binary_path);
    command
        .args(build_obscura_serve_args(
            port,
            options.proxy.as_deref(),
            options.stealth,
        ))
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    browser_process::own_process_group(&mut command);
    let mut child = command
        .spawn()
        .map_err(|error| browser_process::spawn_failure("Obscura", binary_path, error))?;

    let output = ChildOutput::capture(&mut child);
    let mut process = ObscuraProcess {
        child,
        ws_url: String::new(),
        output,
    };
    process.ws_url = wait_for_cdp(
        "Obscura",
        &mut process.child,
        port,
        &process.output,
        OBSCURA_STARTUP_TIMEOUT,
        OBSCURA_POLL_INTERVAL,
        OBSCURA_DISCOVERY_TIMEOUT,
    )
    .await?;
    Ok(process)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    async fn missing_explicit_binary_reports_launch_error() {
        let dir = tempfile::tempdir().unwrap();
        let error = launch_obscura(&ObscuraLaunchOptions {
            executable_path: Some(
                dir.path()
                    .join("missing-obscura")
                    .to_string_lossy()
                    .into_owned(),
            ),
            ..Default::default()
        })
        .await
        .err()
        .expect("missing explicit executable must fail");
        assert!(error.contains("engine_not_installed"), "{error}");
        assert!(error.contains("missing-obscura"), "{error}");
    }

    #[test]
    fn test_default_options() {
        let opts = ObscuraLaunchOptions::default();
        assert!(opts.executable_path.is_none());
        assert!(opts.proxy.is_none());
        assert!(opts.port.is_none());
        assert!(!opts.stealth);
    }

    #[test]
    fn test_build_obscura_serve_args_minimal() {
        let args = build_obscura_serve_args(9222, None, false);

        assert_eq!(
            args,
            vec![
                "serve".to_string(),
                "--host".to_string(),
                "127.0.0.1".to_string(),
                "--port".to_string(),
                "9222".to_string(),
            ]
        );
    }

    #[test]
    fn test_build_obscura_serve_args_with_proxy() {
        let args = build_obscura_serve_args(9333, Some("http://127.0.0.1:8080"), false);

        assert_eq!(
            args,
            vec![
                "serve".to_string(),
                "--host".to_string(),
                "127.0.0.1".to_string(),
                "--port".to_string(),
                "9333".to_string(),
                "--proxy".to_string(),
                "http://127.0.0.1:8080".to_string(),
            ]
        );
    }

    #[test]
    fn test_build_obscura_serve_args_with_stealth() {
        let args = build_obscura_serve_args(9222, None, true);

        assert_eq!(
            args,
            vec![
                "serve".to_string(),
                "--host".to_string(),
                "127.0.0.1".to_string(),
                "--port".to_string(),
                "9222".to_string(),
                "--stealth".to_string(),
            ]
        );
    }

    #[test]
    fn test_stealth_flag_enabled_parsing() {
        for v in ["1", "true", "TRUE", "yes", "on", " on "] {
            assert!(stealth_flag_enabled(v), "{v:?} should enable stealth");
        }
        for v in ["0", "false", "no", "off", ""] {
            assert!(!stealth_flag_enabled(v), "{v:?} should not enable stealth");
        }
    }
}
