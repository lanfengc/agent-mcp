use agent_desktop_core::{
    ActionResult, AdapterError, AdapterSession, AppInfo, Deadline, DeliverySemantics,
    DismissAllNotificationsRequest, DismissNotificationRequest, DisplayInfo, FrontProcess,
    FrontView, FrontWindow, ImageBuffer, InteractionLease, InteractionPolicy, KeyCombo,
    NotificationActionRequest, NotificationFilter, NotificationInfo, ObservationOps,
    OperationReport, PermissionReport, ProcessIdentity, Rect, ScreenshotTarget, SessionAffinity,
    SignalBaseline, SignalFilter, SnapshotSurface, SurfaceOpening, SystemOps, WindowFilter,
    WindowInfo, WindowOp, system::launch_options::LaunchOptions,
    system::process_state::ProcessState,
};

use crate::system::capture::screenshot as capture;
use crate::system::key_dispatch_background::{
    press_for_window_background, type_for_window_background,
};
use crate::{adapter::WindowsAdapter, system::escape_popup, system::window::window_front};
#[cfg(target_os = "windows")]
#[path = "tcp_listener.rs"]
pub(crate) mod tcp_listener;

impl SystemOps for WindowsAdapter {
    fn update_cursor_overlay(
        &self,
        control: &agent_desktop_core::CursorOverlayControl,
    ) -> Result<(), AdapterError> {
        crate::system::cursor_overlay::spawn::update(control)
    }

    fn run_cursor_overlay_child(&self) -> Option<Result<(), AdapterError>> {
        crate::system::cursor_overlay::child::entry_from_env()
    }

    /// Acquires a token-scoped lock or validates an inherited lease handle.
    #[cfg(target_os = "windows")]
    fn acquire_interaction_lease(
        &self,
        deadline: Deadline,
    ) -> Result<InteractionLease, AdapterError> {
        match std::env::var(crate::system::interaction_lease::INTERACTION_LEASE_HANDLE_ENV) {
            Ok(value) => {
                let raw = value.parse::<isize>().map_err(|_| {
                    AdapterError::new(
                        agent_desktop_core::ErrorCode::InvalidArgs,
                        "Inherited interaction lease handle must be a valid integer",
                    )
                })?;
                crate::system::interaction_lease::adopt_inherited(raw, deadline)
            }
            Err(_) => crate::system::interaction_lease::acquire(deadline),
        }
    }

    fn activate_renderer_accessibility(
        &self,
        process: ProcessIdentity,
        lease: &InteractionLease,
    ) -> Result<(), AdapterError> {
        self.note_renderer_activation_attempted(process);
        let settled = lease.deadline().remaining();
        if settled.is_zero() {
            return Ok(());
        }
        std::thread::sleep(settled.min(std::time::Duration::from_millis(50)));
        Ok(())
    }

    fn permission_report(&self, deadline: Deadline) -> Result<PermissionReport, AdapterError> {
        crate::system::permissions::report(deadline)
    }

    fn request_permissions(
        &self,
        lease: &InteractionLease,
    ) -> Result<PermissionReport, AdapterError> {
        crate::system::permissions::request_report(lease.deadline())
    }

    fn unknown_accessibility_means_unsupported(&self) -> bool {
        true
    }

    /// Advertises only surfaces backed by a Windows resolver.
    fn supported_surfaces(&self) -> Vec<SnapshotSurface> {
        vec![
            SnapshotSurface::Window,
            SnapshotSurface::Focused,
            SnapshotSurface::Sheet,
            SnapshotSurface::Menu,
            SnapshotSurface::Popover,
            SnapshotSurface::StartMenu,
            SnapshotSurface::Taskbar,
            SnapshotSurface::SystemTray,
            SnapshotSurface::SystemTrayOverflow,
            SnapshotSurface::ActionCenter,
        ]
    }

    /// Opens and verifies a shell surface under the caller's focus policy.
    fn open_system_surface(
        &self,
        surface: SnapshotSurface,
        policy: InteractionPolicy,
        lease: &InteractionLease,
    ) -> Result<SurfaceOpening, AdapterError> {
        crate::system::shell::shell_surface_open::open_surface(surface, policy, lease.deadline())
    }

    /// Reads the focused window through the same identity path as `list_windows`.
    fn focused_window(&self, deadline: Deadline) -> Result<Option<WindowInfo>, AdapterError> {
        let filter = WindowFilter {
            focused_only: true,
            app: None,
        };
        let windows = self.list_windows(&filter, deadline)?;
        Ok(windows.into_iter().next())
    }

