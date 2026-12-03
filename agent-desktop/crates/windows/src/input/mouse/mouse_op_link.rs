use std::time::Duration;

use agent_desktop_core::{
    ActionResult, ActionStep, ActionStepOutcome, AdapterError, BackgroundMenuLinkOptions, Deadline,
    DeliverySemantics, ErrorCode, InteractionPolicy, OperationReport, OperationTarget, Point,
    WindowInfo,
};
use windows_sys::Win32::Foundation::POINT;
use windows_sys::Win32::Graphics::Gdi::ClientToScreen;

use super::menu_pointer::MenuPointer;
use super::mouse_background::{ensure_client_point, point_to_native};
use super::mouse_op_link_find::{find_unique_link, link_matches};
use super::mouse_op_target::MenuTarget;

const ANCHOR_SETTLE: Duration = Duration::from_millis(80);
const BUTTON_HOLD: Duration = Duration::from_millis(42);
const MENU_SETTLE: Duration = Duration::from_millis(100);

pub(crate) fn select_menu_link_background(
    window: &WindowInfo,
    options: &BackgroundMenuLinkOptions,
    deadline: Deadline,
) -> Result<OperationReport, AdapterError> {
    if options.link_name.trim().is_empty() {
        return Err(AdapterError::new(
            ErrorCode::InvalidArgs,
            "The menu link name cannot be empty",
        )
        .with_disposition(DeliverySemantics::not_delivered()));
    }
    let target = MenuTarget::resolve_for_link(window, options, deadline)?;
    let item_screen = screen_point(target.root, &options.item)?;
    let mut input = MenuPointer::new(target.root)?;
    target.verify(window, deadline)?;
    let mut hovered = false;
    let mut pressed = false;
    let action = (|| {
        if deadline.remaining() < ANCHOR_SETTLE + BUTTON_HOLD + MENU_SETTLE {
            return Err(AdapterError::new(
                ErrorCode::Timeout,
                "Insufficient time to open and select the menu",
            ));
        }
        hovered = true;
        input.move_to(target.receiver, target.anchor, deadline)?;
        std::thread::sleep(ANCHOR_SETTLE);
        target.verify(window, deadline)?;
        target.verify_item_hit(&options.anchor, deadline)?;
        pressed = true;
        target.click_at(window, target.anchor, BUTTON_HOLD, deadline)?;
        std::thread::sleep(deadline.remaining_slice(MENU_SETTLE)?);
        target.verify(window, deadline)?;
        let link = find_unique_link(window, item_screen, &options.link_name, deadline)?;
        target.verify(window, deadline)?;
        let current_item = screen_point(target.root, &options.item)?;
        if !link_matches(&link.0, window, current_item, &options.link_name)? {
            return Err(AdapterError::new(
                ErrorCode::StaleRef,
                "The selected menu link changed before its default action",
            ));
        }
        crate::tree::live_read::corroborate_verified_process(&link)?;
        let steps =
            crate::actions::click::click_steps(&link, InteractionPolicy::headless(), deadline)?;
        if !steps
            .iter()
            .any(|step| matches!(step.outcome, ActionStepOutcome::Succeeded))
        {
            return Err(failure(
                "The menu link offered no background semantic click route",
            ));
        }
        Ok(steps)
    })();
    let away = if hovered {
        target.move_away(window, &mut input)
    } else {
        None
    };
    let steps = action.map_err(|error: AdapterError| {
        if pressed || (hovered && away != Some(true)) {
            error.with_disposition(DeliverySemantics::uncertain())
        } else {
            error.with_disposition(DeliverySemantics::not_delivered())
        }
    })?;
    let mut all_steps = vec![ActionStep::succeeded("background_menu_anchor").with_verified(false)];
    all_steps.extend(steps);
    Ok(OperationReport::new(
        ActionResult::delivered_unverified("menu-select")
            .with_steps(all_steps)
            .with_details(serde_json::json!({
                "background": true,
                "method": "SendMessageTimeoutW anchor + scoped UIA semantic click",
                "cursor_fallback": false,
                "target_hwnd": crate::system::window::window_ops::window_id(target.receiver),
                "link_name": options.link_name,
                "away_move_delivered": away,
                "application_navigation_verified": false,
            })),
        OperationTarget::for_window(window)?,
    ))
}

fn screen_point(
    root: windows_sys::Win32::Foundation::HWND,
    point: &Point,
) -> Result<POINT, AdapterError> {
    point.validate()?;
    let mut client = point_to_native(point)?;
    ensure_client_point(root, client)?;
    if unsafe { ClientToScreen(root, &mut client) } == 0 {
        return Err(failure(
            "The menu item could not be mapped to screen pixels",
        ));
    }
    Ok(client)
}

fn failure(message: &str) -> AdapterError {
    AdapterError::new(ErrorCode::ActionFailed, message)
        .with_disposition(DeliverySemantics::not_delivered())
}
