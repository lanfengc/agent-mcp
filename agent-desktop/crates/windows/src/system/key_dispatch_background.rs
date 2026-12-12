use agent_desktop_core::{
    ActionResult, AdapterError, Deadline, DeliverySemantics, ErrorCode, KeyCombo, WindowInfo,
};
use windows_sys::Win32::Foundation::{ERROR_ACCESS_DENIED, GetLastError, HWND};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{IsWindowEnabled, MapVirtualKeyW};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GUITHREADINFO, GetGUIThreadInfo, GetWindowThreadProcessId, IsChild, IsWindow, IsWindowVisible,
    PostMessageW, WM_CHAR, WM_KEYDOWN, WM_KEYUP,
};

use crate::system::background::{background_only, ensure_available};
use crate::system::window::window_ops::{parse_handle, window_id};
use crate::system::window::window_resolve::resolve_background_window;

const MAPVK_VK_TO_VSC_EX: u32 = 4;

pub(crate) fn press_for_window_background(
    window: &WindowInfo,
    combo: &KeyCombo,
    receiver_id: Option<&str>,
    deadline: Deadline,
) -> Result<ActionResult, AdapterError> {
    let key = supported_key(&combo.key, combo.modifiers.is_empty())?;
    let verified = resolve_background_window(window, deadline)?;
    let parent = parse_handle(&verified.id);
    let strict = background_only()?;
    let receiver = keyboard_receiver(parent, receiver_id, strict)?;
    let pinned = strict
        .then(|| KeyboardReceiver::new(parent, receiver))
        .transpose()?;
    let scan = unsafe { MapVirtualKeyW(u32::from(key), MAPVK_VK_TO_VSC_EX) };
    let base = 1isize | (((scan & 0xff) as isize) << 16);
    let extended = if scan & 0xff00 == 0xe000 {
        1isize << 24
    } else {
        0
    };
    let key_down = base | extended;
    let key_up = key_down | (1isize << 30) | (1isize << 31);
    if let Some(pinned) = &pinned {
        pinned.verify_input(receiver_id.is_none())?;
    }
    post_key_message(receiver, WM_KEYDOWN, key, key_down, false)?;
    if let Some(pinned) = &pinned {
        pinned
            .verify_identity()
            .map_err(|error| error.with_disposition(DeliverySemantics::delivered_unverified()))?;
    }
    post_key_message(receiver, WM_KEYUP, key, key_up, true)?;
    Ok(
        ActionResult::delivered_unverified("press_key").with_details(serde_json::json!({
            "method": "PostMessage",
            "background": true,
            "target_hwnd": window_id(receiver),
            "key": combo.key,
        })),
    )
}

pub(crate) fn type_for_window_background(
    window: &WindowInfo,
    text: &str,
    receiver_id: Option<&str>,
    deadline: Deadline,
) -> Result<ActionResult, AdapterError> {
    let units = text.encode_utf16().take(10_001).collect::<Vec<_>>();
    if units.is_empty() || units.len() > 10_000 || units.contains(&0) {
        return Err(AdapterError::new(
            ErrorCode::InvalidArgs,
            "Background text must contain 1 to 10,000 UTF-16 units and no NUL",
        )
        .with_disposition(DeliverySemantics::not_delivered()));
    }
    let strict = background_only()?;
    if strict && receiver_id.is_none() {
        return Err(AdapterError::new(
            ErrorCode::PolicyDenied,
            "Background-only text requires an explicit keyboard receiver",
        )
        .with_suggestion("Pass --receiver-hwnd from a fresh observation of the intended control.")
        .with_disposition(DeliverySemantics::not_delivered()));
    }
    let verified = resolve_background_window(window, deadline)?;
    let parent = parse_handle(&verified.id);
    let receiver = keyboard_receiver(parent, receiver_id, true)?;
    let pinned = strict
        .then(|| KeyboardReceiver::new(parent, receiver))
        .transpose()?;
    post_utf16_to_receiver(receiver, &units, deadline, pinned.as_ref())?;
    Ok(
        ActionResult::delivered_unverified("type_text").with_details(serde_json::json!({
            "method": "PostMessage.WM_CHAR",
            "background": true,
            "target_hwnd": window_id(receiver),
            "utf16_units": units.len(),
        })),
    )
}

fn post_utf16_to_receiver(
    receiver: HWND,
    units: &[u16],
    deadline: Deadline,
    pinned: Option<&KeyboardReceiver>,
) -> Result<(), AdapterError> {
    for (index, unit) in units.iter().enumerate() {
        let ready = deadline.ensure_remaining().and_then(|()| {
            if let Some(pinned) = pinned {
                pinned.verify_input(false)?;
            }
            Ok(())
        });
        if let Err(error) = ready {
            return Err(error.with_disposition(if index == 0 {
                DeliverySemantics::not_delivered()
            } else {
                DeliverySemantics::delivered_unverified()
            }));
        }
        post_key_message(receiver, WM_CHAR, *unit, 1, index != 0)?;
    }
    Ok(())
}

struct KeyboardReceiver {
    parent: HWND,
    receiver: HWND,
    parent_owner: (u32, u32),
    receiver_owner: (u32, u32),
}

impl KeyboardReceiver {
    fn new(parent: HWND, receiver: HWND) -> Result<Self, AdapterError> {
        let parent_owner = window_owner(parent).ok_or_else(stale_receiver)?;
        let receiver_owner = window_owner(receiver).ok_or_else(stale_receiver)?;
        Ok(Self {
            parent,
            receiver,
            parent_owner,
            receiver_owner,
        })
    }