    /// Returns process liveness for core's responsiveness check.
    fn process_state(
        &self,
        process: ProcessIdentity,
        deadline: Deadline,
    ) -> Result<ProcessState, AdapterError> {
        crate::system::process_state::process_state_impl(process, deadline)
    }

    fn is_protected_process(&self, identifier: &str) -> bool {
        crate::system::app_ops::is_protected_process(identifier)
    }

    fn launch_app(
        &self,
        id: &str,
        options: &LaunchOptions,
        lease: InteractionLease,
    ) -> Result<agent_desktop_core::system::launch_result::LaunchResult, AdapterError> {
        crate::system::launch::launch_app_impl(id, options, lease)
    }

    fn process_owns_tcp_listener(
        &self,
        process: ProcessIdentity,
        port: u16,
        deadline: Deadline,
    ) -> Result<bool, AdapterError> {
        tcp_listener::owns_listener(&process, port, deadline)
    }

    fn close_app(
        &self,
        app: &AppInfo,
        force: bool,
        lease: &InteractionLease,
        _policy: agent_desktop_core::InteractionPolicy,
    ) -> Result<OperationReport, AdapterError> {
        crate::system::close::close_app_report(app, force, lease.deadline())
    }

    fn allow_focus_return(&self) -> bool {
        matches!(super::background::background_only(), Ok(false))
    }

    fn read_front(&self, deadline: Deadline) -> Result<FrontView, AdapterError> {
        window_front::read_front(deadline)
    }

    fn front_process(&self, pid: u32) -> Option<FrontProcess> {
        window_front::front_process(pid)
    }

    fn spawned_descendants(&self, root: u32, since_ms: u64) -> Option<Vec<u32>> {
        window_front::spawned_descendants(root, since_ms)
    }

    fn keep_below(
        &self,
        window: &FrontWindow,
        above: &FrontWindow,
        _lease: &InteractionLease,
    ) -> Result<(), AdapterError> {
        window_front::keep_below(window, above)
    }

    fn give_back(&self, win: &FrontWindow, lease: &InteractionLease) -> Result<(), AdapterError> {
        window_front::give_back(win, lease)
    }

    fn window_op(
        &self,
        win: &WindowInfo,
        op: WindowOp,
        policy: agent_desktop_core::InteractionPolicy,
        lease: &InteractionLease,
    ) -> Result<OperationReport, AdapterError> {
        crate::system::window::window_op::window_op_report(win, op, policy, lease.deadline())
    }

    fn resolve_window_strict(
        &self,
        win: &WindowInfo,
        deadline: Deadline,
    ) -> Result<WindowInfo, AdapterError> {
        crate::system::window::window_resolve::resolve_window_strict(win, deadline)
    }

    fn focus_window(
        &self,
        win: &WindowInfo,
        lease: &InteractionLease,
    ) -> Result<DeliverySemantics, AdapterError> {
        crate::system::window::window_activate::focus_window(win, lease)
    }

    fn list_displays(&self, deadline: Deadline) -> Result<Vec<DisplayInfo>, AdapterError> {
        crate::system::display::list_displays_live(deadline)
    }
    #[cfg(target_os = "windows")]
    fn screenshot(
        &self,
        target: ScreenshotTarget,
        deadline: Deadline,
    ) -> Result<ImageBuffer, AdapterError> {
        capture::screenshot(target, deadline)
    }
    #[cfg(target_os = "windows")]
    fn capture_screenshot(
        &self,
        target: ScreenshotTarget,
        deadline: Deadline,
        allow_restore: bool,
    ) -> Result<agent_desktop_core::ScreenshotCapture, AdapterError> {
        capture::capture_screenshot(target, deadline, allow_restore)
    }
    #[cfg(target_os = "windows")]
    fn ocr_image(
        &self,
        image: &ImageBuffer,
        language: Option<&str>,
        deadline: Deadline,
    ) -> Result<agent_desktop_core::OcrResult, AdapterError> {
        crate::system::ocr::recognize(image, language, deadline)
    }
    #[cfg(target_os = "windows")]
    fn capture_bounds(
        &self,
        window: &WindowInfo,
        image_width: u32,
        image_height: u32,
    ) -> Result<Option<Rect>, AdapterError> {
        Ok(capture::capture_bounds(window, image_width, image_height))
    }
    #[cfg(target_os = "windows")]
    fn screenshot_window_frame(
        &self,
        window: &WindowInfo,
        deadline: Deadline,
    ) -> Result<ImageBuffer, AdapterError> {
        capture::capture_window(window, deadline, true).map(|capture| capture.image)
    }
    fn press_key_for_app(
        &self,
        process: ProcessIdentity,
        combo: &KeyCombo,
        policy: InteractionPolicy,
        lease: &InteractionLease,
    ) -> Result<ActionResult, AdapterError> {
        crate::system::key_dispatch::press_for_app_impl(process, combo, policy, lease.deadline())
    }

