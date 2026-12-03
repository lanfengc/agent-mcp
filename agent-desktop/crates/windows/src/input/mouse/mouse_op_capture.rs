use agent_desktop_core::{AdapterError, Deadline, ErrorCode};

use crate::system::capture::capture_window::{WindowFrame, capture_window_frame};
use crate::system::window::window_enum::WindowHandle;

pub(super) fn read_patch(
    root: isize,
    bounds: [i32; 4],
    deadline: Deadline,
) -> Result<Vec<u8>, AdapterError> {
    deadline.ensure_remaining()?;
    let frame = capture_window_frame(root as WindowHandle, deadline)?;
    deadline.ensure_remaining()?;
    crop_client_patch(frame, bounds)
}

fn crop_client_patch(frame: WindowFrame, bounds: [i32; 4]) -> Result<Vec<u8>, AdapterError> {
    let WindowFrame {
        pixels,
        width,
        height,
        window,
        origin,
    } = frame;
    let expected_len = usize::try_from(width)
        .ok()
        .and_then(|value| value.checked_mul(height as usize))
        .and_then(|value| value.checked_mul(4));
    if expected_len != Some(pixels.len()) {
        return Err(AdapterError::new(
            ErrorCode::ActionFailed,
            "The menu frame has invalid pixel data",
        ));
    }
    let x = i64::from(origin.x) - i64::from(window.left) + i64::from(bounds[0]);
    let y = i64::from(origin.y) - i64::from(window.top) + i64::from(bounds[1]);
    let patch_width = i64::from(bounds[2]) - i64::from(bounds[0]);
    let patch_height = i64::from(bounds[3]) - i64::from(bounds[1]);
    if x < 0
        || y < 0
        || patch_width <= 0
        || patch_height <= 0
        || x + patch_width > i64::from(width)
        || y + patch_height > i64::from(height)
    {
        return Err(AdapterError::new(
            ErrorCode::StaleRef,
            "The menu patch no longer fits the target window frame",
        ));
    }
    let stride = width as usize * 4;
    let row_bytes = patch_width as usize * 4;
    let rows = patch_height as usize;
    let start_x = x as usize * 4;
    let start_y = y as usize;
    let mut patch = Vec::with_capacity(row_bytes * rows);
    for row in 0..rows {
        let start = (start_y + row) * stride + start_x;
        let end = start + row_bytes;
        let values = pixels.get(start..end).ok_or_else(|| {
            AdapterError::new(
                ErrorCode::ActionFailed,
                "The menu frame has invalid pixel data",
            )
        })?;
        patch.extend_from_slice(values);
    }
    Ok(patch)
}

#[cfg(test)]
#[path = "mouse_op_capture_tests.rs"]
mod tests;
