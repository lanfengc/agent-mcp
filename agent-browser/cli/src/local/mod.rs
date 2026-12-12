//! Local CLI extensions. Only canonical page commands cross the daemon boundary.
mod dispatch;
pub(crate) mod workflow;
pub(crate) mod workspace;

use crate::{print_response_with_opts, Flags, OutputOptions, Response};
use serde_json::Value;
use std::io::Read;
use std::process::exit;

pub(super) use dispatch::dispatch;

pub(super) enum Operation {
    Observe(bool),
    Act(Vec<String>, bool),
    Workflow(Value),
}

impl Operation {
    pub(super) fn parse(args: &[String]) -> Result<Option<Self>, String> {
        match args.first().map(String::as_str) {
            Some("fast-observe" | "fast-act") => {
                let full = match &args[1..] {
                    [] => false,
                    [flag] if flag == "--full" => true,
                    _ => return Err(format!("Usage: {} [--full]", args[0])),
                };
                if args[0] == "fast-observe" {
                    return Ok(Some(Self::Observe(full)));
                }
                let command: Vec<String> = serde_json::from_value(read_json(std::io::stdin())?)
                    .map_err(|_| "fast-act expects a JSON array of command arguments")?;
                workflow::validate_command(&command)?;
                Ok(Some(Self::Act(command, full)))
            }
            Some("workflow") if args.get(1).is_some_and(|a| a == "run") && args.len() == 2 => {
                Ok(Some(Self::Workflow(read_json(std::io::stdin())?)))
            }
            Some("workflow") => Err("Usage: workflow run < plan.json".into()),
            _ => Ok(None),
        }
    }
}

fn read_json(input: impl Read) -> Result<Value, String> {
    const MAX: u64 = 1024 * 1024;
    let mut bytes = Vec::new();
    input
        .take(MAX + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| "Cannot read JSON on stdin")?;
    if bytes.len() as u64 > MAX {
        return Err("Input exceeds 1 MiB".into());
    }
    serde_json::from_slice(bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&bytes)).map_err(|e| {
        format!(
            "Invalid JSON on stdin at line {}, column {}",
            e.line(),
            e.column()
        )
    })
}

/// All session selection stays explicit. A workspace close uses the regular
/// policy-aware close path and unregisters only on a confirmed success.
pub(super) fn prepare(args: &mut Vec<String>, flags: &mut Flags) -> Result<bool, String> {
    let workspace = args.first().is_some_and(|name| name == "workspace");
    if workspace {
        let op = match args.get(1).map(String::as_str) {
            Some(op @ ("list" | "create" | "switch" | "handoff" | "resume" | "close"))
                if args.len() == 2 =>
            {
                op
            }
            _ => return Err("Usage: workspace list|create|switch|handoff|resume|close".into()),
        };
        if op != "list" && flags.session_source != "--session" {
            return Err("Specify the workspace explicitly with --session NAME".into());
        }
        if op != "close" {
            let data = workspace::manage(&flags.session, op)?;
            finish(flags, Some(data), None);
        }
        if !workspace::registered(&flags.session)? {
            return Err("Workspace is not registered".into());
        }
        *args = vec!["close".into()];
    }
    if let Some(session) = workspace::registered_session(&flags.session)? {
        flags.session = session;
        if flags.restore_uses_session {
            flags.restore = Some(flags.session.clone());
        }
    }
    Ok(workspace)
}

pub(super) fn finish_confirmed_close(flags: &Flags, response: &Response) {
    if response.success
        && response
            .data
            .as_ref()
            .is_some_and(|d| d["workspaceClosed"] == true)
    {
        crate::clear_closed_session(&flags.session);
        forget(flags);
    }
}

pub(super) fn forget(flags: &Flags) {
    if let Err(error) = workspace::manage(&flags.session, "forget") {
        fail(
            format!("Browser closed, but workspace registration remains. {error}"),
            flags,
        );
    }
}

pub(super) fn fail(error: String, flags: &Flags) -> ! {
    finish(flags, None, Some(error))
}

fn finish(flags: &Flags, data: Option<Value>, error: Option<String>) -> ! {
    let response = Response {
        success: error.is_none(),
        data,
        error,
        code: None,
        warning: None,
        recorded: None,
    };
    let mut options = OutputOptions::from_flags(flags);
    // A failed composite command can still have completed steps. Keep their
    // results together with the error, including outside JSON mode.
    options.json |= !response.success && response.data.is_some();
    print_response_with_opts(&response, None, &options);
    exit(i32::from(!response.success))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn input_is_bounded_and_errors_omit_payloads() {
        assert_eq!(read_json(&b"\xef\xbb\xbf[1]"[..]).unwrap(), json!([1]));
        assert!(!read_json("secret".as_bytes())
            .unwrap_err()
            .contains("secret"));
        assert!(read_json(std::io::repeat(0)).unwrap_err().contains("1 MiB"));
    }
}
