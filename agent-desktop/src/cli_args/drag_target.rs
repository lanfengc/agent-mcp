use clap::Args;
use serde::Deserialize;

#[derive(Args, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct DragTargetArgs {
    #[arg(long, conflicts_with_all = ["from", "to"], help = "Deliver the drag to one window in the background using both coordinate endpoints")]
    pub window_id: Option<String>,
    #[arg(
        long,
        requires = "window_id",
        conflicts_with = "capture_id",
        help = "Use window client pixels for both endpoints"
    )]
    #[serde(default)]
    pub client: bool,
    #[arg(
        long,
        requires = "window_id",
        help = "Use image pixels from this window screenshot for both endpoints"
    )]
    pub capture_id: Option<String>,
    #[arg(long, help = "Source element ref; requires --headed")]
    pub from: Option<String>,
    #[arg(
        long,
        name = "from-xy",
        help = "Source coordinates as x,y; write a negative value with = (--from-xy=-100,50)"
    )]
    pub from_xy: Option<String>,
    #[arg(long, help = "Destination element ref; requires --headed")]
    pub to: Option<String>,
    #[arg(
        long,
        name = "to-xy",
        help = "Destination coordinates as x,y; write a negative value with = (--to-xy=-100,50)"
    )]
    pub to_xy: Option<String>,
}
