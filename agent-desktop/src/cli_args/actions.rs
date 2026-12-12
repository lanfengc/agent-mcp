use clap::Parser;
use serde::Deserialize;

fn default_scroll_amount() -> u32 {
    3
}

fn default_scroll_direction() -> String {
    "down".to_string()
}

fn default_ref_timeout_ms() -> u64 {
    5000
}

#[derive(Parser, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct TypeArgs {
    #[arg(
        value_name = "REF",
        help = "Qualified ref from snapshot (@<snapshot_id>:eN)"
    )]
    pub ref_id: String,
    #[arg(
        value_name = "TEXT",
        allow_hyphen_values = true,
        help = "Text to type",
        required_unless_present = "stdin",
        conflicts_with = "stdin"
    )]
    pub text: Option<String>,
    #[arg(
        long = "timeout-ms",
        help = "Maximum wait in milliseconds, covering ref resolution, actionability and delivery of the text; default 5000 plus 30 per character of TEXT; 0 disables the wait"
    )]
    #[serde(default)]
    pub timeout_ms: Option<u64>,
    #[arg(
        long,
        help = "Read up to 10,000 bytes of UTF-8 text from a pipe or file"
    )]
    #[serde(skip)]
    pub stdin: bool,
    #[arg(
        long = "interval-ms",
        value_parser = clap::value_parser!(u64).range(1..=2000),
        help = "Type one keystroke every N ms (1-2000) instead of inserting TEXT at once; --timeout-ms then applies to each keystroke, and 0 makes each keystroke try once"
    )]
    #[serde(default)]
    pub interval_ms: Option<u64>,
}

impl TypeArgs {
    pub(crate) fn effective_timeout_ms(&self) -> u64 {
        if let Some(interval_ms) = self.interval_ms {
            return agent_desktop_core::commands::type_text::interval_budget_ms(
                self.text.as_deref().unwrap_or_default(),
                interval_ms,
                self.timeout_ms,
            );
        }
        self.timeout_ms.unwrap_or_else(|| {
            agent_desktop_core::commands::type_text::default_timeout_ms(
                self.text.as_deref().unwrap_or_default(),
            )
        })
    }
}

#[derive(Parser, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct SetValueArgs {
    #[arg(
        value_name = "REF",
        help = "Qualified ref from snapshot (@<snapshot_id>:eN)"
    )]
    pub ref_id: String,
    #[arg(
        value_name = "VALUE",
        allow_hyphen_values = true,
        help = "Value to set",
        required_unless_present = "stdin",
        conflicts_with = "stdin"
    )]
    pub value: Option<String>,
    #[arg(
        long = "timeout-ms",
        default_value_t = 5000,
        help = "Maximum ref-resolution and transient-actionability wait in milliseconds; terminal failures return immediately"
    )]
    #[serde(default = "default_ref_timeout_ms")]
    pub timeout_ms: u64,
    #[arg(long, help = "Read up to 128 KiB of UTF-8 text from a pipe or file")]
    #[serde(skip)]
    pub stdin: bool,
}

#[derive(Parser, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct SelectArgs {
    #[arg(
        value_name = "REF",
        help = "Qualified ref from snapshot (@<snapshot_id>:eN)"
    )]
    pub ref_id: String,
    #[arg(value_name = "VALUE", help = "Option to select")]
    pub value: String,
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
pub(crate) struct ScrollArgs {
    #[arg(
        value_name = "REF",
        help = "Qualified ref from snapshot (@<snapshot_id>:eN)"
    )]
    pub ref_id: String,
    #[arg(
        long,
        default_value = "down",
        help = "Direction: up, down, left, right"
    )]
    #[serde(default = "default_scroll_direction")]
    pub direction: String,
    #[arg(long, default_value = "3", help = "Number of scroll units")]
    #[serde(default = "default_scroll_amount")]
    pub amount: u32,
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
pub(crate) struct PressArgs {
    #[arg(
        value_name = "COMBO",
        required_unless_present = "text",
        conflicts_with = "text",
        help = "Key combo: return, escape, cmd+c, shift+tab ...; a side modifier is l or r plus a neutral name, such as lcmd rcmd lwin rwin lsuper rsuper lalt ralt lopt ropt lctrl rctrl lshift rshift, and the key may be one (lcmd+rcmd)"
    )]
    pub combo: Option<String>,
    #[arg(
        long,
        requires = "window_id",
        help = "Send Unicode text to the named window with background WM_CHAR messages"
    )]
    #[serde(default)]
    pub text: Option<String>,
    #[arg(
        long,
        help = "Target application name; focused-key delivery requires its window to hold focus unless --headed is allowed"
    )]
    pub app: Option<String>,
    #[arg(
        long = "window-id",
        help = "Target this window from list-windows; bare named keys and --text use background delivery by default"
    )]
    #[serde(default)]
    pub window_id: Option<String>,
    #[arg(
        long = "receiver-hwnd",
        requires = "window_id",
        help = "Verified receiver HWND from a fresh background click. Required for --text in background-only mode"
    )]
    #[serde(default)]
    pub receiver_hwnd: Option<String>,
    #[arg(
        long,
        requires = "window_id",
        help = "Post a bare named key or --text to --window-id without moving focus"
    )]
    #[serde(default)]
    pub background: bool,
    #[arg(
        long,
        help = "Send the combo even if the adapter flags it as a dangerous shortcut"
    )]
    #[serde(default)]
    pub force: bool,
}

#[derive(Parser, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct KeyComboArgs {
    #[arg(
        value_name = "COMBO",
        help = "Key or modifier to hold/release: shift, meta, ctrl ... (cmd is accepted); the command is rejected in stateless mode, use press instead"
    )]
    pub combo: String,
    #[arg(
        long,
        help = "Send the combo even if the adapter flags it as a dangerous shortcut"
    )]
    #[serde(default)]
    pub force: bool,
}

#[path = "actions_mouse.rs"]
mod mouse;
#[cfg(test)]
pub(crate) use mouse::BackgroundClickFlags;
pub(crate) use mouse::{
    HoverArgs, HoverClickArgs, MenuSelectArgs, MouseClickArgs, MouseMoveArgs, MousePointArgs,
};

#[cfg(test)]
#[path = "actions_tests.rs"]
mod tests;
