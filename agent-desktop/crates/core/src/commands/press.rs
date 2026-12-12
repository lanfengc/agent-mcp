use crate::{
    AppError,
    actions::action::Action,
    adapter::PlatformAdapter,
    commands::combo::{ensure_combo_allowed, parse_combo_normalized},
    context::CommandContext,
};
use serde_json::Value;

const UNTARGETED_PRESS_SUGGESTION: &str = "Name the target with --app <name> or --window-id <id>: the key then goes to the element that holds the keyboard focus inside that application, and the application stays in the background where the platform can deliver it there. Use --headed only if the user explicitly asked for it.";

pub struct PressArgs {
    pub combo: Option<String>,
    pub text: Option<String>,
    pub app: Option<String>,
    pub window_id: Option<String>,
    pub receiver_hwnd: Option<String>,
    pub background: bool,
    pub force: bool,
}

pub fn execute(
    args: PressArgs,
    adapter: &dyn PlatformAdapter,
    context: &CommandContext,
) -> Result<Value, AppError> {
    super::helpers::validate_post_action_wait(context)?;
    let combo = args
        .combo
        .as_deref()
        .map(parse_combo_normalized)
        .transpose()?;
    if let (Some(combo), Some(raw)) = (combo.as_ref(), args.combo.as_deref()) {
        ensure_combo_allowed(combo, raw, args.force, adapter)?;
    }
    if combo.is_none() == args.text.is_none() {
        return Err(AppError::invalid_input(
            "Supply exactly one key combo or --text",
        ));
    }
    let policy = context.physical_input_policy();
    let background = args.background
        || args.text.is_some()
        || (args.window_id.is_some()
            && !policy.allow_focus_steal
            && combo.as_ref().is_some_and(auto_background_key));
    if background && args.window_id.is_none() {
        return Err(AppError::invalid_input(
            "Background key and text delivery require --window-id",
        ));
    }
    if args.receiver_hwnd.is_some() && !background {
        return Err(AppError::invalid_input(
            "--receiver-hwnd requires background key or text delivery",
        ));
    }
    if background && policy.is_headed() {
        return Err(AppError::invalid_input(
            "Background key and text delivery require headless mode",
        ));
    }
    if background
        && combo
            .as_ref()
            .is_some_and(|combo| !auto_background_key(combo))
    {
        return Err(AppError::invalid_input(
            "Background key delivery supports bare named keys only",
        ));
    }
    let deadline = crate::Deadline::standard()?;

    let mut pressed_process = None;
    let result = if let Some((expected, window)) = target_app(&args, adapter, deadline)? {
        let lease = adapter.acquire_interaction_lease(deadline)?;
        let live = crate::commands::helpers::revalidate_app_for_mutation(
            adapter,
            &expected,
            lease.deadline(),
        )?;
        let process = crate::commands::helpers::process_identity(&live)?;
        if background {
            let window = window
                .as_ref()
                .ok_or_else(|| AppError::invalid_input("Background input requires --window-id"))?;
            if let Some(text) = args.text.as_deref() {
                adapter.type_text_background(window, text, args.receiver_hwnd.as_deref(), &lease)?
            } else {
                adapter.press_key_background(
                    window,
                    combo
                        .as_ref()
                        .ok_or_else(|| AppError::invalid_input("Missing key combo"))?,
                    args.receiver_hwnd.as_deref(),
                    &lease,
                )?
            }
        } else {
            pressed_process = Some(process.pid);
            if policy.is_headed() {
                match &window {
                    Some(window) => crate::actions::headed_focus::focus_exact_window(
                        window, adapter, context, &lease,
                    )?,
                    None => crate::actions::headed_focus::focus_process_window(
                        process.clone(),
                        &live.name,
                        adapter,
                        context,
                        &lease,
                    )?,
                };
            }
            let combo = combo
                .as_ref()
                .ok_or_else(|| AppError::invalid_input("Missing key combo"))?;
            let keyed = match &window {
                Some(window) if !policy.is_headed() => {
                    adapter.press_key_for_window(window, combo, policy, &lease)
                }
                _ => adapter.press_key_for_app(process.clone(), combo, policy, &lease),
            };
            super::escape_route::settle(keyed, combo, || {
                adapter.close_transient_surface(&process, window.as_ref(), policy, &lease)
            })?
        }
    } else {
        context
            .physical_input_policy()
            .require(
                crate::Effect::FocusSteal,
                "press without --app or --window-id",
            )
            .map_err(|refusal| refusal.with_suggestion(UNTARGETED_PRESS_SUGGESTION))?;
        let lease = adapter.acquire_interaction_lease(deadline)?;
        let handle = crate::adapter::NativeHandle::null();
        adapter.execute_action(
            &handle,
            context.request_base(Action::PressKey(
                combo.ok_or_else(|| AppError::invalid_input("Missing key combo"))?,
            )),
            &lease,
        )?
    };
    crate::cursor_overlay::follow_caret_after_key(adapter, context, pressed_process);
    super::helpers::apply_scoped_post_action_wait(
        serde_json::to_value(result)?,
        args.app,
        args.window_id,
        adapter,
        context,
    )
}

pub fn supports_background_key(raw: &str) -> bool {
    parse_combo_normalized(raw).is_ok_and(|combo| auto_background_key(&combo))
}

fn auto_background_key(combo: &crate::KeyCombo) -> bool {
    combo.modifiers.is_empty()
        && matches!(
            combo.key.as_str(),
            "return"
                | "enter"
                | "escape"
                | "esc"
                | "tab"
                | "space"
                | "delete"
                | "backspace"
                | "forwarddelete"
                | "home"
                | "end"
                | "pageup"
                | "pagedown"
                | "left"
                | "up"
                | "right"
                | "down"
                | "f1"
                | "f2"
                | "f3"
                | "f4"
                | "f5"
                | "f6"
                | "f7"
                | "f8"
                | "f9"
                | "f10"
                | "f11"
                | "f12"
        )
}

fn target_app(
    args: &PressArgs,
    adapter: &dyn PlatformAdapter,
    deadline: crate::Deadline,
) -> Result<Option<(crate::AppInfo, Option<crate::WindowInfo>)>, AppError> {
    if let Some(window_id) = &args.window_id {
        let window = crate::snapshot::resolve_window(
            adapter,
            args.app.as_deref(),
            Some(window_id),
            deadline,
        )?;
        let app = crate::system::app_lookup::resolve_app_owning(&window, adapter, deadline)?;
        return Ok(Some((app, Some(window))));
    }
    args.app
        .as_deref()
        .map(|app| crate::commands::helpers::resolve_app(Some(app), adapter, deadline))
        .transpose()
        .map(|app| app.map(|app| (app, None)))
}

#[cfg(test)]
#[path = "press_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "press_window_tests.rs"]
mod window_tests;

#[cfg(test)]
#[path = "press_background_tests.rs"]
mod background_tests;
