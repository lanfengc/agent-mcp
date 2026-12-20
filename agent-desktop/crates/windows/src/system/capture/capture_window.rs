//! Legacy window capture via `PrintWindow` and a pump-liveness pre-probe.
//!
//! Call order owned by the caller: corroborate window identity first, then
//! invoke [`capture_window`]. This module refuses a destroyed handle before
//! the pump probe so a gone window is not mislabelled `APP_UNRESPONSIVE`,
//! then probes responsiveness, then issues `PrintWindow`. The native
//! `PrintWindow` symbol is imported from user32.dll locally because the
//! windows-sys binding sits behind Win32_Storage_Xps, which this crate does
//! not enable.

use agent_desktop_core::{AdapterError, Deadline, ErrorCode, ImageBuffer, ImageFormat};

pub(crate) use super::gdi_surface::gdi_balance;
use super::gdi_surface::{self, GdiDcPair};
use super::png_codec::encode_bgra_to_png;
use crate::system::runtime::hresult::win32_last_error;
use crate::system::window::window_enum::{WindowHandle, window_is_responsive};

/// Undocumented `PrintWindow` flag (Windows 8.1+) that asks the target for a
/// full composited frame rather than a client-only `WM_PRINT` pass. Not in
/// the official parameter table — only `PW_CLIENTONLY` is documented there.
/// A22-2 measured non-black frames with this flag on this project's GDI
/// fixture stacks.
const PW_RENDERFULLCONTENT: u32 = 0x0000_0002;

const RESTORE_SETTLE: std::time::Duration = std::time::Duration::from_millis(500);
const PAINT_SETTLE: std::time::Duration = std::time::Duration::from_millis(200);

#[link(name = "user32")]
unsafe extern "system" {
    fn PrintWindow(
        hwnd: WindowHandle,
        hdcblt: windows_sys::Win32::Graphics::Gdi::HDC,
        nflags: u32,
    ) -> i32;
}

/// Captures `handle` into a PNG [`ImageBuffer`] using GDI `PrintWindow`.
///
/// Requires the caller to have already verified window identity. Performs the
/// pump-liveness pre-probe immediately before the native capture call.
///
/// A headless MCP capture leaves minimized windows in place. The standalone
/// CLI can temporarily restore a window to request a painted frame.
pub(crate) fn capture_window(
    handle: WindowHandle,
    scale_factor: f64,
    deadline: Deadline,
    allow_restore: bool,
) -> Result<agent_desktop_core::ScreenshotCapture, AdapterError> {
    deadline.ensure_remaining()?;
    ensure_handle_alive(handle)?;
    ensure_window_is_pumping(handle)?;
    deadline.ensure_remaining()?;
    let iconic = unsafe { windows_sys::Win32::UI::WindowsAndMessaging::IsIconic(handle) } != 0;
    let (mut width, mut height) = window_capture_size(handle)?;
    let pixels =
        if iconic {
            if !allow_restore
                || crate::system::background::background_only()?
                || std::env::var_os("AGENT_DESKTOP_NO_CAPTURE_RESTORE").as_deref()
                    == Some(std::ffi::OsStr::new("1"))
            {
                return Err(AdapterError::new(ErrorCode::ActionNotSupported,
                "A background capture cannot obtain a fresh frame while the window is minimized")
                .with_suggestion("Capture the window when it is restored. It may remain covered."));
            }
            let restored = capture_after_temporary_restore(handle, deadline)?;
            width = restored.1;
            height = restored.2;
            restored.0
        } else {
            print_window_bgra(handle, width, height)?
        };
    let stride = width
        .checked_mul(4)
        .ok_or_else(|| AdapterError::internal("window capture stride overflowed"))?;
    let blank_suspected = super::frame_quality::frame_appears_blank(&pixels, width, height);
    let png = encode_bgra_to_png(&pixels, width, height, stride, deadline)?;
    Ok(agent_desktop_core::ScreenshotCapture {
        image: ImageBuffer {
            data: png,
            format: ImageFormat::Png,
            width,
            height,
            scale_factor,
        },
        backend: Some("print_window"),
        blank_suspected: Some(blank_suspected),
    })
}

pub(crate) struct WindowFrame {
    pub(crate) pixels: Vec<u8>,
    pub(crate) width: u32,
    pub(crate) height: u32,
    pub(crate) window: windows_sys::Win32::Foundation::RECT,
    pub(crate) origin: windows_sys::Win32::Foundation::POINT,
}

pub(crate) fn capture_window_frame(
    handle: WindowHandle,
    deadline: Deadline,
) -> Result<WindowFrame, AdapterError> {
    let handle = handle as usize;
    super::native_call::capture(deadline, "menu-patch", move || {
        capture_window_frame_inner(handle as WindowHandle, deadline)
    })
}

