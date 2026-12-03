use std::sync::Mutex;

use super::*;
use crate::{
    AdapterError, InteractionLease, OperationReport, OperationTarget, ProcessId, WindowFilter,
    WindowInfo,
    adapter::{ActionOps, InputOps, ObservationOps, SystemOps},
};

const PNG: &str =
    "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mP8/x8AAwMCAO+/lS8AAAAASUVORK5CYII=";

struct MenuAdapter {
    windows: Vec<WindowInfo>,
    received: Mutex<Option<BackgroundMenuOptions>>,
}

impl ObservationOps for MenuAdapter {
    fn list_windows(
        &self,
        _filter: &WindowFilter,
        _deadline: Deadline,
    ) -> Result<Vec<WindowInfo>, AdapterError> {
        Ok(self.windows.clone())
    }
}

impl ActionOps for MenuAdapter {}

impl InputOps for MenuAdapter {
    fn hover_click_background(
        &self,
        window: &WindowInfo,
        options: &BackgroundMenuOptions,
        _deadline: Deadline,
        _lease: &InteractionLease,
    ) -> Result<OperationReport, AdapterError> {
        *self.received.lock().unwrap() = Some(options.clone());
        Ok(OperationReport::delivered_unverified(
            "hover-click",
            OperationTarget::for_window(window)?,
        ))
    }
}

impl SystemOps for MenuAdapter {
    crate::adapter::guarded_interaction_lease!();
}

fn adapter() -> MenuAdapter {
    MenuAdapter {
        windows: vec![WindowInfo {
            id: "w-42".into(),
            title: "Fixture".into(),
            app: "fixture".into(),
            pid: ProcessId::new(42),
            process_instance: Some("instance-42".into()),
            bounds: Some(Rect {
                x: 100.0,
                y: 200.0,
                width: 300.0,
                height: 200.0,
            }),
            state: Default::default(),
        }],
        received: Mutex::new(None),
    }
}

fn args() -> HoverClickArgs {
    HoverClickArgs {
        window_id: "w-42".into(),
        anchor: Point { x: 50.0, y: 30.0 },
        item: Point { x: 80.0, y: 70.0 },
        away: Point { x: 20.0, y: 20.0 },
        template_png: PNG.into(),
        timeout_ms: 5000,
    }
}

#[test]
fn routes_observed_window_and_decoded_image_to_adapter() {
    let adapter = adapter();
    let result = execute(args(), &adapter).unwrap();
    let received = adapter.received.lock().unwrap();
    let options = received.as_ref().unwrap();
    assert_eq!(options.anchor, Point { x: 50.0, y: 30.0 });
    assert_eq!(options.item, Point { x: 80.0, y: 70.0 });
    assert!(options.template_png.starts_with(PNG_SIGNATURE));
    assert_eq!(result["window_id"], "w-42");
    assert_eq!(result["space"], "client");
    assert_eq!(result["disposition"]["delivery"], "delivered_unverified");
    assert!(result.get("template_png").is_none());
}

#[test]
fn rejects_points_outside_observed_window_before_delivery() {
    let adapter = adapter();
    let mut request = args();
    request.item.x = 300.0;
    assert!(execute(request, &adapter).is_err());
    assert!(adapter.received.lock().unwrap().is_none());
}

#[test]
fn rejects_reusing_anchor_as_away_before_delivery() {
    let adapter = adapter();
    let mut request = args();
    request.away = request.anchor.clone();
    assert!(execute(request, &adapter).is_err());
    assert!(adapter.received.lock().unwrap().is_none());
}

#[test]
fn rejects_unowned_window_before_delivery() {
    let mut adapter = adapter();
    adapter.windows[0].process_instance = None;
    assert!(execute(args(), &adapter).is_err());
    assert!(adapter.received.lock().unwrap().is_none());
}

#[test]
fn rejects_invalid_image_and_timeout_before_delivery() {
    let adapter = adapter();
    let mut request = args();
    request.template_png = "AAAA".into();
    assert!(execute(request, &adapter).is_err());
    let mut request = args();
    request.timeout_ms = 30_001;
    assert!(execute(request, &adapter).is_err());
    assert!(adapter.received.lock().unwrap().is_none());
}
