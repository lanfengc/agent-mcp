use std::sync::Mutex;

use crate::adapter::{ActionOps, InputOps, ObservationOps, SystemOps};
use crate::context::CommandContext;
use crate::{
    ActionResult, AdapterError, AppInfo, AppInventory, AppInventoryQuery, Deadline,
    InteractionLease, KeyCombo, ProcessId, WindowFilter, WindowInfo, WindowState,
};

use super::{PressArgs, execute};

#[derive(Default)]
struct BackgroundAdapter {
    key: Mutex<Option<String>>,
    text: Mutex<Option<String>>,
    receiver: Mutex<Option<String>>,
}

impl ObservationOps for BackgroundAdapter {
    fn query_app_inventory(
        &self,
        query: AppInventoryQuery<'_>,
        _deadline: Deadline,
    ) -> Result<AppInventory, AdapterError> {
        Ok(query.answer(vec![AppInfo {
            aliases: Vec::new(),
            name: "Fixture".into(),
            pid: ProcessId::new(42),
            bundle_id: None,
            process_instance: Some("generation-42".into()),
            presentation: None,
        }]))
    }

    fn list_windows(
        &self,
        _filter: &WindowFilter,
        _deadline: Deadline,
    ) -> Result<Vec<WindowInfo>, AdapterError> {
        Ok(vec![WindowInfo {
            id: "w-42".into(),
            title: "Fixture".into(),
            app: "Fixture".into(),
            pid: ProcessId::new(42),
            process_instance: Some("generation-42".into()),
            bounds: None,
            state: WindowState {
                visible: Some(true),
                ..Default::default()
            },
        }])
    }
}

impl ActionOps for BackgroundAdapter {}
impl InputOps for BackgroundAdapter {}

impl SystemOps for BackgroundAdapter {
    crate::adapter::guarded_interaction_lease!();

    fn press_key_background(
        &self,
        window: &WindowInfo,
        combo: &KeyCombo,
        receiver_id: Option<&str>,
        _lease: &InteractionLease,
    ) -> Result<ActionResult, AdapterError> {
        *self.key.lock().unwrap() = Some(format!("{}:{}", window.id, combo.key));
        *self.receiver.lock().unwrap() = receiver_id.map(str::to_owned);
        Ok(ActionResult::delivered_unverified("press_key"))
    }

    fn type_text_background(
        &self,
        window: &WindowInfo,
        text: &str,
        receiver_id: Option<&str>,
        _lease: &InteractionLease,
    ) -> Result<ActionResult, AdapterError> {
        *self.text.lock().unwrap() = Some(format!("{}:{text}", window.id));
        *self.receiver.lock().unwrap() = receiver_id.map(str::to_owned);
        Ok(ActionResult::delivered_unverified("type_text"))
    }
}

fn args() -> PressArgs {
    PressArgs {
        combo: Some("return".into()),
        text: None,
        app: None,
        window_id: Some("w-42".into()),
        receiver_hwnd: None,
        background: false,
        force: false,
    }
}

#[test]
fn named_key_uses_the_window_without_focus() {
    let adapter = BackgroundAdapter::default();
    let result = execute(args(), &adapter, &CommandContext::default()).unwrap();
    assert_eq!(result["action"], "press_key");
    assert_eq!(adapter.key.lock().unwrap().as_deref(), Some("w-42:return"));
}

#[test]
fn unicode_text_uses_the_selected_receiver() {
    let adapter = BackgroundAdapter::default();
    let mut input = args();
    input.combo = None;
    input.text = Some("A中😀".into());
    input.receiver_hwnd = Some("w-77".into());
    let result = execute(input, &adapter, &CommandContext::default()).unwrap();
    assert_eq!(result["action"], "type_text");
    assert_eq!(adapter.text.lock().unwrap().as_deref(), Some("w-42:A中😀"));
    assert_eq!(adapter.receiver.lock().unwrap().as_deref(), Some("w-77"));
}

#[test]
fn explicit_background_rejects_modifier_chords_before_delivery() {
    let adapter = BackgroundAdapter::default();
    let mut input = args();
    input.combo = Some("ctrl+a".into());
    input.background = true;
    let error = execute(input, &adapter, &CommandContext::default()).unwrap_err();
    assert_eq!(error.code(), "INVALID_ARGS");
    assert!(adapter.key.lock().unwrap().is_none());
}

#[test]
fn text_without_window_and_headed_text_are_refused() {
    let adapter = BackgroundAdapter::default();
    let mut input = args();
    input.combo = None;
    input.text = Some("hello".into());
    input.window_id = None;
    assert_eq!(
        execute(input, &adapter, &CommandContext::default())
            .unwrap_err()
            .code(),
        "INVALID_ARGS"
    );
    let mut headed = args();
    headed.combo = None;
    headed.text = Some("hello".into());
    assert_eq!(
        execute(
            headed,
            &adapter,
            &CommandContext::default().with_headed(true)
        )
        .unwrap_err()
        .code(),
        "INVALID_ARGS"
    );
    assert!(adapter.text.lock().unwrap().is_none());
}
