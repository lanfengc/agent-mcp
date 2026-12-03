use std::sync::Mutex;

use super::*;
use crate::{
    AdapterError, InteractionLease, OperationReport, OperationTarget, ProcessId, Rect,
    WindowFilter, WindowInfo,
    adapter::{ActionOps, InputOps, ObservationOps, SystemOps},
};

struct MenuAdapter {
    windows: Vec<WindowInfo>,
    received: Mutex<Option<BackgroundMenuLinkOptions>>,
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
    fn select_menu_link_background(
        &self,
        window: &WindowInfo,
        options: &BackgroundMenuLinkOptions,
        _deadline: Deadline,
        _lease: &InteractionLease,
    ) -> Result<OperationReport, AdapterError> {
        *self.received.lock().unwrap() = Some(options.clone());
        Ok(OperationReport::delivered_unverified(
            "menu-select",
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

fn args() -> MenuSelectArgs {
    MenuSelectArgs {
        window_id: "w-42".into(),
        anchor: Point { x: 50.0, y: 30.0 },
        item: Point { x: 80.0, y: 70.0 },
        away: Point { x: 20.0, y: 20.0 },
        link_name: "商品列表".into(),
        timeout_ms: 15_000,
    }
}

#[test]
fn routes_window_points_and_exact_link_name_to_adapter() {
    let adapter = adapter();
    let result = execute(args(), &adapter).unwrap();
    let received = adapter.received.lock().unwrap();
    let options = received.as_ref().unwrap();
    assert_eq!(options.item, Point { x: 80.0, y: 70.0 });
    assert_eq!(options.link_name, "商品列表");
    assert_eq!(result["window_id"], "w-42");
    assert_eq!(result["space"], "client");
    assert_eq!(result["disposition"]["delivery"], "delivered_unverified");
}

#[test]
fn rejects_unowned_window_and_invalid_points_before_delivery() {
    let mut unowned = adapter();
    unowned.windows[0].process_instance = None;
    assert!(execute(args(), &unowned).is_err());
    let adapter = adapter();
    let mut request = args();
    request.item.x = 300.0;
    assert!(execute(request, &adapter).is_err());
    let mut request = args();
    request.away = request.anchor.clone();
    assert!(execute(request, &adapter).is_err());
    assert!(adapter.received.lock().unwrap().is_none());
}

#[test]
fn rejects_invalid_name_and_timeout_before_delivery() {
    let adapter = adapter();
    for name in ["", " 商品列表", "商品列表 ", "A\0B"] {
        let mut request = args();
        request.link_name = name.into();
        assert!(execute(request, &adapter).is_err(), "{name:?}");
    }
    let mut request = args();
    request.timeout_ms = 30_001;
    assert!(execute(request, &adapter).is_err());
    assert!(adapter.received.lock().unwrap().is_none());
}
