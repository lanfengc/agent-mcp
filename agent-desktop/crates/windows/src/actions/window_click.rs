//! A click at a window-relative point prefers UI Automation. Ordinary mode
//! may send a physical click after confirming the foreground window and point.
//! The live window frame places the point, the element under it must belong to
//! the target window's process and top-level window, and the element or a near
//! ancestor takes the same click chain as `click <ref>`.

use agent_desktop_core::{
    AdapterError, ErrorCode, InteractionLease, InteractionPolicy, MouseEvent, OperationReport,
    covered,
};

#[cfg(target_os = "windows")]
pub(crate) fn click_window(
    window_id: &str,
    event: MouseEvent,
    policy: InteractionPolicy,
    lease: &InteractionLease,
) -> Result<OperationReport, AdapterError> {
    live::click(window_id, event, policy, lease)
}

#[cfg(not(target_os = "windows"))]
pub(crate) fn click_window(
    _window_id: &str,
    _event: MouseEvent,
    _policy: InteractionPolicy,
    _lease: &InteractionLease,
) -> Result<OperationReport, AdapterError> {
    Err(AdapterError::not_supported("mouse_click_for_window"))
}

/// The two opinions about the window that owns a screen point: what UI
/// Automation's hit element reports, and what Win32's `WindowFromPoint`
/// reports. WPF, WinUI and Chromium content hosts one tree in one native
/// window, so its UI Automation hit has no window handle of its own.
#[derive(Debug, Clone, Copy)]
struct HitIdentity {
    uia_pid: Option<u32>,
    uia_root: Option<isize>,
    win32_root: Option<isize>,
    win32_pid: Option<u32>,
}

fn admit_hit(
    identity: HitIdentity,
    target_pid: u32,
    target_hwnd: isize,
) -> Result<(), AdapterError> {
    if identity.uia_pid.is_some_and(|pid| pid != target_pid) {
        return Err(covered(
            "Another application's window covers this point of the window",
        ));
    }
    if identity.uia_root.is_some_and(|root| root != target_hwnd) {
        return Err(covered("Another window covers this point of the window"));
    }
    if identity.win32_root.is_some_and(|root| root != target_hwnd) {
        if identity.win32_pid.is_some_and(|pid| pid != target_pid) {
            return Err(covered(
                "Another application's window covers this point of the window",
            ));
        }
        return Err(covered("Another window covers this point of the window"));
    }
    let owned = identity.uia_pid == Some(target_pid)
        && (identity.uia_root == Some(target_hwnd)
            || (identity.uia_root.is_none() && identity.win32_root == Some(target_hwnd)));
    if owned {
        return Ok(());
    }
    Err(AdapterError::new(
        ErrorCode::ActionFailed,
        "The window at this point could not be established",
    )
    .with_suggestion("Read the window again, or click a ref from a fresh snapshot")
    .unsent())
}

#[cfg(target_os = "windows")]
mod live {
    use super::{HitIdentity, admit_hit};
    use crate::actions::click::{click_steps, clickable};
    use crate::system::window::{window_input, window_ops::parse_handle};
    use crate::tree::automation::automation_client;
    use crate::tree::element::UIAElement;
    use crate::tree::hit_test::corroborate::{
        element_root_hwnd, pid_of_hwnd, window_from_point_root,
    };
    use crate::tree::walk::walker_source::parent_step;
    use agent_desktop_core::{
        Action, ActionResult, AdapterError, Deadline, ErrorCode, InteractionLease,
        InteractionPolicy, MouseEvent, OperationReport, OperationTarget, WindowFilter, WindowInfo,
        find_actionable, nothing_actionable, require_plain_click, to_screen,
    };

    pub(super) fn click(
        window_id: &str,
        event: MouseEvent,
        policy: InteractionPolicy,
        lease: &InteractionLease,
    ) -> Result<OperationReport, AdapterError> {
        let deadline = lease.deadline();
        let live = live_window(window_id, deadline)?;
        let window = window_input::prepare(&live, deadline)?;
        let strict = crate::system::background::background_only()?;
        let semantic = locate(&window, &event, deadline);
        if let Ok(element) = semantic {
            window_input::verify_owner(&window, parse_handle(&window.id))?;
            crate::system::background::ensure_available(parse_handle(&window.id))?;
            match click_steps(&element, policy, deadline) {
                Ok(steps) => {
                    return Ok(OperationReport::new(
                        ActionResult::from_execution(&Action::Click, steps),
                        OperationTarget::for_window(&window)?,
                    ));
                }
                Err(error) if !strict && window_input::needs_physical_click(&error) => {}
                Err(error) => return Err(error),
            }
        } else if let Err(error) = semantic
            && (strict
                || !matches!(
                    error.code,
                    ErrorCode::ActionFailed | ErrorCode::ActionNotSupported
                ))
        {
            return Err(error.unsent());
        }
        physical_click(&window, event, lease)
    }

