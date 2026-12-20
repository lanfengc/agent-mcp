use crate::{
    AdapterError, AppError, Deadline, ErrorCode, ScreenshotCapture, WindowInfo,
    adapter::{PlatformAdapter, ScreenshotTarget},
    system::capture_token::CaptureToken,
};
use base64::Engine;
use serde_json::{Value, json};
use std::path::PathBuf;

pub struct ScreenshotArgs {
    pub app: Option<String>,
    pub window_id: Option<String>,
    pub screen: Option<usize>,
    pub output_path: Option<PathBuf>,
    pub ocr: bool,
    pub ocr_language: Option<String>,
    pub ocr_query: Option<String>,
}

pub fn execute(args: ScreenshotArgs, adapter: &dyn PlatformAdapter) -> Result<Value, AppError> {
    execute_with_deadline(args, adapter, Deadline::standard()?)
}

pub fn execute_with_deadline(
    args: ScreenshotArgs,
    adapter: &dyn PlatformAdapter,
    deadline: Deadline,
) -> Result<Value, AppError> {
    if !args.ocr && (args.ocr_query.is_some() || args.ocr_language.is_some()) {
        return Err(AppError::invalid_input_with_suggestion(
            "--ocr-query and --ocr-language require --ocr",
            "Add --ocr to recognize text in the capture.",
        ));
    }
    let target = resolve_target(&args, adapter, deadline)?;
    let window = match &target {
        ScreenshotTarget::ExactWindow(window) => Some(window.clone()),
        _ => None,
    };
    let capture = adapter.capture_screenshot(target, deadline, true)?;
    let buf = &capture.image;
    let mut fields = capture_fields(window.as_ref(), &capture, adapter)?;

    if args.ocr {
        let result = adapter.ocr_image(buf, args.ocr_language.as_deref(), deadline)?;
        if let Some(found) = args
            .ocr_query
            .as_deref()
            .and_then(|query| find_match(&result, query))
        {
            fields["ocr_match"] = found;
        }
        fields["ocr"] = serde_json::to_value(&result)
            .map_err(|error| AppError::Adapter(AdapterError::internal(error.to_string())))?;
    }

    if let Some(path) = args.output_path {
        crate::refs::write_user_file(&path, &buf.data)
            .map_err(|error| crate::refs::unwritable_output("the screenshot", &path, error))?;
        fields["path"] = json!(path.to_string_lossy());
    } else {
        let encoded = base64::engine::general_purpose::STANDARD.encode(&buf.data);
        fields["data"] = json!(encoded);
    }
    Ok(fields)
}

/// Finds where `query` sits in the recognized text. A word that is the query
/// wins over a word that merely contains it, and a phrase is reported as the
/// rectangle of the words it covers, so the center is always on the text the
/// caller asked for rather than on the middle of its line.
pub(crate) fn find_match(result: &crate::OcrResult, query: &str) -> Option<Value> {
    let query = query.trim();
    let needle = query.to_lowercase();
    if needle.is_empty() {
        return None;
    }
    find_word_match(result, &needle)
        .or_else(|| find_phrase_match(result, query, &needle))
        .or_else(|| find_line_match(result, &needle))
}

fn find_word_match(result: &crate::OcrResult, needle: &str) -> Option<Value> {
    let mut best: Option<(bool, f64, &crate::OcrWord, &crate::OcrLine)> = None;
    for line in &result.lines {
        for word in &line.words {
            let text = word.text.to_lowercase();
            if !text.contains(needle) {
                continue;
            }
            let rank = (text == needle, word.rect.width * word.rect.height);
            if best.is_none_or(|(exact, area, ..)| rank > (exact, area)) {
                best = Some((rank.0, rank.1, word, line));
            }
        }
    }
    let (.., word, line) = best?;
    Some(match_json(&word.text, &line.text, &word.rect))
}

fn find_line_match(result: &crate::OcrResult, needle: &str) -> Option<Value> {
    result
        .lines
        .iter()
        .find(|line| line.text.to_lowercase().contains(needle))
        .map(|line| match_json(&line.text, &line.text, &line.rect))
}

fn find_phrase_match(result: &crate::OcrResult, query: &str, needle: &str) -> Option<Value> {
    let compact = needle
        .chars()
        .filter(|character| !character.is_whitespace())
        .collect::<String>();
    if compact.is_empty() {
        return None;
    }
    for line in &result.lines {
        let mut joined = String::new();
        let mut ranges = Vec::with_capacity(line.words.len());
        for word in &line.words {
            let start = joined.len();
            joined.push_str(&word.text.to_lowercase());
            ranges.push((start, joined.len()));
        }
        let Some(position) = joined.find(&compact) else {
            continue;
        };
        let end = position + compact.len();
        let covered = line
            .words
            .iter()
            .zip(ranges)
            .filter(|(_, (start, stop))| *stop > position && *start < end)
            .map(|(word, _)| word);
        let Some(rect) = union_rects(covered) else {
            continue;
        };
        return Some(match_json(query, &line.text, &rect));
    }
    None
}

