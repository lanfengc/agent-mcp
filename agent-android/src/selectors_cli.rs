use crate::commands::Ctx;
use crate::error::AppError;
use clap::Args;
use serde::Serialize;
use std::process::ExitCode;

#[derive(Args, Debug, Serialize)]
pub struct Target {
    target: String,
}

#[derive(Args, Debug, Serialize)]
pub struct Input {
    text: String,
    #[arg(long)]
    #[serde(skip_serializing_if = "Option::is_none")]
    target: Option<String>,
    #[arg(long)]
    clear: bool,
}

#[derive(Args, Debug, Serialize)]
pub struct ScrollTo {
    target: String,
    #[arg(long, default_value_t = 8)]
    max: u32,
    #[arg(long, default_value = "up")]
    direction: String,
}

#[derive(Args, Debug, Serialize)]
pub struct Crashes {
    #[arg(long, default_value_t = 3)]
    limit: u32,
}

#[derive(Args, Debug, Serialize)]
pub struct Flow {
    flow: String,
    #[arg(long)]
    continue_on_error: bool,
}

pub fn run(ctx: &Ctx<'_>, name: &'static str, args: &impl Serialize) -> ExitCode {
    let command = match name {
        "android_tap" => "tap_target",
        _ => name.trim_start_matches("android_"),
    };
    let data = serde_json::to_value(args)
        .map_err(|e| AppError::invalid(e.to_string()))
        .and_then(|args| crate::upstream::call_default(ctx, name, &args));
    crate::finish(command, data)
}