fn capture_window_frame_inner(
    handle: WindowHandle,
    deadline: Deadline,
) -> Result<WindowFrame, AdapterError> {
    use windows_sys::Win32::Foundation::{POINT, RECT};
    use windows_sys::Win32::Graphics::Gdi::ClientToScreen;
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetWindowRect, IsIconic};

    deadline.ensure_remaining()?;
    ensure_handle_alive(handle)?;
    if unsafe { IsIconic(handle) } != 0 {
        return Err(AdapterError::new(
            ErrorCode::ActionNotSupported,
            "A minimized window cannot supply a fresh background menu frame",
        ));
    }
    ensure_window_is_pumping(handle)?;
    let mut window = RECT::default();
    let mut origin = POINT { x: 0, y: 0 };
    if unsafe { GetWindowRect(handle, &mut window) } == 0
        || unsafe { ClientToScreen(handle, &mut origin) } == 0
    {
        return Err(win32_last_error("Could not locate the menu client area"));
    }
    let (width, height) = window_capture_size(handle)?;
    if window.right.saturating_sub(window.left) != width as i32
        || window.bottom.saturating_sub(window.top) != height as i32
    {
        return Err(AdapterError::new(
            ErrorCode::StaleRef,
            "The menu window resized during frame setup",
        ));
    }
    let pixels = print_window_bgra(handle, width, height)?;
    deadline.ensure_remaining()?;
    Ok(WindowFrame {
        pixels,
        width,
        height,
        window,
        origin,
    })
}

fn capture_after_temporary_restore(
    handle: WindowHandle,
    deadline: Deadline,
) -> Result<(Vec<u8>, u32, u32), AdapterError> {
    use windows_sys::Win32::Graphics::Gdi::{
        RDW_ALLCHILDREN, RDW_INVALIDATE, RDW_UPDATENOW, RedrawWindow,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{SW_RESTORE, ShowWindow};

    unsafe { ShowWindow(handle, SW_RESTORE) };
    let guard = MinimizeGuard { handle };
    std::thread::sleep(RESTORE_SETTLE);
    unsafe {
        RedrawWindow(
            handle,
            std::ptr::null(),
            std::ptr::null_mut(),
            RDW_INVALIDATE | RDW_UPDATENOW | RDW_ALLCHILDREN,
        );
    }
    std::thread::sleep(PAINT_SETTLE);
    deadline.ensure_remaining()?;
    let (width, height) = window_capture_size(handle)?;
    let pixels = print_window_bgra(handle, width, height)?;
    drop(guard);
    Ok((pixels, width, height))
}

struct MinimizeGuard {
    handle: WindowHandle,
}

impl Drop for MinimizeGuard {
    fn drop(&mut self) {
        unsafe {
            windows_sys::Win32::UI::WindowsAndMessaging::ShowWindow(
                self.handle,
                windows_sys::Win32::UI::WindowsAndMessaging::SW_MINIMIZE,
            );
        }
    }
}

fn ensure_handle_alive(handle: WindowHandle) -> Result<(), AdapterError> {
    if crate::tree::automation::window_exists(handle as isize) {
        return Ok(());
    }
    Err(AdapterError::new(
        ErrorCode::StaleRef,
        "The window handle no longer addresses a live window",
    )
    .with_suggestion("Run 'list-windows' and 'screenshot' to refresh identifiers, then retry.")
    .with_platform_detail(format!(
        "HWND 0x{:X} failed the pre-capture existence check",
        handle as usize
    )))
}

fn ensure_window_is_pumping(handle: WindowHandle) -> Result<(), AdapterError> {
    if window_is_responsive(handle) {
        return Ok(());
    }
    Err(AdapterError::new(
        ErrorCode::AppUnresponsive,
        "Target window is not processing messages, so PrintWindow would block",
    )
    .with_suggestion("Wait for the application to recover, then retry the screenshot"))
}

fn window_capture_size(handle: WindowHandle) -> Result<(u32, u32), AdapterError> {
    use windows_sys::Win32::Foundation::RECT;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GetWindowPlacement, GetWindowRect, IsIconic, WINDOWPLACEMENT,
    };

    let iconic = unsafe { IsIconic(handle) } != 0;
    let rect = if iconic {
        let mut placement = WINDOWPLACEMENT {
            length: std::mem::size_of::<WINDOWPLACEMENT>() as u32,
            flags: 0,
            showCmd: 0,
            ptMinPosition: windows_sys::Win32::Foundation::POINT { x: 0, y: 0 },
            ptMaxPosition: windows_sys::Win32::Foundation::POINT { x: 0, y: 0 },
            rcNormalPosition: RECT {
                left: 0,
                top: 0,
                right: 0,
                bottom: 0,
            },
        };
        if unsafe { GetWindowPlacement(handle, &mut placement) } == 0 {
            return Err(win32_last_error(
                "GetWindowPlacement failed before minimized-window capture",
            ));
        }
        placement.rcNormalPosition
    } else {
        let mut rect = RECT::default();
        if unsafe { GetWindowRect(handle, &mut rect) } == 0 {
            return Err(win32_last_error(
                "GetWindowRect failed before window capture",
            ));
        }
        rect
    };
    let width = rect.right.saturating_sub(rect.left);
    let height = rect.bottom.saturating_sub(rect.top);
    if width <= 0 || height <= 0 {
        return Err(
            AdapterError::new(ErrorCode::InvalidArgs, "Cannot capture a zero-area window")
                .with_suggestion("Restore or resize the window, then retry the screenshot"),
        );
    }
    let (width, height) = (width as u32, height as u32);
    gdi_surface::reject_oversized_capture(width, height)?;
    Ok((width, height))
}

