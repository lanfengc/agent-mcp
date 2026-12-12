use super::default_ref_timeout_ms;
use crate::cli_args::point::parse_xy;
use agent_desktop_core::AppError;
use clap::{Args, Parser};
use serde::Deserialize;

fn default_mouse_button() -> String {
    "left".to_string()
}

fn default_mouse_click_count() -> u32 {
    1
}

#[derive(Parser, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct HoverArgs {
    #[arg(
        value_name = "REF",
        help = "Element ref to hover over; requires --headed"
    )]
    pub ref_id: Option<String>,
    #[arg(
        long,
        help = "Screen coordinates as x,y, client pixels with --client, or image pixels with --capture-id. Use --window-id for background delivery or --headed for the system cursor. Write a negative value with = (--xy=-100,50)."
    )]
    pub xy: Option<String>,
    #[arg(
        long = "window-id",
        requires = "xy",
        conflicts_with = "ref_id",
        help = "Send background hover messages to this window from list-windows"
    )]
    #[serde(default)]
    pub window_id: Option<String>,
    #[arg(
        long = "capture-id",
        requires = "window_id",
        conflicts_with = "client",
        help = "Use pixels from this fresh window screenshot"
    )]
    #[serde(default)]
    pub capture_id: Option<String>,
    #[arg(
        long,
        requires = "window_id",
        help = "Interpret --xy in target window client pixels"
    )]
    #[serde(default)]
    pub client: bool,
    #[arg(
        long,
        help = "Background window hover dwell in ms (maximum 5000). Without --window-id, positive values are rejected in stateless mode. Use wait <ms> after a headed hover."
    )]
    pub duration: Option<u64>,
    #[arg(
        long = "timeout-ms",
        default_value_t = 5000,
        help = "Maximum ref-resolution and transient-actionability wait in milliseconds; terminal failures return immediately"
    )]
    #[serde(default = "default_ref_timeout_ms")]
    pub timeout_ms: u64,
}

#[derive(Parser, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct HoverClickArgs {
    #[arg(long = "window-id", help = "Target root window from list-windows")]
    pub window_id: String,
    #[arg(long, help = "Menu anchor in root window client pixels as x,y")]
    pub anchor: String,
    #[arg(long, help = "Menu item in root window client pixels as x,y")]
    pub item: String,
    #[arg(long, help = "Safe away point in root window client pixels as x,y")]
    pub away: String,
    #[arg(
        long = "template-png",
        help = "Base64 PNG of the observed menu, centered on item"
    )]
    pub template_png: String,
    #[arg(
        long = "timeout-ms",
        default_value_t = 5000,
        help = "Total operation deadline in milliseconds (1-30000)"
    )]
    #[serde(default = "default_ref_timeout_ms")]
    pub timeout_ms: u64,
}

fn default_menu_select_timeout_ms() -> u64 {
    15_000
}

#[derive(Parser, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct MenuSelectArgs {
    #[arg(long = "window-id", help = "Target root window from list-windows")]
    pub window_id: String,
    #[arg(long, help = "Menu anchor in root window client pixels as x,y")]
    pub anchor: String,
    #[arg(long, help = "Menu item in root window client pixels as x,y")]
    pub item: String,
    #[arg(long, help = "Safe away point in root window client pixels as x,y")]
    pub away: String,
    #[arg(long = "link-name", help = "Exact accessible name of the menu link")]
    pub link_name: String,
    #[arg(
        long = "timeout-ms",
        default_value_t = 15_000,
        help = "Total operation deadline in milliseconds (1-30000)"
    )]
    #[serde(default = "default_menu_select_timeout_ms")]
    pub timeout_ms: u64,
}

#[derive(Parser, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct MouseMoveArgs {
    #[arg(
        long,
        help = "Coordinates as x,y: screen pixels by default, window client pixels with --client, or image pixels with --capture-id"
    )]
    pub xy: String,
    #[arg(
        long = "window-id",
        help = "Target window from list-windows; delivers the move in the background"
    )]
    #[serde(default)]
    pub window_id: Option<String>,
    #[arg(
        long = "capture-id",
        requires = "window_id",
        conflicts_with = "client",
        help = "Use pixels from this fresh window screenshot"
    )]
    #[serde(default)]
    pub capture_id: Option<String>,
    #[arg(
        long,
        requires = "window_id",
        help = "Interpret --xy in target window client pixels"
    )]
    #[serde(default)]
    pub client: bool,
}

