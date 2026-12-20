use agent_desktop_core::{
    ActionResult, AdapterError, Deadline, ErrorCode, InteractionLease, KeyCombo, Point, WindowInfo,
};
use std::time::Duration;
use windows_sys::Win32::{
    Foundation::{HWND, POINT},
    UI::WindowsAndMessaging::{
        GA_ROOT, GA_ROOTOWNER, GUITHREADINFO, GetAncestor, GetCursorPos, GetForegroundWindow,
        GetGUIThreadInfo, IsIconic, IsWindowVisible, SW_SHOWNOACTIVATE, SetCursorPos,
        ShowWindowAsync,
    },
};

use super::{
    frame_identity::application_pid,
    window_activate::focus_window,
    window_identity::WindowIdentityEvidence,
    window_ops::{parse_handle, window_id},
    window_resolve::resolve_window_strict,
};

pub(crate) fn prepare(window: &WindowInfo, deadline: Deadline) -> Result<WindowInfo, AdapterError> {
    let live = resolve_window_strict(window, deadline).map_err(AdapterError::unsent)?;
    let target = parse_handle(&live.id);
    crate::system::background::ensure_enabled(target)?;
    if crate::system::background::background_only()? {
        crate::system::background::ensure_available(target)?;
        return Ok(live);
    }
    if unsafe { IsIconic(target) } == 0 {
        return Ok(live);
    }
    deadline.ensure_remaining().map_err(AdapterError::unsent)?;
    verify_owner(window, target)?;
    if unsafe { ShowWindowAsync(target, SW_SHOWNOACTIVATE) } == 0 {
        return Err(unavailable("Windows refused to restore the target window"));
    }
    loop {
        deadline.ensure_remaining().map_err(AdapterError::unsent)?;
        verify_owner(window, target)?;
        if unsafe { IsIconic(target) == 0 && IsWindowVisible(target) != 0 } {
            return resolve_window_strict(window, deadline).map_err(AdapterError::unsent);
        }
        std::thread::sleep(
            deadline
                .remaining_slice(Duration::from_millis(10))
                .map_err(AdapterError::unsent)?,
        );
    }
}

pub(crate) fn verify_owner(window: &WindowInfo, handle: HWND) -> Result<(), AdapterError> {
    let evidence = WindowIdentityEvidence::from_info(handle, window)
        .ok_or_else(|| unavailable("The input window lacks a process-instance token"))?;
    evidence.verify_stored().map_err(AdapterError::unsent)
}

pub(crate) fn press(
    window: &WindowInfo,
    combo: &KeyCombo,
    lease: &InteractionLease,
) -> Result<ActionResult, AdapterError> {
    let guard = ForegroundInput::acquire(window, lease, false)?;
    let mut info = GUITHREADINFO {
        cbSize: size_of::<GUITHREADINFO>() as u32,
        ..Default::default()
    };
    let target = parse_handle(&window.id);
    if unsafe {
        GetGUIThreadInfo(0, &mut info) == 0 || GetAncestor(info.hwndFocus, GA_ROOT) != target
    } {
        return Err(unavailable("The verified window has no keyboard focus"));
    }
    guard.verify()?;
    crate::input::keyboard::synthesize_key(combo, lease.deadline())?;
    Ok(
        ActionResult::delivered_unverified("press_key").with_details(serde_json::json!({
            "method": "SendInput", "background": false
        })),
    )
}

pub(crate) struct ForegroundInput<'a> {
    target: &'a WindowInfo,
    lease: &'a InteractionLease,
    previous: Option<WindowInfo>,
    cursor: Option<POINT>,
}

impl agent_desktop_core::InputForeground for ForegroundInput<'_> {}

impl<'a> ForegroundInput<'a> {
    pub(crate) fn acquire(
        target: &'a WindowInfo,
        lease: &'a InteractionLease,
        pointer: bool,
    ) -> Result<Self, AdapterError> {
        if crate::system::background::background_only()? {
            return Err(AdapterError::new(
                ErrorCode::PolicyDenied,
                "Strict background mode forbids foreground input",
            )
            .unsent());
        }
        let handle = parse_handle(&target.id);
        verify_owner(target, handle)?;
        crate::system::background::ensure_enabled(handle)?;
        crate::input::elevation::ensure_target_integrity_allows_input(target.pid)?;
        let original = unsafe { GetForegroundWindow() };
        let previous = if !original.is_null() && original != handle {
            Some(capture_previous(original)?)
        } else {
            None
        };
        let cursor = if pointer {
            let mut position = POINT::default();
            if unsafe { GetCursorPos(&mut position) } == 0 {
                return Err(unavailable("Could not save the pointer position"));
            }
            Some(position)
        } else {
            None
        };
        let guard = Self {
            target,
            lease,
            previous,
            cursor,
        };
        focus_window(target, lease).map_err(AdapterError::unsent)?;
        guard.verify()?;
        Ok(guard)
    }

    pub(crate) fn verify(&self) -> Result<(), AdapterError> {
        self.lease
            .deadline()
            .ensure_remaining()
            .map_err(AdapterError::unsent)?;
        let handle = parse_handle(&self.target.id);
        verify_owner(self.target, handle)?;
        crate::system::background::ensure_available(handle)?;
        if unsafe { GetForegroundWindow() } != handle {
            return Err(unavailable(
                "The verified window no longer has foreground focus",
            ));
        }
        Ok(())
    }

    pub(crate) fn verify_point(&self, point: &Point) -> Result<(), AdapterError> {
        let expected = parse_handle(&self.target.id) as isize;
        if crate::tree::hit_test::corroborate::window_from_point_root(point) != Some(expected) {
            return Err(agent_desktop_core::covered(
                "The input point is covered by a different window",
            ));
        }
        self.verify()
    }
}

impl Drop for ForegroundInput<'_> {
    fn drop(&mut self) {
        if let Some(cursor) = self.cursor {
            unsafe { SetCursorPos(cursor.x, cursor.y) };
        }
        if let Some(previous) = &self.previous
            && owns_current_foreground(self.target)
            && let Ok(deadline) = Deadline::detached_after(1_000)
            && let Err(error) = focus_window(previous, &self.lease.with_deadline(deadline))
        {
            tracing::warn!(%error, "could not return the foreground after input");
        }
    }
}

fn capture_previous(handle: HWND) -> Result<WindowInfo, AdapterError> {
    let pid = application_pid(handle)
        .ok_or_else(|| unavailable("Could not identify the current foreground window"))?;
    let window = WindowInfo {
        id: window_id(handle),
        title: String::new(),
        app: String::new(),
        pid,
        process_instance: crate::system::process_identity::token_for_pid(pid)?,
        bounds: None,
        state: Default::default(),
    };
    verify_owner(&window, handle)?;
    Ok(window)
}

fn owns_current_foreground(target: &WindowInfo) -> bool {
    let handle = parse_handle(&target.id);
    let active = unsafe { GetForegroundWindow() };
    !active.is_null()
        && (active == handle || unsafe { GetAncestor(active, GA_ROOTOWNER) } == handle)
        && verify_owner(target, handle).is_ok()
}

fn unavailable(message: &str) -> AdapterError {
    AdapterError::new(ErrorCode::ActionFailed, message).unsent()
}

pub(crate) fn needs_physical_click(error: &AdapterError) -> bool {
    error.disposition == agent_desktop_core::DeliverySemantics::not_delivered()
        && error.details.as_ref().is_some_and(|details| {
            details.get("rungs").is_some()
                || error.code == ErrorCode::PolicyDenied && details["foreground_effect"] == true
        })
}
