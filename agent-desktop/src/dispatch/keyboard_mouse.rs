use agent_desktop_core::{
    AppError, PlatformAdapter,
    commands::{
        helpers, hover as hover_command, hover_click as hover_click_command,
        key_down as key_down_command, key_up as key_up_command, menu_select as menu_select_command,
        mouse_click as mouse_click_command,
        mouse_click_background as mouse_click_background_command, mouse_down as mouse_down_command,
        mouse_move as mouse_move_command, mouse_up as mouse_up_command, press as press_command,
    },
    context::CommandContext,
};
use serde_json::Value;

use crate::cli_args::actions::{
    HoverArgs, HoverClickArgs, KeyComboArgs, MenuSelectArgs, MouseClickArgs, MouseMoveArgs,
    MousePointArgs, PressArgs,
};
use crate::dispatch::parse::{parse_modifiers, parse_mouse_button, parse_xy, parse_xy_opt};

const MAX_CAPTURE_AGE_ENV: &str = "AGENT_DESKTOP_MAX_CAPTURE_AGE_MS";
const DEFAULT_MAX_CAPTURE_AGE_MS: u64 = 10_000;
const MAX_CAPTURE_AGE_LIMIT_MS: u64 = 86_400_000;

pub(super) fn press(
    args: PressArgs,
    adapter: &dyn PlatformAdapter,
    context: &CommandContext,
) -> Result<Value, AppError> {
    press_command::execute(
        press_command::PressArgs {
            combo: args.combo,
            text: args.text,
            app: args.app,
            window_id: args.window_id,
            receiver_hwnd: args.receiver_hwnd,
            background: args.background,
            force: args.force,
        },
        adapter,
        context,
    )
}

pub(super) fn key_down(
    args: KeyComboArgs,
    adapter: &dyn PlatformAdapter,
) -> Result<Value, AppError> {
    key_down_command::execute(
        key_down_command::KeyDownArgs {
            combo: args.combo,
            force: args.force,
        },
        adapter,
    )
}

pub(super) fn key_up(args: KeyComboArgs, adapter: &dyn PlatformAdapter) -> Result<Value, AppError> {
    key_up_command::execute(
        key_up_command::KeyUpArgs {
            combo: args.combo,
            force: args.force,
        },
        adapter,
    )
}

pub(super) fn hover(
    args: HoverArgs,
    adapter: &dyn PlatformAdapter,
    context: &CommandContext,
) -> Result<Value, AppError> {
    if args.window_id.is_some() {
        if args.ref_id.is_some() {
            return Err(AppError::invalid_input(
                "--window-id cannot be combined with a ref",
            ));
        }
        let (x, y) = parse_xy(
            args.xy
                .as_deref()
                .ok_or_else(|| AppError::invalid_input("--window-id requires --xy"))?,
        )?;
        return mouse_move_command::execute_window_hover(
            mouse_move_command::MouseMoveArgs {
                x,
                y,
                window_id: args.window_id,
                capture_id: args.capture_id,
                client: args.client,
                max_capture_age_ms: max_capture_age_ms()?,
            },
            args.duration,
            adapter,
        );
    }
    if args.capture_id.is_some() || args.client {
        return Err(AppError::invalid_input(
            "--capture-id and --client require --window-id",
        ));
    }
    hover_command::execute(
        hover_command::HoverArgs {
            ref_id: args.ref_id,
            xy: parse_xy_opt(args.xy.as_deref())?,
            duration_ms: args.duration,
            timeout_ms: helpers::normalize_action_timeout_ms(args.timeout_ms),
        },
        adapter,
        context,
    )
}

pub(super) fn hover_click(
    args: HoverClickArgs,
    adapter: &dyn PlatformAdapter,
) -> Result<Value, AppError> {
    let (anchor_x, anchor_y) = parse_xy(&args.anchor)?;
    let (item_x, item_y) = parse_xy(&args.item)?;
    let (away_x, away_y) = parse_xy(&args.away)?;
    hover_click_command::execute(
        hover_click_command::HoverClickArgs {
            window_id: args.window_id,
            anchor: agent_desktop_core::Point {
                x: anchor_x,
                y: anchor_y,
            },
            item: agent_desktop_core::Point {
                x: item_x,
                y: item_y,
            },
            away: agent_desktop_core::Point {
                x: away_x,
                y: away_y,
            },
            template_png: args.template_png,
            timeout_ms: args.timeout_ms,
        },
        adapter,
    )
}

pub(super) fn menu_select(
    args: MenuSelectArgs,
    adapter: &dyn PlatformAdapter,
) -> Result<Value, AppError> {
    let (anchor_x, anchor_y) = parse_xy(&args.anchor)?;
    let (item_x, item_y) = parse_xy(&args.item)?;
    let (away_x, away_y) = parse_xy(&args.away)?;
    menu_select_command::execute(
        menu_select_command::MenuSelectArgs {
            window_id: args.window_id,
            anchor: agent_desktop_core::Point {
                x: anchor_x,
                y: anchor_y,
            },
            item: agent_desktop_core::Point {
                x: item_x,
                y: item_y,
            },
            away: agent_desktop_core::Point {
                x: away_x,
                y: away_y,
            },
            link_name: args.link_name,
            timeout_ms: args.timeout_ms,
        },
        adapter,
    )
}