/// Prefer [`PW_RENDERFULLCONTENT`] for a composited frame; when that yields an
/// empty buffer (common for WS_POPUP windows outside DWM redirection), retry
/// with bare flags so WM_PRINTCLIENT can paint the DC.
fn print_window_bgra(
    handle: WindowHandle,
    width: u32,
    height: u32,
) -> Result<Vec<u8>, AdapterError> {
    let full = capture_with_flags(handle, width, height, PW_RENDERFULLCONTENT)?;
    if !frame_appears_empty(&full) {
        return Ok(full);
    }
    Ok(capture_with_flags(handle, width, height, 0).unwrap_or(full))
}

fn capture_with_flags(
    handle: WindowHandle,
    width: u32,
    height: u32,
    flags: u32,
) -> Result<Vec<u8>, AdapterError> {
    let surface = CaptureSurface::create(width as i32, height as i32)?;
    if unsafe { PrintWindow(handle, surface.dc_pair.memory_dc, flags) } == 0 {
        return Err(win32_last_error("PrintWindow failed"));
    }
    surface.read_bgra()
}

fn frame_appears_empty(pixels: &[u8]) -> bool {
    !pixels
        .chunks_exact(4)
        .any(|px| px[0] != 0 || px[1] != 0 || px[2] != 0)
}

/// Device-compatible bitmap surface matching the A22-2 probe path:
/// `CreateCompatibleBitmap` + `PrintWindow` + `GetDIBits`. A DIB-section
/// target can stay black under `PW_RENDERFULLCONTENT` even when the same
/// call into a compatible bitmap yields the painted frame.
struct CaptureSurface {
    dc_pair: GdiDcPair,
    bitmap: *mut core::ffi::c_void,
    previous: *mut core::ffi::c_void,
    width: i32,
    height: i32,
}

impl CaptureSurface {
    fn create(width: i32, height: i32) -> Result<Self, AdapterError> {
        use windows_sys::Win32::Graphics::Gdi::{
            CreateCompatibleBitmap, DeleteObject, SelectObject,
        };

        let dc_pair = GdiDcPair::create("window capture")?;
        let bitmap = unsafe { CreateCompatibleBitmap(dc_pair.screen_dc, width, height) };
        if bitmap.is_null() {
            return Err(win32_last_error(
                "CreateCompatibleBitmap failed for window capture",
            ));
        }
        gdi_balance::acquire();
        let previous = unsafe { SelectObject(dc_pair.memory_dc, bitmap) };
        if previous.is_null() {
            let error = win32_last_error("SelectObject failed for window capture");
            if unsafe { DeleteObject(bitmap) } != 0 {
                gdi_balance::release();
            }
            return Err(error);
        }
        Ok(Self {
            dc_pair,
            bitmap,
            previous,
            width,
            height,
        })
    }

    fn read_bgra(self) -> Result<Vec<u8>, AdapterError> {
        use windows_sys::Win32::Graphics::Gdi::{DIB_RGB_COLORS, GetDIBits};

        let mut info = gdi_surface::top_down_bgra_bitmap_info(self.width, self.height);
        let byte_len = gdi_surface::checked_bgra_byte_len(self.width, self.height)?;
        let mut pixels = vec![0u8; byte_len];
        let copied = unsafe {
            GetDIBits(
                self.dc_pair.memory_dc,
                self.bitmap,
                0,
                self.height as u32,
                pixels.as_mut_ptr().cast(),
                &mut info,
                DIB_RGB_COLORS,
            )
        };
        if copied == 0 {
            return Err(win32_last_error("GetDIBits failed after PrintWindow"));
        }
        Ok(pixels)
    }
}

impl Drop for CaptureSurface {
    fn drop(&mut self) {
        gdi_surface::restore_selected_bitmap(self.dc_pair.memory_dc, self.previous, self.bitmap);
    }
}

#[cfg(test)]
#[path = "capture_window_tests.rs"]
mod tests;
