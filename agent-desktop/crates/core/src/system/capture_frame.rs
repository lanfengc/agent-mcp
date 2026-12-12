use crate::Rect;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct CaptureFrame {
    pub(crate) window_bounds: Rect,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) window_dpi: Option<u32>,
}
