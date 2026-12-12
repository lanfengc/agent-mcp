use agent_desktop_core::{AdapterError, Deadline, DeliverySemantics, ErrorCode};
use windows_sys::Win32::Foundation::{ERROR_ACCESS_DENIED, GetLastError, HWND, POINT};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GetWindowThreadProcessId, IsChild, IsWindow, SMTO_ABORTIFHUNG, SMTO_BLOCK, SendMessageTimeoutW,
    WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE,
};

use super::mouse_background::{ensure_client_point, pack_point};

const MK_LBUTTON: usize = 0x0001;
const CLEANUP_TIMEOUT_MS: u32 = 250;

#[derive(Clone, Copy)]
struct HeldButton {
    receiver: HWND,
    client: POINT,
    thread_id: u32,
}

struct PointerMessage {
    kind: u32,
    flags: usize,
    point: isize,
    press: Option<HeldButton>,
}

pub(crate) struct MenuPointer {
    root: HWND,
    root_process_id: u32,
    root_thread_id: u32,
    held: Option<HeldButton>,
    delivered_any: bool,
}

impl MenuPointer {
    pub(crate) fn new(root: HWND) -> Result<Self, AdapterError> {
        let (root_thread_id, root_process_id) = identity(root).ok_or_else(|| {
            AdapterError::new(
                ErrorCode::StaleRef,
                "The pointer root window is no longer valid",
            )
            .with_disposition(DeliverySemantics::not_delivered())
        })?;
        Ok(Self {
            root,
            root_process_id,
            root_thread_id,
            held: None,
            delivered_any: false,
        })
    }

    pub(crate) fn move_to(
        &mut self,
        receiver: HWND,
        client: POINT,
        deadline: Deadline,
    ) -> Result<(), AdapterError> {
        if self.held.is_some_and(|held| held.receiver != receiver) {
            return Err(self.invalid_state("The held button belongs to a different receiver"));
        }
        let lparam = self.validate_message(receiver, client, deadline)?;
        self.send(
            receiver,
            PointerMessage {
                kind: WM_MOUSEMOVE,
                flags: usize::from(self.held.is_some()),
                point: lparam,
                press: None,
            },
            deadline,
        )?;
        if let Some(held) = &mut self.held {
            held.client = client;
        }
        Ok(())
    }

    pub(crate) fn left_down(
        &mut self,
        receiver: HWND,
        client: POINT,
        deadline: Deadline,
    ) -> Result<(), AdapterError> {
        if self.held.is_some() {
            return Err(self.invalid_state("The left button is already held"));
        }
        let lparam = self.validate_message(receiver, client, deadline)?;
        let (thread_id, _) = identity(receiver).ok_or_else(|| {
            self.account_for_prior_delivery(AdapterError::new(
                ErrorCode::StaleRef,
                "The pointer receiver disappeared before button down",
            ))
        })?;
        let outcome = self.send(
            receiver,
            PointerMessage {
                kind: WM_LBUTTONDOWN,
                flags: MK_LBUTTON,
                point: lparam,
                press: Some(HeldButton {
                    receiver,
                    client,
                    thread_id,
                }),
            },
            deadline,
        );
        if outcome.as_ref().is_err_and(is_access_denied) {
            self.held = None;
        }
        outcome
    }

    pub(crate) fn left_up(
        &mut self,
        receiver: HWND,
        client: POINT,
        deadline: Deadline,
    ) -> Result<(), AdapterError> {
        if self.held.is_none_or(|held| held.receiver != receiver) {
            return Err(self.invalid_state("No left button is held for this receiver"));
        }
        let lparam = self.validate_message(receiver, client, deadline)?;
        self.send(
            receiver,
            PointerMessage {
                kind: WM_LBUTTONUP,
                flags: 0,
                point: lparam,
                press: None,
            },
            deadline,
        )
    }

    pub(super) fn left_click(
        &mut self,
        receiver: HWND,
        client: POINT,
        hold: std::time::Duration,
        deadline: Deadline,
    ) -> Result<(), AdapterError> {
        if deadline.remaining() <= hold {
            return Err(self.account_for_prior_delivery(deadline.timeout_error()));
        }
        self.left_down(receiver, client, deadline)?;
        std::thread::sleep(hold);
        self.left_up(
            receiver,
            client,
            Deadline::after(u64::from(CLEANUP_TIMEOUT_MS))?,
        )?;
        deadline
            .ensure_remaining()
            .map_err(|error| self.account_for_prior_delivery(error))
    }

