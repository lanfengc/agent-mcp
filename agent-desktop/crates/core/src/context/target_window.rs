use super::CommandContext;
use crate::{
    AdapterError, AppError, DeliverySemantics, ErrorCode, RefEntry, SnapshotSurface, WindowInfo,
};

impl CommandContext {
    pub fn with_target_window(mut self, window: WindowInfo) -> Self {
        self.target_window = Some(window);
        self
    }

    pub fn target_window(&self) -> Option<&str> {
        self.target_window.as_ref().map(|window| window.id.as_str())
    }

    pub fn target_window_identity(&self) -> Option<&WindowInfo> {
        self.target_window.as_ref()
    }

    pub fn check_ref_window(&self, entry: &RefEntry) -> Result<(), AppError> {
        if self.target_window_identity().is_some_and(|target| {
            entry.source.source_window_id.as_deref() != Some(target.id.as_str())
                || entry.source.source_surface != SnapshotSurface::Window
                || entry.process.pid != target.pid
                || entry.process.process_instance != target.process_instance
        }) {
            return Err(AdapterError::new(
                ErrorCode::PolicyDenied,
                "The element ref is outside the action plan window",
            )
            .with_disposition(DeliverySemantics::not_delivered())
            .into());
        }
        Ok(())
    }
}

#[cfg(test)]
#[path = "target_window_tests.rs"]
mod tests;