    fn press_key_for_window(
        &self,
        window: &WindowInfo,
        combo: &KeyCombo,
        _policy: InteractionPolicy,
        lease: &InteractionLease,
    ) -> Result<ActionResult, AdapterError> {
        crate::system::window::window_input::press(window, combo, lease)
    }

    fn press_key_background(
        &self,
        window: &WindowInfo,
        combo: &KeyCombo,
        receiver_id: Option<&str>,
        lease: &InteractionLease,
    ) -> Result<ActionResult, AdapterError> {
        press_for_window_background(window, combo, receiver_id, lease.deadline())
    }

    fn type_text_background(
        &self,
        window: &WindowInfo,
        text: &str,
        receiver_id: Option<&str>,
        lease: &InteractionLease,
    ) -> Result<ActionResult, AdapterError> {
        type_for_window_background(window, text, receiver_id, lease.deadline())
    }

    fn close_transient_surface(
        &self,
        process: &ProcessIdentity,
        window: Option<&WindowInfo>,
        policy: InteractionPolicy,
        lease: &InteractionLease,
    ) -> Result<Option<ActionResult>, AdapterError> {
        escape_popup::close_transient_surface(process, window, policy, lease.deadline())
    }

    fn is_blocked_combo(&self, combo: &KeyCombo) -> bool {
        crate::input::blocked_combo::is_blocked(combo)
    }

    fn open_session(
        &self,
        _affinity: &SessionAffinity,
        deadline: Deadline,
    ) -> Result<Box<dyn AdapterSession>, AdapterError> {
        Ok(Box::new(crate::system::runtime::session::open(deadline)?))
    }

    fn wait_for_menu(
        &self,
        process: ProcessIdentity,
        open: bool,
        deadline: Deadline,
    ) -> Result<(), AdapterError> {
        crate::system::wait::wait_for_menu(process, open, deadline)
    }

    /// Captures the window, app and surface signal baseline.
    fn capture_signal_baseline(
        &self,
        filter: &SignalFilter,
        deadline: Deadline,
    ) -> Result<SignalBaseline, AdapterError> {
        crate::system::signal::signals::capture_signal_baseline_impl(filter, deadline)
    }

    /// Headed reads need a lease; open-center reads stay headless.
    fn list_notifications(
        &self,
        filter: &NotificationFilter,
        policy: InteractionPolicy,
        deadline: Deadline,
        lease: Option<&InteractionLease>,
    ) -> Result<Vec<NotificationInfo>, AdapterError> {
        if policy.allow_focus_steal && lease.is_none() {
            return Err(AdapterError::internal(
                "Headed notification observation requires an interaction lease",
            ));
        }
        crate::notifications::list::list_notifications(filter, policy, deadline)
    }

    /// Mutates only after the notification identity and policy are verified.
    fn dismiss_notification(
        &self,
        request: DismissNotificationRequest<'_>,
        _lease: &InteractionLease,
    ) -> Result<NotificationInfo, AdapterError> {
        crate::notifications::actions::dismiss_notification(
            request.index,
            request.app_filter,
            Some(request.identity),
            request.policy,
            _lease.deadline(),
        )
    }

    fn dismiss_all_notifications(
        &self,
        request: DismissAllNotificationsRequest<'_>,
        _lease: &InteractionLease,
    ) -> Result<(Vec<NotificationInfo>, Vec<AdapterError>), AdapterError> {
        crate::notifications::actions::dismiss_all(
            request.app_filter,
            request.policy,
            _lease.deadline(),
        )
    }
    fn notification_action(
        &self,
        request: NotificationActionRequest<'_>,
        _lease: &InteractionLease,
    ) -> Result<ActionResult, AdapterError> {
        crate::notifications::actions::notification_action(
            request.index,
            Some(request.identity),
            request.action_name,
            request.policy,
            _lease.deadline(),
        )
    }
}

#[cfg(test)]
#[path = "adapter_tests.rs"]
mod tests;