pub(super) fn mouse_move(
    args: MouseMoveArgs,
    adapter: &dyn PlatformAdapter,
    context: &CommandContext,
) -> Result<Value, AppError> {
    let (x, y) = parse_xy(&args.xy)?;
    mouse_move_command::execute(
        mouse_move_command::MouseMoveArgs {
            x,
            y,
            window_id: args.window_id,
            capture_id: args.capture_id,
            client: args.client,
            max_capture_age_ms: max_capture_age_ms()?,
        },
        adapter,
        context,
    )
}

pub(super) fn mouse_click(
    args: MouseClickArgs,
    adapter: &dyn PlatformAdapter,
    context: &CommandContext,
) -> Result<Value, AppError> {
    let (x, y) = parse_xy(&args.xy)?;
    if args.background.background || args.background.window_id.is_some() {
        return background_click(args, x, y, adapter);
    }
    let orphaned_background_flag = args.background.client
        || args.background.capture_id.is_some()
        || args.background.restore_minimized
        || args.background.cursor_fallback
        || args.background.semantic;
    if orphaned_background_flag {
        return Err(AppError::invalid_input_with_suggestion(
            "Background click options require --window-id",
            "Pass the target window id from list-windows.",
        ));
    }
    mouse_click_command::execute(
        mouse_click_command::MouseClickArgs {
            x,
            y,
            button: parse_mouse_button(&args.button)?,
            count: args.count,
            modifiers: parse_modifiers(&args.modifiers)?,
        },
        adapter,
        context,
    )
}

fn background_click(
    args: MouseClickArgs,
    x: f64,
    y: f64,
    adapter: &dyn PlatformAdapter,
) -> Result<Value, AppError> {
    if !args.modifiers.is_empty() {
        return Err(AppError::invalid_input_with_suggestion(
            "--background does not support --modifiers",
            "Use a foreground mouse-click when the click needs held modifier keys.",
        ));
    }
    let Some(window_id) = args.background.window_id else {
        return Err(AppError::invalid_input_with_suggestion(
            "--background requires --window-id",
            "Run 'list-windows' and pass the target window id.",
        ));
    };
    mouse_click_background_command::execute(
        mouse_click_background_command::BackgroundClickArgs {
            window_id,
            capture_id: args.background.capture_id,
            x,
            y,
            max_capture_age_ms: max_capture_age_ms()?,
            options: agent_desktop_core::BackgroundClickOptions {
                button: parse_mouse_button(&args.button)?,
                count: args.count,
                restore_minimized: args.background.restore_minimized,
                cursor_fallback: args.background.cursor_fallback,
                semantic: args.background.semantic,
                client: args.background.client,
            },
        },
        adapter,
    )
}

pub(super) fn max_capture_age_ms() -> Result<u64, AppError> {
    let Some(raw) = std::env::var_os(MAX_CAPTURE_AGE_ENV) else {
        return Ok(DEFAULT_MAX_CAPTURE_AGE_MS);
    };
    parse_max_capture_age(&raw.to_string_lossy())
}

fn parse_max_capture_age(raw: &str) -> Result<u64, AppError> {
    let value = raw.trim().parse::<u64>().map_err(|_| {
        AppError::invalid_input_with_suggestion(
            format!("{MAX_CAPTURE_AGE_ENV} must be an integer millisecond value"),
            "Use a positive value such as 120000, or unset the variable for 10000.",
        )
    })?;
    if !(1..=MAX_CAPTURE_AGE_LIMIT_MS).contains(&value) {
        return Err(AppError::invalid_input_with_suggestion(
            format!(
                "{MAX_CAPTURE_AGE_ENV} must be between 1 and {MAX_CAPTURE_AGE_LIMIT_MS} milliseconds"
            ),
            "Use a positive value such as 120000, or unset the variable for 10000.",
        ));
    }
    Ok(value)
}

pub(super) fn mouse_down(
    args: MousePointArgs,
    adapter: &dyn PlatformAdapter,
    context: &CommandContext,
) -> Result<Value, AppError> {
    let (x, y) = parse_xy(&args.xy)?;
    mouse_down_command::execute(
        mouse_down_command::MouseDownArgs {
            x,
            y,
            button: parse_mouse_button(&args.button)?,
            modifiers: parse_modifiers(&args.modifiers)?,
        },
        adapter,
        context,
    )
}

pub(super) fn mouse_up(
    args: MousePointArgs,
    adapter: &dyn PlatformAdapter,
    context: &CommandContext,
) -> Result<Value, AppError> {
    let (x, y) = parse_xy(&args.xy)?;
    mouse_up_command::execute(
        mouse_up_command::MouseUpArgs {
            x,
            y,
            button: parse_mouse_button(&args.button)?,
            modifiers: parse_modifiers(&args.modifiers)?,
        },
        adapter,
        context,
    )
}

#[cfg(test)]
#[path = "keyboard_mouse_tests.rs"]
mod tests;
