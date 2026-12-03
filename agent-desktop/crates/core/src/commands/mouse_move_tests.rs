use std::sync::Mutex;

use crate::{
    AdapterError, Deadline, InteractionLease, OperationReport, OperationTarget, ProcessId, Rect,
    WindowFilter, WindowInfo,
    adapter::{ActionOps, InputOps, ObservationOps, SystemOps},
    context::CommandContext,
};

use super::*;

struct MoveAdapter {
    window: WindowInfo,
    moved: Mutex<Option<(Point, bool)>>,
    hovered: Mutex<Option<Option<u64>>>,
}

impl ObservationOps for MoveAdapter {
    fn list_windows(
        &self,
        _filter: &WindowFilter,
        _deadline: Deadline,
    ) -> Result<Vec<WindowInfo>, AdapterError> {
        Ok(vec![self.window.clone()])
    }
}

impl ActionOps for MoveAdapter {}

impl InputOps for MoveAdapter {
    fn background_hover(
        &self,
        window: &WindowInfo,
        point: Point,
        options: BackgroundHoverOptions,
        _lease: &InteractionLease,
    ) -> Result<OperationReport, AdapterError> {
        *self.moved.lock().unwrap() = Some((point, options.client));
        *self.hovered.lock().unwrap() = Some(options.duration_ms);
        Ok(OperationReport::delivered_unverified(
            "hover",
            OperationTarget::for_window(window)?,
        ))
    }

    fn background_move(
        &self,
        window: &WindowInfo,
        point: Point,
        client: bool,
        _lease: &InteractionLease,
    ) -> Result<OperationReport, AdapterError> {
        *self.moved.lock().unwrap() = Some((point, client));
        Ok(OperationReport::delivered_unverified(
            "mouse-move",
            OperationTarget::for_window(window)?,
        ))
    }
}

impl SystemOps for MoveAdapter {
    crate::adapter::guarded_interaction_lease!();
}

fn adapter() -> MoveAdapter {
    MoveAdapter {
        window: WindowInfo {
            id: "w-42".into(),
            title: "Move fixture".into(),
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
        moved: Mutex::new(None),
        hovered: Mutex::new(None),
    }
}

fn args() -> MouseMoveArgs {
    MouseMoveArgs {
        x: 13.0,
        y: 152.0,
        window_id: Some("w-42".into()),
        client: true,
        max_capture_age_ms: 10_000,
        ..Default::default()
    }
}

#[test]
fn window_move_uses_background_adapter_without_headed_policy() {
    let adapter = adapter();
    let response = execute(args(), &adapter, &CommandContext::default()).unwrap();
    assert_eq!(response["space"], "client");
    let moved = adapter.moved.lock().unwrap();
    let (point, client) = moved.as_ref().unwrap();
    assert_eq!((point.x, point.y, *client), (13.0, 152.0, true));
}

#[test]
fn image_move_checks_capture_and_maps_to_screen() {
    let adapter = adapter();
    let capture = crate::system::capture_token::CaptureToken::new(
        &adapter.window,
        adapter.window.bounds.unwrap(),
        800,
        600,
    )
    .unwrap()
    .encode()
    .unwrap();
    let mut input = args();
    input.client = false;
    input.capture_id = Some(capture);
    let response = execute(input, &adapter, &CommandContext::default()).unwrap();
    assert_eq!(response["space"], "image");
    let moved = adapter.moved.lock().unwrap();
    let (point, client) = moved.as_ref().unwrap();
    assert_eq!((point.x, point.y, *client), (106.5, 276.0, false));
}

#[test]
fn window_hover_accepts_a_bounded_dwell_without_headed_policy() {
    let adapter = adapter();
    let response = execute_window_hover(args(), Some(25), &adapter).unwrap();
    assert_eq!(response["space"], "client");
    assert_eq!(*adapter.hovered.lock().unwrap(), Some(Some(25)));
    assert!(execute_window_hover(args(), Some(5_001), &adapter).is_err());
}
