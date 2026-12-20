use agent_desktop_core::{
    AdapterError, BackgroundMenuLinkOptions, BackgroundMenuOptions, Deadline, DeliverySemantics,
    ErrorCode, Point, WindowInfo,
};
use windows_sys::Win32::Foundation::{HWND, POINT, RECT};
use windows_sys::Win32::Graphics::Gdi::ClientToScreen;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GetClientRect, GetWindowThreadProcessId, IsChild, IsIconic, IsWindow, IsWindowVisible,
};

use crate::system::window::window_identity::WindowIdentityEvidence;
use crate::system::window::window_input;
use crate::system::window::window_ops::parse_handle;

use super::menu_pointer::MenuPointer;
use super::mouse_background::{ensure_client_point, point_to_native};
use super::mouse_move_background::hover_target_and_client_point;

pub(super) struct MenuTarget {
    pub(super) root: HWND,
    pub(super) receiver: HWND,
    pub(super) anchor: POINT,
    pub(super) item: POINT,
    pub(super) away: POINT,
    pub(super) root_item: POINT,
    root_size: [i32; 2],
}

impl MenuTarget {
    pub(super) fn click_at(
        &self,
        window: &WindowInfo,
        point: POINT,
        hold: std::time::Duration,
        deadline: Deadline,
    ) -> Result<(), AdapterError> {
        let mut button = MenuPointer::new(self.root)?;
        button.left_click(self.receiver, point, hold, deadline)?;
        self.verify(window, deadline)
    }

    pub(super) fn move_away(&self, window: &WindowInfo, pointer: &mut MenuPointer) -> Option<bool> {
        let deadline = Deadline::after(350).ok()?;
        for point in [self.away, self.away_micro(), self.away] {
            self.verify_cleanup(window).ok()?;
            pointer.move_to(self.receiver, point, deadline).ok()?;
            std::thread::sleep(std::time::Duration::from_millis(35));
        }
        Some(true)
    }

    pub(super) fn resolve(
        window: &WindowInfo,
        options: &BackgroundMenuOptions,
        deadline: Deadline,
    ) -> Result<Self, AdapterError> {
        Self::resolve_points(
            window,
            &options.anchor,
            &options.item,
            &options.away,
            deadline,
        )
    }

    pub(super) fn resolve_for_link(
        window: &WindowInfo,
        options: &BackgroundMenuLinkOptions,
        deadline: Deadline,
    ) -> Result<Self, AdapterError> {
        Self::resolve_points(
            window,
            &options.anchor,
            &options.anchor,
            &options.away,
            deadline,
        )
    }

    fn resolve_points(
        window: &WindowInfo,
        anchor_point: &Point,
        item_point: &Point,
        away_point: &Point,
        deadline: Deadline,
    ) -> Result<Self, AdapterError> {
        let live = window_input::prepare(window, deadline)?;
        if window.state.minimized != Some(true)
            && window.bounds.is_some()
            && window.bounds != live.bounds
        {
            return Err(stale(
                "The window moved or resized after its client coordinates were observed",
            ));
        }
        let root = parse_handle(&live.id);
        if root.is_null() || unsafe { IsIconic(root) } != 0 || unsafe { IsWindowVisible(root) } == 0
        {
            return Err(stale("The menu root is unavailable or minimized"));
        }
        let (anchor_receiver, anchor) = resolve_point(root, anchor_point, deadline)?;
        let (item_receiver, item) = resolve_point(root, item_point, deadline)?;
        let (away_receiver, away) = resolve_point(root, away_point, deadline)?;
        if anchor_receiver != item_receiver || anchor_receiver != away_receiver {
            return Err(stale("The three menu points do not share one input window"));
        }
        let root_item = point_to_native(item_point)?;
        let root_size = client_size(root)?;
        let target = Self {
            root,
            receiver: anchor_receiver,
            anchor,
            item,
            away,
            root_item,
            root_size,
        };
        target.verify(window, deadline)?;
        Ok(target)
    }

    pub(super) fn verify(
        &self,
        window: &WindowInfo,
        deadline: Deadline,
    ) -> Result<(), AdapterError> {
        deadline.ensure_remaining()?;
        let evidence = WindowIdentityEvidence::from_info(self.root, window)
            .ok_or_else(|| stale("The menu window lacks process-instance evidence"))?;
        evidence.verify_stored()?;
        crate::system::background::check_target(self.root)?;
        if client_size(self.root)? != self.root_size {
            return Err(stale("The menu root client area changed before dispatch"));
        }
        if unsafe { IsWindow(self.receiver) } == 0
            || (self.receiver != self.root && unsafe { IsChild(self.root, self.receiver) } == 0)
            || unsafe { IsIconic(self.root) } != 0
            || unsafe { IsWindowVisible(self.receiver) } == 0
        {
            return Err(stale("The menu input window is no longer live and visible"));
        }
        let mut owner = 0u32;
        unsafe { GetWindowThreadProcessId(self.receiver, &mut owner) };
        if owner == 0 || owner != window.pid.get() {
            return Err(stale(
                "The menu input window no longer belongs to the expected process",
            ));
        }
        for point in [self.anchor, self.item, self.away] {
            ensure_client_point(self.receiver, point)?;
        }
        Ok(())
    }

