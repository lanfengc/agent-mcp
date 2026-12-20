use super::*;
use crate::{
    AdapterError, ImageBuffer, ImageFormat, OcrResult, ScreenshotCapture,
    adapter::{ActionOps, InputOps, ObservationOps, SystemOps, WindowFilter},
    locator::live_locator::{ObservationRequest, ObservationRoot, ObservedTree},
};
use std::sync::atomic::{AtomicUsize, Ordering};

#[derive(Default)]
struct Fixture {
    rich: bool,
    text: Option<&'static str>,
    blank: bool,
    captures: AtomicUsize,
    reads: AtomicUsize,
    ocr: AtomicUsize,
}

fn node(role: &str, name: &str) -> AccessibilityNode {
    AccessibilityNode {
        ref_id: None,
        role: role.into(),
        identity: crate::NodeIdentity {
            name: Some(name.into()),
            ..Default::default()
        },
        presentation: Default::default(),
        children: vec![],
        children_count: None,
        subtree_truncated: false,
    }
}

impl ObservationOps for Fixture {
    fn observe_tree(
        &self,
        root: ObservationRoot<'_>,
        _: &ObservationRequest,
    ) -> Result<ObservedTree, AdapterError> {
        self.reads.fetch_add(1, Ordering::SeqCst);
        let mut tree = node("window", "Fixture");
        if self.rich {
            tree.children.push(node("button", "Save"));
        }
        crate::adapter::observed_tree(&root, tree)
    }

    fn list_windows(&self, _: &WindowFilter, _: Deadline) -> Result<Vec<WindowInfo>, AdapterError> {
        Ok(vec![WindowInfo {
            id: "w-1".into(),
            title: "Fixture".into(),
            app: "Fixture".into(),
            pid: crate::ProcessId::new(1),
            process_instance: Some("instance-1".into()),
            bounds: Some(crate::Rect {
                x: 0.0,
                y: 0.0,
                width: 100.0,
                height: 100.0,
            }),
            state: Default::default(),
        }])
    }
}
impl ActionOps for Fixture {}
impl InputOps for Fixture {}
impl SystemOps for Fixture {
    fn supported_surfaces(&self) -> Vec<SnapshotSurface> {
        vec![SnapshotSurface::Window]
    }

    fn capture_screenshot(
        &self,
        target: ScreenshotTarget,
        _: Deadline,
        allow_restore: bool,
    ) -> Result<ScreenshotCapture, AdapterError> {
        assert!(!allow_restore);
        let ScreenshotTarget::ExactWindow(window) = target else {
            panic!("window only")
        };
        assert_eq!(window.id, "w-1");
        assert_eq!(window.process_instance.as_deref(), Some("instance-1"));
        self.captures.fetch_add(1, Ordering::SeqCst);
        Ok(ScreenshotCapture {
            image: ImageBuffer {
                data: vec![1, 2, 3],
                format: ImageFormat::Png,
                width: 100,
                height: 100,
                scale_factor: 1.0,
            },
            backend: Some("fixture"),
            blank_suspected: Some(self.blank),
        })
    }

    fn ocr_image(
        &self,
        image: &ImageBuffer,
        _: Option<&str>,
        _: Deadline,
    ) -> Result<OcrResult, AdapterError> {
        self.ocr.fetch_add(1, Ordering::SeqCst);
        assert_eq!(image.data, vec![1, 2, 3]);
        Ok(OcrResult {
            text: self
                .text
                .ok_or_else(|| AdapterError::not_supported("ocr_image"))?
                .to_string(),
            lines: vec![],
        })
    }
}

fn args() -> snapshot::SnapshotArgs {
    snapshot::SnapshotArgs {
        app: None,
        window_id: Some("w-1".into()),
        max_depth: 8,
        include_bounds: false,
        interactive_only: false,
        compact: true,
        surface: SnapshotSurface::Window,
        skeleton: false,
        root_ref: None,
        timeout_ms: None,
        force_electron_a11y: false,
    }
}

#[test]
fn auto_returns_qualified_controls_without_capturing_pixels() {
    let adapter = Fixture {
        rich: true,
        ..Default::default()
    };
    let body = execute(args(), Mode::Auto, &adapter, &CommandContext::default()).unwrap();
    assert_eq!(body["source"], "tree");
    assert_eq!(body["window"]["id"], "w-1");
    assert!(
        body["tree"]["children"][0]["ref_id"]
            .as_str()
            .unwrap()
            .contains(":e")
    );
    assert_eq!(adapter.captures.load(Ordering::SeqCst), 0);
}

#[test]
fn sparse_tree_uses_one_capture_and_only_sends_an_image_when_needed() {
    for text in [Some("Save"), Some("  "), None] {
        let adapter = Fixture {
            text,
            ..Default::default()
        };
        let body = execute(args(), Mode::Auto, &adapter, &CommandContext::default()).unwrap();
        assert_eq!(body["tree_fallback"], "sparse_tree");
        assert!(body["capture_id"].is_string());
        assert_eq!(body["capture_backend"], "fixture");
        assert_eq!(adapter.captures.load(Ordering::SeqCst), 1);
        assert_eq!(adapter.ocr.load(Ordering::SeqCst), 1);
        if text == Some("Save") {
            assert_eq!(body["source"], "ocr");
            assert_eq!(body["ocr"]["text"], "Save");
            assert!(body.get("data").is_none());
        } else {
            assert_eq!(body["source"], "image");
            assert_eq!(body["data"], "AQID");
        }
    }
}

#[test]
fn blank_and_explicit_image_skip_ocr() {
    for mode in [Mode::Auto, Mode::Image] {
        let adapter = Fixture {
            blank: true,
            ..Default::default()
        };
        let body = execute(args(), mode, &adapter, &CommandContext::default()).unwrap();
        assert_eq!(body["source"], "image");
        assert_eq!(body["blank_suspected"], true);
        assert_eq!(adapter.ocr.load(Ordering::SeqCst), 0);
        if mode == Mode::Image {
            assert_eq!(adapter.reads.load(Ordering::SeqCst), 0);
        }
    }
}

#[test]
fn rejects_broad_and_filtered_targets_before_capture() {
    let adapter = Fixture::default();
    for request in [
        snapshot::SnapshotArgs {
            window_id: None,
            ..args()
        },
        snapshot::SnapshotArgs {
            root_ref: Some("@e1".into()),
            ..args()
        },
        snapshot::SnapshotArgs {
            interactive_only: true,
            ..args()
        },
        snapshot::SnapshotArgs {
            surface: SnapshotSurface::Focused,
            ..args()
        },
    ] {
        let error = execute(request, Mode::Auto, &adapter, &CommandContext::default()).unwrap_err();
        assert_eq!(error.code(), "INVALID_ARGS");
    }
    assert_eq!(adapter.captures.load(Ordering::SeqCst), 0);
}
