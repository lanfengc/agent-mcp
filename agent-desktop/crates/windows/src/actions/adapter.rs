//! `ActionOps` for the Windows adapter: declared foreground effects, action
//! dispatch and scroll-into-view.

use agent_desktop_core::actions::action_request::ActionRequest;
use agent_desktop_core::{
    Action, ActionOps, ActionResult, AdapterError, Deadline, DeclaredEffect, Effect,
    InputForeground, InteractionLease, InteractionPolicy, NativeHandle, RefEntry, WindowInfo,
};

use crate::adapter::WindowsAdapter;

impl ActionOps for WindowsAdapter {
    fn prepare_ref_input(&self, entry: &RefEntry, deadline: Deadline) -> Result<(), AdapterError> {
        use crate::system::window::{window_input, window_resolve::resolve_window_strict};
        use agent_desktop_core::SystemOps;

        if !self.auto_foreground_for_ref(entry) {
            return Ok(());
        }
        let expected = self.resolve_ref_focus_window(entry, deadline)?;
        let window = resolve_window_strict(&expected, deadline).map_err(AdapterError::unsent)?;
        if window.state.minimized == Some(true) {
            let lease = self.acquire_interaction_lease(deadline)?;
            window_input::prepare(&expected, lease.deadline())?;
        }
        Ok(())
    }

    fn auto_foreground_for_ref(&self, entry: &RefEntry) -> bool {
        !entry.source.is_process_owned()
            && entry.source.source_window_id.is_some()
            && matches!(crate::system::background::background_only(), Ok(false))
    }

    fn temporary_foreground<'a>(
        &self,
        window: &'a WindowInfo,
        lease: &'a InteractionLease,
        pointer: bool,
    ) -> Result<Box<dyn InputForeground + 'a>, AdapterError> {
        Ok(Box::new(
            crate::system::window::window_input::ForegroundInput::acquire(window, lease, pointer)?,
        ))
    }

    fn foreground_effect(
        &self,
        _handle: &NativeHandle,
        request: &ActionRequest,
        _deadline: Deadline,
    ) -> Result<Option<DeclaredEffect>, AdapterError> {
        Ok(match request.action {
            Action::SetFocus => Some(DeclaredEffect {
                effect: Effect::FocusSteal,
                kind: "focus",
            }),
            _ => None,
        })
    }

    fn execute_action(
        &self,
        handle: &NativeHandle,
        request: ActionRequest,
        lease: &InteractionLease,
    ) -> Result<ActionResult, AdapterError> {
        crate::actions::dispatch::execute_action_impl(handle, request, lease)
    }

    fn scroll_into_view(
        &self,
        handle: &NativeHandle,
        policy: InteractionPolicy,
        lease: &InteractionLease,
    ) -> Result<(), AdapterError> {
        crate::actions::scroll_into_view::scroll_into_view_outcome(handle, lease, policy)
            .map(|_| ())
    }
}