    fn verify_identity(&self) -> Result<(), AdapterError> {
        if window_owner(self.parent) != Some(self.parent_owner)
            || window_owner(self.receiver) != Some(self.receiver_owner)
            || !belongs_to_window(self.parent, self.receiver)
        {
            return Err(stale_receiver());
        }
        Ok(())
    }

    fn verify_input(&self, check_focus: bool) -> Result<(), AdapterError> {
        self.verify_identity()?;
        ensure_available(self.parent)?;
        if unsafe { IsWindowVisible(self.receiver) == 0 || IsWindowEnabled(self.receiver) == 0 }
            || (check_focus && focused_receiver(self.parent) != Some(self.receiver))
        {
            return Err(stale_receiver());
        }
        Ok(())
    }
}

fn window_owner(hwnd: HWND) -> Option<(u32, u32)> {
    let mut pid = 0;
    let thread = unsafe { GetWindowThreadProcessId(hwnd, &mut pid) };
    (thread != 0 && pid != 0).then_some((thread, pid))
}

fn belongs_to_window(parent: HWND, receiver: HWND) -> bool {
    !receiver.is_null()
        && unsafe { IsWindow(receiver) } != 0
        && (receiver == parent || unsafe { IsChild(parent, receiver) } != 0)
}

fn stale_receiver() -> AdapterError {
    AdapterError::new(
        ErrorCode::StaleRef,
        "The keyboard receiver is no longer available in the named window",
    )
    .with_suggestion("Observe the intended control again before sending input.")
    .with_disposition(DeliverySemantics::not_delivered())
}

fn keyboard_receiver(
    parent: HWND,
    receiver_id: Option<&str>,
    require_focus: bool,
) -> Result<HWND, AdapterError> {
    if let Some(receiver_id) = receiver_id {
        let receiver = parse_handle(receiver_id);
        if !belongs_to_window(parent, receiver) {
            return Err(AdapterError::new(
                ErrorCode::StaleRef,
                "The receiver HWND no longer belongs to the named window",
            )
            .with_disposition(DeliverySemantics::not_delivered()));
        }
        return Ok(receiver);
    }
    if let Some(focus) = focused_receiver(parent) {
        return Ok(focus);
    }
    if require_focus {
        return Err(AdapterError::new(
            ErrorCode::ActionNotSupported,
            "The named window has no identifiable keyboard receiver",
        )
        .with_suggestion(
            "Pass --receiver-hwnd from a fresh background click to the intended control",
        )
        .with_details(serde_json::json!({
            "window_id": window_id(parent),
            "receiver_hwnd": null,
        }))
        .with_disposition(DeliverySemantics::not_delivered()));
    }
    Ok(parent)
}

fn focused_receiver(parent: HWND) -> Option<HWND> {
    let thread_id = unsafe { GetWindowThreadProcessId(parent, std::ptr::null_mut()) };
    let mut info = GUITHREADINFO {
        cbSize: std::mem::size_of::<GUITHREADINFO>() as u32,
        ..Default::default()
    };
    (thread_id != 0
        && unsafe { GetGUIThreadInfo(thread_id, &mut info) } != 0
        && belongs_to_window(parent, info.hwndFocus))
    .then_some(info.hwndFocus)
}

fn post_key_message(
    target: HWND,
    message: u32,
    key: u16,
    lparam: isize,
    delivery_started: bool,
) -> Result<(), AdapterError> {
    if unsafe { PostMessageW(target, message, usize::from(key), lparam) } != 0 {
        return Ok(());
    }
    let native_error = unsafe { GetLastError() };
    let code = if native_error == ERROR_ACCESS_DENIED {
        ErrorCode::PermDenied
    } else {
        ErrorCode::ActionFailed
    };
    let disposition = if delivery_started {
        DeliverySemantics::delivered_unverified()
    } else {
        DeliverySemantics::not_delivered()
    };
    Err(
        AdapterError::new(code, "Background input message could not be posted")
            .with_details(serde_json::json!({ "win32_error": native_error }))
            .with_disposition(disposition),
    )
}

fn supported_key(key: &str, no_modifiers: bool) -> Result<u16, AdapterError> {
    if !no_modifiers {
        return Err(unsupported_key());
    }
    let value = match key {
        "return" | "enter" => 0x0d,
        "escape" | "esc" => 0x1b,
        "tab" => 0x09,
        "space" => 0x20,
        "delete" | "backspace" => 0x08,
        "forwarddelete" => 0x2e,
        "home" => 0x24,
        "end" => 0x23,
        "pageup" => 0x21,
        "pagedown" => 0x22,
        "left" => 0x25,
        "up" => 0x26,
        "right" => 0x27,
        "down" => 0x28,
        "f1" => 0x70,
        "f2" => 0x71,
        "f3" => 0x72,
        "f4" => 0x73,
        "f5" => 0x74,
        "f6" => 0x75,
        "f7" => 0x76,
        "f8" => 0x77,
        "f9" => 0x78,
        "f10" => 0x79,
        "f11" => 0x7a,
        "f12" => 0x7b,
        _ => return Err(unsupported_key()),
    };
    Ok(value)
}

fn unsupported_key() -> AdapterError {
    AdapterError::new(
        ErrorCode::InvalidArgs,
        "Background key delivery supports bare named keys only",
    )
    .with_suggestion(
        "Use return, escape, tab, space, backspace, forwarddelete, arrows, home, end, pageup, pagedown or f1-f12 without modifiers",
    )
    .with_disposition(DeliverySemantics::not_delivered())
}

#[cfg(test)]
#[path = "key_dispatch_background_tests.rs"]
mod tests;
