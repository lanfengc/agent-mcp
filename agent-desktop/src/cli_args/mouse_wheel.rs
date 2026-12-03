use clap::{Args, Parser};
use serde::Deserialize;

const DEFAULT_VERTICAL_LINES: f64 = -3.0;

#[derive(Parser, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct MouseWheelArgs {
    #[arg(
        long,
        help = "Screen X coordinate by default, target client X with --client, or image X with --capture-id; write a negative value with = (--x=-100)"
    )]
    pub x: f64,
    #[arg(
        long,
        help = "Screen Y coordinate by default, target client Y with --client, or image Y with --capture-id; write a negative value with = (--y=-100)"
    )]
    pub y: f64,
    #[arg(
        long,
        allow_negative_numbers = true,
        help = "Vertical wheel lines; positive scrolls up, negative scrolls down (default -3 when --dx is absent, else 0)"
    )]
    #[serde(default)]
    pub dy: Option<f64>,
    #[arg(
        long,
        default_value = "0",
        allow_negative_numbers = true,
        help = "Horizontal wheel lines; positive scrolls right, negative scrolls left"
    )]
    #[serde(default)]
    pub dx: f64,
    #[arg(
        long,
        value_name = "MODIFIER",
        help = "Held modifiers for headed wheel input: shift, meta, ctrl, alt (repeatable; rejected with --window-id)"
    )]
    #[serde(default)]
    pub modifiers: Vec<String>,
    #[command(flatten)]
    #[serde(flatten)]
    pub background: BackgroundWheelFlags,
}

#[derive(Args, Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct BackgroundWheelFlags {
    #[arg(
        long = "window-id",
        help = "Target window from list-windows; delivers wheel messages without moving the system cursor"
    )]
    #[serde(default)]
    pub window_id: Option<String>,
    #[arg(
        long = "capture-id",
        requires = "window_id",
        conflicts_with = "client",
        help = "Interpret --x and --y as pixels from this fresh target-window screenshot"
    )]
    #[serde(default)]
    pub capture_id: Option<String>,
    #[arg(
        long,
        requires = "window_id",
        help = "Interpret --x and --y in target-window client pixels"
    )]
    #[serde(default)]
    pub client: bool,
}

impl MouseWheelArgs {
    pub(crate) fn vertical_lines(&self) -> f64 {
        self.dy.unwrap_or(if self.dx == 0.0 {
            DEFAULT_VERTICAL_LINES
        } else {
            0.0
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(dx: f64, dy: Option<f64>) -> MouseWheelArgs {
        MouseWheelArgs {
            x: 0.0,
            y: 0.0,
            dy,
            dx,
            modifiers: Vec::new(),
            background: BackgroundWheelFlags::default(),
        }
    }

    #[test]
    fn no_delta_scrolls_down_three_lines() {
        assert_eq!(args(0.0, None).vertical_lines(), -3.0);
    }

    #[test]
    fn a_horizontal_delta_alone_adds_no_vertical_scroll() {
        assert_eq!(args(5.0, None).vertical_lines(), 0.0);
    }

    #[test]
    fn an_explicit_vertical_delta_is_kept_with_or_without_a_horizontal_one() {
        assert_eq!(args(5.0, Some(2.0)).vertical_lines(), 2.0);
        assert_eq!(args(0.0, Some(0.0)).vertical_lines(), 0.0);
    }

    #[test]
    fn window_targeting_is_available_in_cli_and_batch_json() {
        let cli = MouseWheelArgs::try_parse_from([
            "mouse-wheel",
            "--window-id",
            "w-42",
            "--client",
            "--x",
            "12",
            "--y",
            "34",
        ])
        .unwrap();
        assert_eq!(cli.background.window_id.as_deref(), Some("w-42"));
        assert!(cli.background.client);
        let batch: MouseWheelArgs = serde_json::from_value(serde_json::json!({
            "window_id": "w-42",
            "capture_id": "capture-token",
            "x": 12,
            "y": 34,
        }))
        .unwrap();
        assert_eq!(
            batch.background.capture_id.as_deref(),
            Some("capture-token")
        );
        assert!(
            MouseWheelArgs::try_parse_from([
                "mouse-wheel",
                "--window-id",
                "w-42",
                "--client",
                "--capture-id",
                "capture-token",
                "--x",
                "12",
                "--y",
                "34",
            ])
            .is_err()
        );
    }
}