    pub(super) fn verify_item_hit(
        &self,
        item: &Point,
        deadline: Deadline,
    ) -> Result<(), AdapterError> {
        let (receiver, client) = resolve_point(self.root, item, deadline)?;
        if receiver != self.receiver || client.x != self.item.x || client.y != self.item.y {
            return Err(stale(
                "The menu item no longer resolves to its original input point",
            ));
        }
        Ok(())
    }

    pub(super) fn verify_cleanup(&self, window: &WindowInfo) -> Result<(), AdapterError> {
        let evidence = WindowIdentityEvidence::from_info(self.root, window)
            .ok_or_else(|| stale("The menu window lacks process-instance evidence"))?;
        evidence.verify_stored()?;
        if unsafe { IsWindow(self.receiver) } == 0
            || (self.receiver != self.root && unsafe { IsChild(self.root, self.receiver) } == 0)
        {
            return Err(stale(
                "The original menu input window detached after the click",
            ));
        }
        let mut owner = 0u32;
        unsafe { GetWindowThreadProcessId(self.receiver, &mut owner) };
        if owner != window.pid.get() {
            return Err(stale(
                "The original menu input window changed process owner",
            ));
        }
        ensure_client_point(self.receiver, self.away)?;
        ensure_client_point(self.receiver, self.away_micro())
    }

    pub(super) fn capture_bounds(&self, width: u32, height: u32) -> Result<[i32; 4], AdapterError> {
        let width = i32::try_from(width).map_err(|_| invalid("The template is too wide"))?;
        let height = i32::try_from(height).map_err(|_| invalid("The template is too tall"))?;
        let x1 = self.root_item.x - width / 2;
        let y1 = self.root_item.y - height / 2;
        let x2 = x1
            .checked_add(width)
            .ok_or_else(|| invalid("The template width overflows"))?;
        let y2 = y1
            .checked_add(height)
            .ok_or_else(|| invalid("The template height overflows"))?;
        ensure_client_point(self.root, POINT { x: x1, y: y1 })?;
        ensure_client_point(
            self.root,
            POINT {
                x: x2 - 1,
                y: y2 - 1,
            },
        )?;
        Ok([x1, y1, x2, y2])
    }

    pub(super) fn anchor_offset(&self, dx: i32) -> Result<POINT, AdapterError> {
        let point = POINT {
            x: self.anchor.x + dx,
            y: self.anchor.y,
        };
        ensure_client_point(self.receiver, point)?;
        Ok(point)
    }

    pub(super) fn away_micro(&self) -> POINT {
        self.micro(self.away)
    }

    fn micro(&self, point: POINT) -> POINT {
        for dx in [2, -2] {
            let candidate = POINT {
                x: point.x + dx,
                y: point.y,
            };
            if ensure_client_point(self.receiver, candidate).is_ok() {
                return candidate;
            }
        }
        point
    }
}

fn resolve_point(
    root: HWND,
    point: &Point,
    deadline: Deadline,
) -> Result<(HWND, POINT), AdapterError> {
    point.validate()?;
    let mut root_client = point_to_native(point)?;
    ensure_client_point(root, root_client)?;
    if unsafe { ClientToScreen(root, &mut root_client) } == 0 {
        return Err(stale("The menu root could not convert a client point"));
    }
    let screen = Point {
        x: f64::from(root_client.x),
        y: f64::from(root_client.y),
    };
    hover_target_and_client_point(root, &screen, deadline)
}

fn client_size(window: HWND) -> Result<[i32; 2], AdapterError> {
    let mut rect = RECT::default();
    if unsafe { GetClientRect(window, &mut rect) } == 0 {
        return Err(stale("The menu window client area is unavailable"));
    }
    Ok([rect.right - rect.left, rect.bottom - rect.top])
}

fn invalid(message: &str) -> AdapterError {
    AdapterError::new(ErrorCode::InvalidArgs, message)
        .with_disposition(DeliverySemantics::not_delivered())
}

fn stale(message: &str) -> AdapterError {
    AdapterError::new(ErrorCode::StaleRef, message)
        .with_disposition(DeliverySemantics::not_delivered())
}
