use agent_desktop_core::{
    AdapterError, AppError, Deadline, DeliverySemantics, ErrorCode, PlatformAdapter, WindowFilter,
    WindowInfo, commands::batch::BatchCommand, context::CommandContext, refs::refs_store::RefStore,
};
use serde_json::{Map, Value, json};

use crate::cli_args::batch::BatchArgs;

const REFERENCE_COMMANDS: &[&str] = &[
    "click",
    "type",
    "set-value",
    "clear",
    "select",
    "toggle",
    "check",
    "uncheck",
    "expand",
    "collapse",
    "scroll",
    "scroll-to",
];
const WINDOW_COMMANDS: &[&str] = &[
    "mouse-click",
    "mouse-move",
    "mouse-wheel",
    "drag",
    "hover",
    "press",
];

pub(crate) fn commands() -> impl Iterator<Item = &'static str> {
    REFERENCE_COMMANDS
        .iter()
        .chain(WINDOW_COMMANDS)
        .copied()
        .chain(["wait"])
}

pub(crate) fn normalize_target(args: &mut BatchArgs) -> Result<(), AppError> {
    let Some(window_id) = args.target_window.as_deref() else {
        return Ok(());
    };
    validate_window(window_id)?;
    let items = super::preparation::parse_items(&args.commands_json)?;
    if items.is_empty() {
        return Err(AppError::invalid_input(
            "An action plan requires at least one step",
        ));
    }
    let mut steps = Vec::with_capacity(items.len());
    for (index, mut item) in items.into_iter().enumerate() {
        bind(&mut item, window_id)
            .map(|_| ())
            .map_err(|error| super::preparation::located_error(index, &item.command, error))?;
        steps.push(json!({ "command": item.command, "args": item.args }));
    }
    args.commands_json = Value::Array(steps).to_string();
    Ok(())
}

pub(super) fn validate_context(context: &CommandContext) -> Result<(), AppError> {
    let policy = context.physical_input_policy();
    if policy.allow_focus_steal || policy.allow_cursor_move {
        return Err(AdapterError::new(
            ErrorCode::PolicyDenied,
            "A scoped action plan requires headless interaction policy",
        )
        .with_disposition(DeliverySemantics::not_delivered())
        .into());
    }
    Ok(())
}

pub(crate) fn validate_window(window_id: &str) -> Result<(), AppError> {
    if window_id.trim().is_empty() || window_id.chars().any(char::is_control) {
        return Err(AppError::invalid_input(
            "Use a window_id returned by list-windows",
        ));
    }
    Ok(())
}

pub(super) fn pin_window(
    window_id: &str,
    adapter: &dyn PlatformAdapter,
    deadline: Deadline,
) -> Result<WindowInfo, AppError> {
    validate_window(window_id)?;
    let mut windows = adapter
        .list_windows(&WindowFilter::default(), deadline)
        .map_err(not_delivered)?
        .into_iter()
        .filter(|window| window.id == window_id);
    let Some(window) = windows.next() else {
        return Err(not_delivered(AdapterError::new(
            ErrorCode::WindowNotFound,
            "The action plan window is no longer in the window list",
        )));
    };
    if windows.next().is_some() || window.process_instance.as_deref().is_none_or(str::is_empty) {
        return Err(not_delivered(AdapterError::new(
            ErrorCode::AmbiguousTarget,
            "The action plan cannot establish a unique window and process instance",
        )));
    }
    Ok(window)
}

pub(super) fn revalidate_window(
    context: &CommandContext,
    adapter: &dyn PlatformAdapter,
    deadline: Deadline,
) -> Result<(), AppError> {
    if let Some(expected) = context.target_window_identity() {
        let live = adapter
            .resolve_window_strict(expected, deadline)
            .map_err(not_delivered)?;
        if live.id != expected.id
            || live.pid != expected.pid
            || live.process_instance != expected.process_instance
        {
            return Err(not_delivered(AdapterError::new(
                ErrorCode::StaleRef,
                "The action plan window identity changed",
            )));
        }
    }
    Ok(())
}

fn not_delivered(error: AdapterError) -> AppError {
    error
        .with_disposition(DeliverySemantics::not_delivered())
        .into()
}

