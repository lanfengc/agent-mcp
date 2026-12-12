use agent_desktop_core::{AppError, commands::press::supports_background_key};

use super::safety::denied;
use crate::cli::Commands;
use crate::cli_args::session::SessionAction;

pub(super) fn check(cmd: &Commands) -> Result<(), AppError> {
    use Commands::*;
    let allowed = match cmd {
        Batch(args) => return crate::batch::preparation::check_entries(&args.commands_json, check),
        ListApps(_) | ListWindows(_) | ListDisplays | ListSurfaces(_) | ListNotifications(_)
        | Snapshot(_) | Find(_) | Get(_) | Is(_) | Screenshot(_) | Wait(_) | Status | Version
        | Skills(_) | Trace(_) => true,
        Permissions(args) => !args.request,
        Restore(args) => args.window_id.as_deref().is_some_and(|id| !id.is_empty()),
        Session(args) => !matches!(&args.action, SessionAction::Start(start) if start.cursor),
        Click(_) | SetValue(_) | Clear(_) | Type(_) | Select(_) | Toggle(_) | Check(_)
        | Uncheck(_) | Expand(_) | Collapse(_) | Scroll(_) | ScrollTo(_) => true,
        Press(args) => {
            args.window_id.is_some()
                && match (&args.combo, &args.text) {
                    (Some(key), None) => supports_background_key(key),
                    (None, Some(text)) => {
                        args.receiver_hwnd
                            .as_deref()
                            .is_some_and(|id| !id.is_empty())
                            && !text.contains(['\u{3}', '\u{16}', '\u{18}'])
                    }
                    _ => false,
                }
        }
        MouseClick(args) => {
            args.background.window_id.is_some()
                && !args.background.restore_minimized
                && !args.background.cursor_fallback
                && args.modifiers.is_empty()
        }
        MouseMove(args) => args.window_id.is_some(),
        MouseWheel(args) => args.background.window_id.is_some() && args.modifiers.is_empty(),
        Hover(args) => args.window_id.is_some(),
        HoverClick(_) | MenuSelect(_) => true,
        Drag(args) => args.target.window_id.is_some(),
        _ => false,
    };
    if allowed {
        return Ok(());
    }
    let suggestion = match cmd {
        Press(_) => {
            "Use --window-id with a bare named key, or --text with a verified --receiver-hwnd. Clipboard control characters are blocked."
        }
        Restore(_) => "Use restore --window-id with the exact window from list-windows.",
        MouseClick(_) | MouseMove(_) | MouseWheel(_) | Hover(_) | Drag(_) => {
            "Use --window-id without cursor fallback, window restore or modifiers."
        }
        _ => "Observe the window or ask the user to perform this step.",
    };
    Err(denied(
        format!("AGENT_DESKTOP_BACKGROUND_ONLY refuses '{}'", cmd.name()),
        suggestion,
    ))
}
