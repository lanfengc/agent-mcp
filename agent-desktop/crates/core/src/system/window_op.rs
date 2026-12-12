use serde::{Deserialize, Serialize};

use crate::{AdapterError, Effect, InteractionPolicy};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum WindowOp {
    Resize { width: f64, height: f64 },
    Move { x: f64, y: f64 },
    Minimize,
    Maximize,
    Restore,
}

impl WindowOp {
    /// Ordinary restore may activate the application. Windows also supports
    /// an explicit restore without activation in background-only mode.
    pub fn require_unminimize_allowed(policy: InteractionPolicy) -> Result<(), AdapterError> {
        policy.require(Effect::FocusSteal, "restore of a minimized window")
    }
}

#[cfg(test)]
#[path = "window_op_tests.rs"]
mod tests;
