use super::{screenshot, snapshot};
use crate::{
    AccessibilityNode, AppError, Deadline, SnapshotOwner, SnapshotSurface, WindowInfo,
    adapter::{PlatformAdapter, ScreenshotTarget},
    context::CommandContext,
    snapshot as tree,
    system::scoped_window::resolve_scoped_window,
};
use base64::Engine;
use serde::Deserialize;
use serde_json::{Value, json};

#[derive(Debug, Deserialize, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    Auto,
    Tree,
    Ocr,
    Image,
}

impl std::str::FromStr for Mode {
    type Err = &'static str;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value {
            "auto" => Ok(Self::Auto),
            "tree" => Ok(Self::Tree),
            "ocr" => Ok(Self::Ocr),
            "image" => Ok(Self::Image),
            _ => Err("expected auto, tree, ocr or image"),
        }
    }
}

/// Observes a single process instance and window. No fallback changes the target.
pub fn execute(
    args: snapshot::SnapshotArgs,
    mode: Mode,
    adapter: &dyn PlatformAdapter,
    context: &CommandContext,
) -> Result<Value, AppError> {
    if args
        .window_id
        .as_deref()
        .is_none_or(|id| id.trim().is_empty())
        || args.surface != SnapshotSurface::Window
        || args.root_ref.is_some()
        || args.skeleton
        || args.interactive_only
        || context.wait_selector().is_some()
    {
        return Err(AppError::invalid_input(
            "--observe needs --window-id and a full window without a root, tree filter or wait selector",
        ));
    }
    let deadline = Deadline::after(args.timeout_ms.unwrap_or(8_000))?;
    let window = resolve_scoped_window(
        args.window_id.as_deref(),
        args.app.as_deref(),
        adapter,
        deadline,
    )?;
    let reason = if matches!(mode, Mode::Auto | Mode::Tree) {
        let budget = if mode == Mode::Auto {
            deadline.reserving(deadline.remaining() / 2)
        } else {
            deadline
        };
        let capture = adapter
            .check_surface_support(SnapshotSurface::Window)
            .map_err(AppError::from)
            .and_then(|()| {
                tree::build_for_owners(
                    adapter,
                    &snapshot::tree_options(&args),
                    vec![SnapshotOwner::Window(window.clone())],
                    budget,
                    true,
                )
            });
        match capture {
            Ok(result) if mode == Mode::Tree || useful(&result.tree) => {
                let result = tree::persist(result, context)?;
                let mut body = snapshot::format_snapshot_fields(&result, None, None)?;
                body["source"] = json!("tree");
                return Ok(body);
            }
            Ok(_) => Some("sparse_tree".to_owned()),
            Err(error)
                if mode == Mode::Auto
                    && matches!(
                        error.code(),
                        "ACTION_NOT_SUPPORTED" | "TREE_TOO_LARGE" | "TIMEOUT" | "ACTION_FAILED"
                    ) =>
            {
                Some(error.code().to_owned())
            }
            Err(error) => return Err(error),
        }
    } else {
        None
    };
    let mut body = visual(&window, mode, adapter, deadline)?;
    if let Some(reason) = reason {
        body["tree_fallback"] = json!(reason);
    }
    Ok(body)
}

fn useful(node: &AccessibilityNode) -> bool {
    if node
        .identity
        .native_id
        .as_ref()
        .is_some_and(|id| id.value.eq_ignore_ascii_case("TitleBar"))
    {
        return false;
    }
    let labeled = [
        &node.identity.name,
        &node.identity.value,
        &node.identity.description,
    ]
    .into_iter()
    .any(|field| field.as_deref().is_some_and(|s| !s.trim().is_empty()));
    (node.ref_id.is_some() && (labeled || node.role == "textfield"))
        || (labeled
            && matches!(
                node.role.as_str(),
                "statictext" | "text" | "heading" | "paragraph"
            ))
        || node.children.iter().any(useful)
}

fn visual(
    window: &WindowInfo,
    mode: Mode,
    adapter: &dyn PlatformAdapter,
    deadline: Deadline,
) -> Result<Value, AppError> {
    deadline.ensure_remaining()?;
    screenshot::require_process_identity(window)?;
    let capture = adapter.capture_screenshot(
        ScreenshotTarget::ExactWindow(window.clone()),
        deadline,
        false,
    )?;
    let mut body = screenshot::capture_fields(Some(window), &capture, adapter)?;
    body["window"] = json!({"id": window.id, "title": window.title});
    body["app"] = json!(window.app);
    if mode != Mode::Image && (mode == Mode::Ocr || capture.blank_suspected != Some(true)) {
        match adapter.ocr_image(&capture.image, None, deadline) {
            Ok(result) if mode == Mode::Ocr || !result.text.trim().is_empty() => {
                body["source"] = json!("ocr");
                body["ocr"] = serde_json::to_value(result)?;
                return Ok(body);
            }
            Ok(_) => body["ocr_fallback"] = json!("no_text"),
            Err(error)
                if mode == Mode::Auto
                    && !deadline.is_expired()
                    && matches!(
                        error.code,
                        crate::ErrorCode::ActionNotSupported
                            | crate::ErrorCode::ActionFailed
                            | crate::ErrorCode::PlatformNotSupported
                    ) =>
            {
                body["ocr_fallback"] = json!(error.code)
            }
            Err(error) => return Err(error.into()),
        }
    }
    body["source"] = json!("image");
    body["data"] = json!(base64::engine::general_purpose::STANDARD.encode(&capture.image.data));
    Ok(body)
}

#[cfg(test)]
#[path = "observe_tests.rs"]
mod tests;
