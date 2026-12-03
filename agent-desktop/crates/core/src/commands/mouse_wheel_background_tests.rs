use std::sync::Mutex;

use super::*;
use crate::{
    AdapterError, InteractionLease, MouseButton, OperationReport, OperationTarget, ProcessId, Rect,
    WindowFilter, WindowInfo,
    adapter::{ActionOps, InputOps, ObservationOps, SystemOps},
};

struct WheelAdapter {
    window: WindowInfo,
    received: Mutex<Option<(Point, bool)>>,
}

impl ObservationOps for WheelAdapter {
    fn list_windows(
        &self,
        _filter: &WindowFilter,
        _deadline: Deadline,
    ) -> Result<Vec<WindowInfo>, AdapterError> {
        Ok(vec![self.window.clone()])
    }
}

impl ActionOps for WheelAdapter {}

impl InputOps for WheelAdapter {
    fn background_wheel(
        &self,
        window: &WindowInfo,
        event: MouseEvent,
        client: bool,
        _lease: &InteractionLease,
    ) -> Result<OperationReport, AdapterError> {
        *self.received.lock().unwrap() = Some((event.point, client));
        Ok(OperationReport::delivered_unverified(
            "mouse-wheel",
            OperationTarget::for_window(window)?,
        ))
    }
}

impl SystemOps for WheelAdapter {
    crate::adapter::guarded_interaction_lease!();
}

fn adapter() -> WheelAdapter {
    WheelAdapter {
        window: WindowInfo {
            id: "w-42".into(),
            title: "Wheel fixture".into(),
            app: "fixture".into(),
            pid: ProcessId::new(42),
            process_instance: Some("instance-42".into()),
            bounds: Some(Rect {
                x: 100.0,
                y: 200.0,
                width: 400.0,
                height: 300.0,
            }),
            state: Default::default(),
        },
        received: Mutex::new(None),
    }
}

fn args() -> BackgroundWheelArgs {
    BackgroundWheelArgs {
        window_id: "w-42".into(),
        capture_id: None,
        event: MouseEvent {
            kind: MouseEventKind::Wheel {
                delta_x: 0.0,
                delta_y: -3.0,
            },
            point: Point { x: 15.0, y: 25.0 },
            button: MouseButton::Left,
            modifiers: Vec::new(),
        },
        client: true,
        max_capture_age_ms: 10_000,
    }
}

#[test]
fn client_wheel_reaches_window_without_headed_policy() {
    let adapter = adapter();
    let response = execute(args(), &adapter).unwrap();
    assert_eq!(response["space"], "client");
    assert_eq!(
        *adapter.received.lock().unwrap(),
        Some((Point { x: 15.0, y: 25.0 }, true))
    );
}

#[test]
fn capture_pixels_convert_to_screen_and_stale_capture_never_delivers() {
    let adapter = adapter();
    let bounds = adapter.window.bounds.unwrap();
    let capture =
        crate::system::capture_token::CaptureToken::new(&adapter.window, bounds, 400, 300)
            .unwrap()
            .encode()
            .unwrap();
    let mut request = args();
    request.client = false;
    request.capture_id = Some(capture.clone());
    execute(request, &adapter).unwrap();
    assert_eq!(
        *adapter.received.lock().unwrap(),
        Some((Point { x: 115.0, y: 225.0 }, false))
    );
    let mut other = adapter.window.clone();
    other.id = "w-99".into();
    let wrong_capture = crate::system::capture_token::CaptureToken::new(&other, bounds, 400, 300)
        .unwrap()
        .encode()
        .unwrap();
    let mut stale = args();
    stale.client = false;
    stale.capture_id = Some(wrong_capture);
    assert!(execute(stale, &adapter).is_err());
}