fn union_rects<'a>(words: impl Iterator<Item = &'a crate::OcrWord>) -> Option<crate::Rect> {
    let mut bounds: Option<crate::Rect> = None;
    for word in words {
        bounds = Some(match bounds {
            None => word.rect,
            Some(current) => {
                let left = current.x.min(word.rect.x);
                let top = current.y.min(word.rect.y);
                let right = (current.x + current.width).max(word.rect.x + word.rect.width);
                let bottom = (current.y + current.height).max(word.rect.y + word.rect.height);
                crate::Rect {
                    x: left,
                    y: top,
                    width: right - left,
                    height: bottom - top,
                }
            }
        });
    }
    bounds
}

fn match_json(text: &str, line: &str, rect: &crate::Rect) -> Value {
    json!({
        "text": text,
        "line": line,
        "x": rect.x,
        "y": rect.y,
        "width": rect.width,
        "height": rect.height,
        "center_x": rect.x + rect.width / 2.0,
        "center_y": rect.y + rect.height / 2.0
    })
}

pub(super) fn capture_fields(
    window: Option<&WindowInfo>,
    capture: &ScreenshotCapture,
    adapter: &dyn PlatformAdapter,
) -> Result<Value, AppError> {
    let buf = &capture.image;
    let mut fields = json!({
        "format": buf.format.as_str(),
        "width": buf.width,
        "height": buf.height,
        "scale_factor": buf.scale_factor
    });
    if let Some(backend) = capture.backend {
        fields["capture_backend"] = json!(backend);
    }
    if let Some(blank) = capture.blank_suspected {
        fields["blank_suspected"] = json!(blank);
    }
    if let Some(window) = window
        && let Some(window_bounds) = window.bounds
    {
        let capture_bounds = adapter
            .capture_bounds(window, buf.width, buf.height)?
            .unwrap_or(window_bounds);
        let mut token = CaptureToken::new(window, capture_bounds, buf.width, buf.height)?;
        token.frame.window_dpi = adapter.window_dpi(window);
        fields["capture_id"] = json!(token.encode()?);
        fields["window_id"] = json!(window.id);
        fields["window_bounds"] = json!(window_bounds);
        fields["capture_bounds"] = json!(capture_bounds);
        fields["capture_time_ms"] = json!(token.captured_at_ms);
    }
    Ok(fields)
}

pub(super) fn resolve_target(
    args: &ScreenshotArgs,
    adapter: &dyn PlatformAdapter,
    deadline: crate::Deadline,
) -> Result<ScreenshotTarget, AppError> {
    if args.screen.is_some() && (args.app.is_some() || args.window_id.is_some()) {
        return Err(AppError::invalid_input_with_suggestion(
            "--screen cannot be combined with --app or --window-id",
            "Choose exactly one display target or one app/window target.",
        ));
    }
    if let Some(screen) = args.screen {
        let displays = adapter.list_displays(deadline).map_err(AppError::from)?;
        if screen >= displays.len() {
            return Err(AppError::Adapter(
                AdapterError::new(
                    ErrorCode::InvalidArgs,
                    format!(
                        "Display index {screen} out of range; {} display(s) available",
                        displays.len()
                    ),
                )
                .with_suggestion(
                    "Run 'list-displays' to see the display indexes this session has, then use one of them",
                )
                .with_details(json!({
                    "display_count": displays.len(),
                    "display_ids": displays.iter().map(|display| display.id.clone()).collect::<Vec<_>>()
                }))
                .with_disposition(crate::DeliverySemantics::not_delivered()),
            ));
        }
        return Ok(ScreenshotTarget::Display {
            index: screen,
            expected: displays[screen].clone(),
        });
    }

    if args.window_id.is_some() || args.app.is_some() {
        let window = crate::system::scoped_window::resolve_scoped_window(
            args.window_id.as_deref(),
            args.app.as_deref(),
            adapter,
            deadline,
        )?;
        require_process_identity(&window)?;
        return Ok(ScreenshotTarget::ExactWindow(window));
    }

    Ok(ScreenshotTarget::FullScreen)
}

pub(super) fn require_process_identity(window: &crate::WindowInfo) -> Result<(), AppError> {
    if window
        .process_instance
        .as_deref()
        .is_some_and(|instance| !instance.is_empty())
    {
        return Ok(());
    }
    Err(AppError::Adapter(
        AdapterError::new(
            ErrorCode::ActionNotSupported,
            "Matching window has incomplete process identity",
        )
        .with_suggestion("Refresh the target with 'list-windows', then retry")
        .with_disposition(crate::DeliverySemantics::not_delivered()),
    ))
}
#[cfg(test)]
#[path = "screenshot_ocr_tests.rs"]
mod ocr_tests;
