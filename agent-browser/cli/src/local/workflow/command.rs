use serde_json::Value;

use crate::commands::ParseError;
use crate::flags::{clean_args, try_parse_flags, Flags};

const MAX_ARGC: usize = 64;
const MAX_BYTES: usize = 64 * 1024;

pub(super) fn parse_argv(value: &Value) -> Result<Vec<String>, &'static str> {
    let args = value
        .as_array()
        .filter(|args| !args.is_empty() && args.len() <= MAX_ARGC)
        .ok_or("Command must be an array of one to 64 strings")?;
    let mut bytes = 0;
    let mut parsed = Vec::with_capacity(args.len());
    for arg in args {
        let arg = arg
            .as_str()
            .ok_or("Command arguments must all be strings")?;
        bytes += arg.len();
        if bytes > MAX_BYTES {
            return Err("Command arguments exceed 64 KiB");
        }
        parsed.push(arg.to_string());
    }
    Ok(parsed)
}

pub(crate) fn validate_command(args: &[String]) -> Result<(), String> {
    let flags = try_parse_flags(&[])
        .map_err(|_| "Cannot read browser command configuration".to_string())?;
    validate_with_flags(args, &flags)
}

pub(super) fn validate_with_flags(args: &[String], flags: &Flags) -> Result<(), String> {
    let Some(command) = args.first().map(String::as_str) else {
        return Err("Missing browser command".into());
    };
    if args.len() > MAX_ARGC || args.iter().map(String::len).sum::<usize>() > MAX_BYTES {
        return Err("Command exceeds the argument limit".into());
    }
    if args.iter().any(|arg| arg.contains('\0')) {
        return Err("Command arguments cannot contain NUL characters".into());
    }
    if clean_args(args).as_slice() != args
        || args.iter().take_while(|arg| *arg != "--").any(|arg| {
            matches!(
                arg.as_str(),
                "--stdin" | "--help" | "-h" | "--version" | "-V"
            )
        })
    {
        return Err("Global options and stdin are unavailable in workflow commands".into());
    }
    if !matches!(
        command,
        "open"
            | "goto"
            | "navigate"
            | "back"
            | "forward"
            | "reload"
            | "click"
            | "dblclick"
            | "fill"
            | "type"
            | "press"
            | "key"
            | "hover"
            | "focus"
            | "check"
            | "uncheck"
            | "select"
            | "scroll"
            | "scrollintoview"
            | "scrollinto"
            | "snapshot"
            | "get"
            | "is"
            | "wait"
            | "eval"
            | "tab"
            | "frame"
            | "window"
            | "dialog"
    ) {
        return Err("Command is outside the page-action allowlist".into());
    }
    validate_arguments(command, &args[1..])?;
    let parsed = crate::commands::parse_batch_command(args, flags).map_err(parse_error)?;
    match parsed["action"].as_str() {
        Some("launch") => Err("Workflow navigation requires a URL".into()),
        Some("cdp_url" | "waitfordownload") => {
            Err("Command is outside the page-action allowlist".into())
        }
        Some("evaluate")
            if parsed["script"]
                .as_str()
                .is_none_or(|script| script.trim().is_empty()) =>
        {
            Err("Eval requires page JavaScript".into())
        }
        Some(_) => Ok(()),
        None => Err("Command parser returned no page action".into()),
    }
}

fn parse_error(error: ParseError) -> String {
    match error {
        ParseError::UnknownCommand { .. } => "Unknown browser command".into(),
        ParseError::UnknownSubcommand { .. } => "Unknown browser subcommand or option".into(),
        ParseError::MissingArguments { usage, .. } => format!("Missing arguments for {usage}"),
        ParseError::InvalidValue { usage, .. } => format!("Invalid arguments for {usage}"),
        ParseError::InvalidSessionName { .. } => "Invalid workspace session name".into(),
    }
}

