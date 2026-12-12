use agent_desktop_core::{AdapterError, ErrorCode};
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::IsWindowEnabled;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GW_ENABLEDPOPUP, GetWindow, IsIconic, IsWindow, IsWindowVisible,
};

use super::window::window_ops::window_id;

pub fn background_only() -> Result<bool, AdapterError> {
    let Some(value) = std::env::var_os("AGENT_DESKTOP_BACKGROUND_ONLY") else {
        return Ok(false);
    };
    match value.to_string_lossy().trim().to_ascii_lowercase().as_str() {
        "" | "0" | "false" | "no" | "off" => Ok(false),
        "1" | "true" | "yes" | "on" => Ok(true),
        _ => Err(AdapterError::new(
            ErrorCode::InvalidArgs,
            "Set AGENT_DESKTOP_BACKGROUND_ONLY to 1 or 0",
        )
        .unsent()),
    }
}

pub(crate) fn check_target(target: HWND) -> Result<(), AdapterError> {
    if background_only()? {
        ensure_available(target)?;
    }
    Ok(())
}

pub(crate) fn ensure_enabled(target: HWND) -> Result<(), AdapterError> {
    if target.is_null() || unsafe { IsWindow(target) } == 0 {
        return Err(AdapterError::new(
            ErrorCode::StaleRef,
            "The input window is no longer available",
        )
        .with_suggestion("Read the window and target control again.")
        .unsent());
    }
    if unsafe { IsWindowEnabled(target) } == 0 {
        let popup = unsafe { GetWindow(target, GW_ENABLEDPOPUP) };
        let mut details =
            serde_json::json!({"kind": "window_disabled", "window_id": window_id(target)});
        if !popup.is_null() && popup != target && unsafe { IsWindowVisible(popup) } != 0 {
            details["kind"] = serde_json::json!("blocking_popup");
            details["blocking_window_id"] = serde_json::json!(window_id(popup));
        }
        return Err(AdapterError::new(
            ErrorCode::ActionNotSupported,
            "The target window is disabled",
        )
        .with_details(details)
        .with_suggestion("Check list-windows for a dialog, then observe the target again.")
        .unsent());
    }
    Ok(())
}

pub(crate) fn ensure_available(target: HWND) -> Result<(), AdapterError> {
    ensure_enabled(target)?;
    if unsafe { IsIconic(target) } != 0 {
        return Err(AdapterError::new(
            ErrorCode::ActionNotSupported,
            "The target window is minimized",
        )
        .with_details(serde_json::json!({"kind":"window_minimized","window_id":window_id(target)}))
        .with_suggestion("If requested, restore this window explicitly by ID and observe it again.")
        .unsent());
    }
    Ok(())
}

#[cfg(test)]
#[path = "background_tests.rs"]
mod tests;