pub(super) fn bind_and_check_ref(
    item: &mut BatchCommand,
    window_id: &str,
    context: &CommandContext,
) -> Result<(), AppError> {
    if let Some(ref_id) = bind(item, window_id)? {
        let entry = RefStore::for_session(context.session_id())?.load_ref(ref_id)?;
        context.check_ref_window(&entry)?;
    }
    Ok(())
}

pub(crate) fn bind<'a>(
    item: &'a mut BatchCommand,
    window_id: &str,
) -> Result<Option<&'a str>, AppError> {
    validate_window(window_id)?;
    if item.session.is_some() {
        return Err(AppError::invalid_input(
            "Steps cannot change the selected session",
        ));
    }
    let args = item
        .args
        .as_object_mut()
        .ok_or_else(|| AppError::invalid_input("Each action plan step requires an args object"))?;
    reject_broader_input(args)?;
    let command = item.command.as_str();
    if REFERENCE_COMMANDS.contains(&command) {
        return required_ref(args, "ref_id").map(Some);
    }
    if WINDOW_COMMANDS.contains(&command) {
        if args.contains_key("ref_id") {
            return Err(AppError::invalid_input(
                "Use a window coordinate with this scoped step",
            ));
        }
        bind_window(args, window_id)?;
        if command == "press" {
            bind_press(args)?;
        }
        return Ok(None);
    }
    if command == "wait" {
        return bind_wait(args, window_id);
    }
    Err(AppError::invalid_input(
        "Command is unavailable in a scoped action plan",
    ))
}

fn bind_press(args: &mut Map<String, Value>) -> Result<(), AppError> {
    if let Some(text) = args.get("text").and_then(Value::as_str) {
        if args
            .get("receiver_hwnd")
            .and_then(Value::as_str)
            .is_none_or(str::is_empty)
        {
            return Err(AppError::invalid_input(
                "A text press requires a verified receiver_hwnd",
            ));
        }
        if text.contains(['\u{3}', '\u{16}', '\u{18}']) {
            return Err(AppError::invalid_input(
                "A scoped text press excludes clipboard control characters",
            ));
        }
    }
    args.insert("background".to_owned(), Value::Bool(true));
    Ok(())
}

fn reject_broader_input(args: &Map<String, Value>) -> Result<(), AppError> {
    for (flag, value) in args {
        let broader = match flag.as_str() {
            "app" | "from" | "to" => !value.is_null(),
            "force" | "restore_minimized" | "cursor_fallback" => *value != false,
            "modifiers" => !value.as_array().is_some_and(Vec::is_empty),
            _ => false,
        };
        if broader {
            return Err(AppError::invalid_input(format!(
                "{flag} is unavailable in a scoped action plan"
            )));
        }
    }
    Ok(())
}

fn required_ref<'a>(args: &'a Map<String, Value>, field: &str) -> Result<&'a str, AppError> {
    args.get(field)
        .and_then(Value::as_str)
        .filter(|value| !value.is_empty())
        .ok_or_else(|| AppError::invalid_input(format!("A scoped step requires {field}")))
}

fn bind_window(args: &mut Map<String, Value>, window_id: &str) -> Result<(), AppError> {
    if let Some(value) = args.get("window_id")
        && value.as_str() != Some(window_id)
    {
        return Err(AppError::invalid_input(
            "A step cannot target a different window",
        ));
    }
    args.insert("window_id".to_owned(), Value::from(window_id));
    Ok(())
}

fn bind_wait<'a>(
    args: &'a mut Map<String, Value>,
    window_id: &str,
) -> Result<Option<&'a str>, AppError> {
    if args.contains_key("element")
        && args.keys().all(|key| {
            matches!(
                key.as_str(),
                "element" | "predicate" | "value" | "action" | "timeout"
            )
        })
    {
        return required_ref(args, "element").map(Some);
    }
    if args.contains_key("text")
        && args
            .keys()
            .all(|key| matches!(key.as_str(), "text" | "count" | "timeout" | "window_id"))
    {
        bind_window(args, window_id)?;
        return Ok(None);
    }
    Err(AppError::invalid_input(
        "A scoped wait requires an element or window text condition",
    ))
}

#[cfg(test)]
#[path = "act_scope_tests.rs"]
mod tests;