    fn physical_click(
        window: &WindowInfo,
        event: MouseEvent,
        lease: &InteractionLease,
    ) -> Result<OperationReport, AdapterError> {
        let target = OperationTarget::for_window(window)?;
        let foreground = window_input::ForegroundInput::acquire(window, lease, true)?;
        let fresh =
            crate::system::window::window_resolve::resolve_window_strict(window, lease.deadline())?;
        let point = to_screen(&window_frame(&fresh)?, &event.point)?;
        foreground.verify_point(&point)?;
        crate::input::mouse::synthesize_mouse(MouseEvent { point, ..event }, lease.deadline())?;
        Ok(OperationReport::new(
            ActionResult::delivered_unverified("mouse-click").with_details(serde_json::json!({
                "method": "SendInput", "background": false
            })),
            target,
        ))
    }

    fn window_frame(window: &WindowInfo) -> Result<agent_desktop_core::Rect, AdapterError> {
        window.bounds.ok_or_else(|| {
            AdapterError::new(ErrorCode::WindowNotFound, "The window has no live frame").unsent()
        })
    }

    fn locate(
        window: &WindowInfo,
        event: &MouseEvent,
        deadline: Deadline,
    ) -> Result<UIAElement, AdapterError> {
        require_plain_click(event)?;
        let handle = crate::system::window::window_ops::parse_window_id(&window.id)?;
        let frame = window_frame(window)?;
        let screen = to_screen(&frame, &event.point)?;
        deadline.ensure_remaining()?;
        let client = automation_client()?;
        let hit = client
            .element_from_point(uiautomation::types::Point::new(
                screen.x as i32,
                screen.y as i32,
            ))
            .map(UIAElement::from)
            .map_err(|_| {
                AdapterError::new(ErrorCode::ActionFailed, "No element answered at the point")
            })?;
        let walker = client.get_raw_view_walker().map_err(|_| {
            AdapterError::new(ErrorCode::ActionFailed, "No UI Automation tree walker")
        })?;
        let hit_pid = hit.0.get_process_id().ok().filter(|pid| *pid != 0);
        let hit_root = element_root_hwnd(&hit, &walker, deadline)
            .map_err(|_| AdapterError::new(ErrorCode::Timeout, "Window ancestry read expired"))?;
        let win32_root = window_from_point_root(&screen);
        let win32_pid = win32_root.and_then(pid_of_hwnd);
        admit_hit(
            HitIdentity {
                uia_pid: hit_pid,
                uia_root: hit_root,
                win32_root,
                win32_pid,
            },
            window.pid.into(),
            handle,
        )?;
        let element = find_actionable(
            hit,
            |element| {
                let root = element_root_hwnd(element, &walker, deadline).map_err(|_| {
                    AdapterError::new(ErrorCode::Timeout, "Window ancestry read expired").unsent()
                })?;
                let identified = admit_hit(
                    HitIdentity {
                        uia_pid: element.0.get_process_id().ok().filter(|pid| *pid != 0),
                        uia_root: root,
                        win32_root,
                        win32_pid,
                    },
                    window.pid.into(),
                    handle,
                )
                .is_ok();
                Ok(identified && clickable(element, deadline))
            },
            |element| {
                parent_step(&walker, element).map_err(|()| {
                    AdapterError::new(ErrorCode::ActionFailed, "Window ancestry read failed")
                        .unsent()
                })
            },
        )?
        .ok_or_else(nothing_actionable)?;
        Ok(element)
    }

    fn live_window(window_id: &str, deadline: Deadline) -> Result<WindowInfo, AdapterError> {
        crate::system::window::window_ops::list_windows_live(
            &WindowFilter {
                focused_only: false,
                app: None,
            },
            deadline,
        )?
        .into_iter()
        .find(|window| window.id == window_id)
        .filter(|window| {
            window.state.minimized == Some(true) || window.state.visible != Some(false)
        })
        .ok_or_else(|| {
            AdapterError::new(
                ErrorCode::WindowNotFound,
                format!("Window {window_id} is not a live visible window"),
            )
        })
    }
}

#[cfg(test)]
#[path = "window_click_tests.rs"]
mod tests;
