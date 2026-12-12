use crate::adapter::WindowsAdapter;
use agent_desktop_core::{
    AdapterError, BackgroundClickOptions, BackgroundHoverOptions, BackgroundMenuLinkOptions,
    BackgroundMenuOptions, ClipboardContent, ClipboardFormat, Deadline, DragParams, InputOps,
    InteractionLease, InteractionPolicy, KeyCombo, MouseEvent, OperationReport, Point, WindowInfo,
};

impl InputOps for WindowsAdapter {
    fn select_menu_link_background(
        &self,
        window: &WindowInfo,
        options: &BackgroundMenuLinkOptions,
        deadline: Deadline,
        _lease: &InteractionLease,
    ) -> Result<OperationReport, AdapterError> {
        crate::input::mouse::mouse_op_link::select_menu_link_background(window, options, deadline)
    }

    fn hover_click_background(
        &self,
        window: &WindowInfo,
        options: &BackgroundMenuOptions,
        deadline: Deadline,
        _lease: &InteractionLease,
    ) -> Result<OperationReport, AdapterError> {
        crate::input::mouse::mouse_op_menu::hover_click_background(window, options, deadline)
    }

    fn background_hover(
        &self,
        window: &WindowInfo,
        point: Point,
        options: BackgroundHoverOptions,
        lease: &InteractionLease,
    ) -> Result<OperationReport, AdapterError> {
        crate::input::mouse::mouse_move_background::post_background_hover(
            window,
            point,
            options,
            lease.deadline(),
        )
    }

    fn background_move(
        &self,
        window: &WindowInfo,
        point: Point,
        client: bool,
        lease: &InteractionLease,
    ) -> Result<OperationReport, AdapterError> {
        crate::input::mouse::mouse_move_background::post_background_move(
            window,
            point,
            client,
            lease.deadline(),
        )
    }

    fn background_wheel(
        &self,
        window: &WindowInfo,
        event: MouseEvent,
        client: bool,
        lease: &InteractionLease,
    ) -> Result<OperationReport, AdapterError> {
        crate::input::mouse::mouse_wheel_background::send_background_wheel(
            window,
            event,
            client,
            lease.deadline(),
        )
    }

    fn background_click(
        &self,
        window: &WindowInfo,
        point: Point,
        options: BackgroundClickOptions,
        lease: &InteractionLease,
    ) -> Result<OperationReport, AdapterError> {
        crate::input::mouse::mouse_background::post_background_click(
            window,
            point,
            options,
            lease.deadline(),
        )
    }

    fn mouse_click_for_window(
        &self,
        window_id: &str,
        event: MouseEvent,
        policy: InteractionPolicy,
        lease: &InteractionLease,
    ) -> Result<OperationReport, AdapterError> {
        crate::actions::window_click::click_window(window_id, event, policy, lease.deadline())
    }

    fn mouse_event(
        &self,
        event: MouseEvent,
        lease: &InteractionLease,
    ) -> Result<OperationReport, AdapterError> {
        let report = OperationReport::pointer_dispatched(&event, false);
        crate::input::mouse::synthesize_mouse(event, lease.deadline())?;
        Ok(report)
    }

    /// A standalone key edge has no daemon to own the hold across a request
    /// boundary, so it rejects the same way macOS's `key_event` does -
    /// the atomic `press`/`type` composers live in the
    /// `execute_action` physical legs, not here.
    fn key_event(
        &self,
        combo: &KeyCombo,
        down: bool,
        _lease: &InteractionLease,
    ) -> Result<(), AdapterError> {
        crate::input::keyboard::reject_standalone_key_state(combo, down)
    }

    fn drag(
        &self,
        params: DragParams,
        lease: &InteractionLease,
    ) -> Result<OperationReport, AdapterError> {
        let report = OperationReport::drag_dispatched(&params);
        crate::input::drag::synthesize_drag(params, lease.deadline())?;
        Ok(report)
    }

    fn background_drag(
        &self,
        window: &WindowInfo,
        params: DragParams,
        client: bool,
        lease: &InteractionLease,
    ) -> Result<OperationReport, AdapterError> {
        crate::input::mouse::mouse_drag_background::send_background_drag(
            window,
            params,
            client,
            lease.deadline(),
        )
    }

    fn clear_clipboard(&self, lease: &InteractionLease) -> Result<OperationReport, AdapterError> {
        crate::input::clipboard::clear(lease.deadline())?;
        Ok(OperationReport::clipboard_written("clipboard-clear", false))
    }

    fn get_clipboard_content(
        &self,
        format: ClipboardFormat,
        deadline: Deadline,
    ) -> Result<Option<ClipboardContent>, AdapterError> {
        crate::input::clipboard::get_clipboard_content(format, deadline)
    }

    fn set_clipboard_content(
        &self,
        content: &ClipboardContent,
        lease: &InteractionLease,
    ) -> Result<OperationReport, AdapterError> {
        crate::input::clipboard::set_content(content, lease.deadline())?;
        Ok(OperationReport::clipboard_written("clipboard-set", false))
    }
}