    fn validate_message(
        &self,
        receiver: HWND,
        client: POINT,
        deadline: Deadline,
    ) -> Result<isize, AdapterError> {
        deadline
            .ensure_remaining()
            .map_err(|error| self.account_for_prior_delivery(error))?;
        if !self.owns(receiver) {
            return Err(self.account_for_prior_delivery(AdapterError::new(
                ErrorCode::StaleRef,
                "The pointer receiver no longer belongs to the target window",
            )));
        }
        ensure_client_point(receiver, client)
            .and_then(|()| pack_point(client))
            .map_err(|error| self.account_for_prior_delivery(error))
    }

    pub(super) fn owns(&self, receiver: HWND) -> bool {
        identity(self.root) == Some((self.root_thread_id, self.root_process_id))
            && identity(receiver).is_some_and(|(thread, process_id)| {
                process_id == self.root_process_id
                    && self
                        .held
                        .is_none_or(|held| held.thread_id == thread && held.receiver == receiver)
            })
            && (receiver == self.root || unsafe { IsChild(self.root, receiver) } != 0)
    }

    fn send(
        &mut self,
        receiver: HWND,
        payload: PointerMessage,
        deadline: Deadline,
    ) -> Result<(), AdapterError> {
        deadline
            .ensure_remaining()
            .map_err(|error| self.account_for_prior_delivery(error))?;
        if !self.owns(receiver)
            || payload.press.is_some_and(|press| {
                identity(receiver) != Some((press.thread_id, self.root_process_id))
            })
        {
            return Err(self.account_for_prior_delivery(AdapterError::new(
                ErrorCode::StaleRef,
                "The pointer receiver changed before message dispatch",
            )));
        }
        if payload.kind != WM_LBUTTONUP {
            crate::system::background::check_target(self.root)
                .map_err(|error| self.account_for_prior_delivery(error))?;
        }
        let timeout_ms = deadline.remaining_ms().clamp(1, 2_000) as u32;
        if matches!(payload.kind, WM_LBUTTONDOWN | WM_LBUTTONUP) {
            self.held = payload.press;
        }
        let mut result = 0usize;
        if unsafe {
            SendMessageTimeoutW(
                receiver,
                payload.kind,
                payload.flags,
                payload.point,
                SMTO_ABORTIFHUNG | SMTO_BLOCK,
                timeout_ms,
                &mut result,
            )
        } != 0
        {
            self.delivered_any = true;
            return Ok(());
        }
        let win32_error = unsafe { GetLastError() };
        let denied = win32_error == ERROR_ACCESS_DENIED;
        Err(AdapterError::new(
            if denied {
                ErrorCode::PermDenied
            } else {
                ErrorCode::Timeout
            },
            "The target did not complete the background pointer message",
        )
        .with_details(serde_json::json!({
            "win32_error": win32_error,
            "message": payload.kind,
            "method": "SendMessageTimeout",
        }))
        .with_disposition(if denied && !self.delivered_any {
            DeliverySemantics::not_delivered()
        } else if denied {
            DeliverySemantics::delivered_unverified()
        } else {
            DeliverySemantics::uncertain()
        }))
    }

    fn account_for_prior_delivery(&self, error: AdapterError) -> AdapterError {
        error.with_disposition(if self.delivered_any || self.held.is_some() {
            DeliverySemantics::delivered_unverified()
        } else {
            DeliverySemantics::not_delivered()
        })
    }

    fn invalid_state(&self, message: &str) -> AdapterError {
        self.account_for_prior_delivery(AdapterError::new(ErrorCode::InvalidArgs, message))
    }
}

impl Drop for MenuPointer {
    fn drop(&mut self) {
        let Some(held) = self.held.take() else {
            return;
        };
        if !self.owns(held.receiver)
            || identity(held.receiver).is_none_or(|(thread_id, _)| thread_id != held.thread_id)
        {
            return;
        }
        let Ok(lparam) = pack_point(held.client) else {
            return;
        };
        let mut result = 0usize;
        unsafe {
            SendMessageTimeoutW(
                held.receiver,
                WM_LBUTTONUP,
                0,
                lparam,
                SMTO_ABORTIFHUNG | SMTO_BLOCK,
                CLEANUP_TIMEOUT_MS,
                &mut result,
            );
        }
    }
}

fn identity(window: HWND) -> Option<(u32, u32)> {
    if window.is_null() || unsafe { IsWindow(window) } == 0 {
        return None;
    }
    let mut process_id = 0;
    let thread_id = unsafe { GetWindowThreadProcessId(window, &mut process_id) };
    (thread_id != 0 && process_id != 0).then_some((thread_id, process_id))
}

fn is_access_denied(error: &AdapterError) -> bool {
    error.code == ErrorCode::PermDenied
}

#[cfg(test)]
#[path = "menu_pointer_tests.rs"]
mod tests;