fn validate_arguments(command: &str, args: &[String]) -> Result<(), String> {
    let words = args.iter().map(String::as_str).collect::<Vec<_>>();
    let valid = match command {
        "get" => {
            let count = match words.first() {
                Some(&("title" | "url")) => 1,
                Some(&"attr") => 3,
                Some(&("text" | "html" | "value" | "count" | "box" | "styles")) => 2,
                _ => return Err("Unsupported get subcommand".into()),
            };
            words.len() == count
        }
        "is" => words.len() == 2,
        "press" | "key" => matches!(&words[..], [_] | ["--", _]),
        "tab" => validate_tab(&words),
        "window" => words == ["new"],
        "dialog" => matches!(
            &words[..],
            ["accept" | "dismiss" | "status"] | ["accept", _] | ["accept", "--", _]
        ),
        "wait" => validate_wait(&words),
        "scroll" => validate_scroll(&words),
        _ => true,
    };
    if valid {
        Ok(())
    } else {
        Err(format!("Invalid {command} arguments"))
    }
}

fn validate_tab(words: &[&str]) -> bool {
    match words {
        []
        | ["list"]
        | ["close"]
        | ["close", _]
        | ["close", "--", _]
        | ["keep", _]
        | ["keep", _, _]
        | ["keep", "--", _, _] => true,
        ["new", rest @ ..] => {
            let mut label = false;
            let mut url = false;
            let mut words = rest.iter();
            while let Some(word) = words.next() {
                match *word {
                    "--label" if !label => {
                        if words.next().is_none_or(|value| value.starts_with("--")) {
                            return false;
                        }
                        label = true;
                    }
                    "--" => return !url && words.len() == 1,
                    value if !value.starts_with('-') && !url => url = true,
                    _ => return false,
                }
            }
            true
        }
        ["--", _] => true,
        [word] => !word.starts_with('-') && *word != "keep",
        _ => false,
    }
}

fn validate_wait(words: &[&str]) -> bool {
    let mut timeout = false;
    let mut state = false;
    let mut condition = false;
    let mut selector = false;
    let mut args = words.iter();
    while let Some(arg) = args.next() {
        match *arg {
            "--timeout" if !timeout => {
                if args
                    .next()
                    .is_none_or(|value| value.parse::<u64>().is_err())
                {
                    return false;
                }
                timeout = true;
            }
            "--state" if !state => {
                if args.next().is_none() {
                    return false;
                }
                state = true;
            }
            "--url" | "-u" | "--load" | "-l" | "--fn" | "-f" | "--text" | "-t" if !condition => {
                if args.next().is_none_or(|value| value.starts_with("--")) {
                    return false;
                }
                condition = true;
            }
            value if !value.starts_with('-') && !selector => selector = true,
            _ => return false,
        }
    }
    selector ^ condition && (!state || selector)
}

fn validate_scroll(words: &[&str]) -> bool {
    let mut position = 0;
    let mut selector = false;
    let mut literal = false;
    let mut args = words.iter();
    while let Some(value) = args.next() {
        match (*value, literal) {
            ("--", false) => literal = true,
            ("--selector" | "-s", false) if !selector => {
                if args.next().is_none() {
                    return false;
                }
                selector = true;
            }
            ("up" | "down" | "left" | "right", _) if position == 0 => position += 1,
            (amount, _) if position == 1 && amount.parse::<i32>().is_ok() => position += 1,
            _ => return false,
        }
    }
    true
}

pub(super) fn confirmation_id(error: &str) -> Option<&str> {
    let id = error.strip_prefix("confirmation_required: ")?;
    let digits = id.strip_prefix('r')?;
    (matches!(digits.len(), 1..=6)
        && digits.bytes().all(|byte| byte.is_ascii_digit())
        && (digits == "0" || !digits.starts_with('0')))
    .then_some(id)
}

pub(super) fn failure_code(error: &str) -> &'static str {
    if error.starts_with("confirmation_required: ") {
        return "confirmation_required";
    }
    match error {
        "workspace_handed_off" => "workspace_handed_off",
        "workspace_not_isolated" => "workspace_not_isolated",
        "workspace_unavailable" => "workspace_unavailable",
        "confirmation_required" => "confirmation_required",
        "outcome_unknown" => "outcome_unknown",
        "timeout" => "timeout",
        "action_denied" => "action_denied",
        "policy_denied" => "policy_denied",
        "stale_ref" => "stale_ref",
        "option_not_found" => "option_not_found",
        "ambiguous" => "ambiguous",
        "invalid_args" => "invalid_args",
        _ => "command_failed",
    }
}