#[derive(Parser, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct MouseClickArgs {
    #[arg(
        long,
        required_unless_present = "window_xy",
        conflicts_with = "window_xy",
        help = "Coordinates as x,y: screen pixels by default, window client pixels with --client, or image pixels with --capture-id; write a negative value with = (--xy=-100,50)"
    )]
    pub xy: Option<String>,
    #[arg(
        long,
        requires = "window_id",
        conflicts_with_all = ["background", "capture_id", "client", "restore_minimized", "cursor_fallback", "semantic"],
        help = "Click a visible control at x,y pixels from the window's top-left corner using UI Automation. Requires --window-id and a single left click without modifiers."
    )]
    #[serde(default)]
    pub window_xy: Option<String>,
    #[arg(
        long,
        default_value = "left",
        help = "Mouse button: left, right, middle"
    )]
    #[serde(default = "default_mouse_button")]
    pub button: String,
    #[arg(long, default_value = "1", help = "Number of clicks")]
    #[serde(default = "default_mouse_click_count")]
    pub count: u32,
    #[arg(
        long,
        value_name = "MODIFIER",
        help = "Modifiers for a headed screen click: shift, meta, ctrl, alt or a side-specific name such as rctrl (repeatable)"
    )]
    #[serde(default)]
    pub modifiers: Vec<String>,
    #[command(flatten)]
    #[serde(flatten)]
    pub background: BackgroundClickFlags,
}

impl MouseClickArgs {
    pub(crate) fn resolved_point(&self) -> Result<(f64, f64, Option<String>), AppError> {
        match (&self.xy, &self.window_xy) {
            (Some(xy), None) => {
                if self.background.window_id.is_none() && self.background.has_delivery_options() {
                    return Err(AppError::invalid_input_with_suggestion(
                        "Background click options require --window-id",
                        "Pass the target window id from list-windows.",
                    ));
                }
                let (x, y) = parse_xy(xy)?;
                Ok((x, y, None))
            }
            (None, Some(xy)) if !self.background.has_delivery_options() => {
                let window_id =
                    self.background.window_id.as_ref().ok_or_else(|| {
                        AppError::invalid_input("--window-xy requires --window-id")
                    })?;
                let (x, y) = parse_xy(xy)?;
                Ok((x, y, Some(window_id.clone())))
            }
            _ => Err(AppError::invalid_input(
                "Use --xy, or use --window-id with --window-xy and no additional background flags",
            )),
        }
    }
}

#[derive(Args, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct BackgroundClickFlags {
    #[arg(
        long = "background",
        help = "Post the click to --window-id as window messages; the cursor and focus stay put unless --cursor-fallback or --restore-minimized is added"
    )]
    #[serde(default)]
    pub background: bool,
    #[arg(
        long = "window-id",
        help = "Target window from list-windows. Use --xy for window messages or --window-xy for an accessibility click."
    )]
    #[serde(default)]
    pub window_id: Option<String>,
    #[arg(
        long = "capture-id",
        help = "capture_id from screenshot --window-id; makes --xy image pixels instead of screen coordinates"
    )]
    #[serde(default)]
    pub capture_id: Option<String>,
    #[arg(
        long,
        help = "Interpret --xy as pixels from the target window's client origin"
    )]
    #[serde(default)]
    pub client: bool,
    #[arg(
        long = "restore-minimized",
        help = "With --background, temporarily restore a minimized target for the click, then minimize it again"
    )]
    #[serde(default)]
    pub restore_minimized: bool,
    #[arg(
        long = "cursor-fallback",
        help = "With --background, aim the cursor at the click point while messages are posted, then restore it, for frameworks that read the physical cursor"
    )]
    #[serde(default)]
    pub cursor_fallback: bool,
    #[arg(
        long = "semantic",
        help = "Try the element's accessible action for a background left click, then use hit-tested window messages if no action is available"
    )]
    #[serde(default)]
    pub semantic: bool,
}

impl BackgroundClickFlags {
    fn has_delivery_options(&self) -> bool {
        self.background
            || self.capture_id.is_some()
            || self.client
            || self.restore_minimized
            || self.cursor_fallback
            || self.semantic
    }
}

#[derive(Parser, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct MousePointArgs {
    #[arg(
        long,
        help = "Absolute coordinates as x,y; requires --headed; write a negative value with = (--xy=-100,50)"
    )]
    pub xy: String,
    #[arg(
        long,
        default_value = "left",
        help = "Mouse button: left, right, middle"
    )]
    #[serde(default = "default_mouse_button")]
    pub button: String,
    #[arg(
        long,
        value_name = "MODIFIER",
        help = "Held modifiers: shift, meta, ctrl, alt (repeatable; cmd is accepted)"
    )]
    #[serde(default)]
    pub modifiers: Vec<String>,
}
