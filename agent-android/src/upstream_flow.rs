use crate::commands::{Ctx, screen};
use crate::error::{AppError, Result};
use crate::upstream;
use serde::Deserialize;
use serde_json::{Value, json};
use std::fs;
use std::path::Path;
use std::time::{Duration, Instant};

mod steps;
use steps::{Action, Plan, Step};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Request {
    flow: String,
    #[serde(default)]
    continue_on_error: bool,
    #[serde(rename = "device")]
    _device: Option<String>,
}

pub fn call(ctx: &Ctx<'_>, _name: &str, args: &Value) -> Result<Value> {
    run(ctx, args, true)
}

pub fn call_default(ctx: &Ctx<'_>, _name: &str, args: &Value) -> Result<Value> {
    let report = run(ctx, args, false)?;
    if report["ok"] == false {
        return Err(AppError::new(
            "FLOW_FAILED",
            format!("{} flow step(s) failed", report["failed"]),
        )
        .with_details(report));
    }
    Ok(report)
}

fn run(ctx: &Ctx<'_>, args: &Value, allow_node_ids: bool) -> Result<Value> {
    let request: Request = serde_json::from_value(args.clone())
        .map_err(|e| AppError::invalid(format!("Invalid flow arguments: {e}")))?;
    let raw = if request.flow.trim_start().starts_with('{') {
        request.flow
    } else {
        let path = Path::new(&request.flow);
        screen::ensure_local_path(path)?;
        fs::read_to_string(path).map_err(|e| {
            AppError::new(
                "FLOW_READ_FAILED",
                format!("Cannot read {}: {e}", path.display()),
            )
        })?
    };
    let plan = Plan::parse(&raw)?;
    if !allow_node_ids {
        for step in &plan.steps {
            step.check_selectors()?;
        }
    }
    if plan.steps.iter().any(Step::changes_device) {
        ctx.check_write("run_flow")?;
    }
    let serial = ctx.adb.serial()?;
    let started = Instant::now();
    let mut run = Run {
        ctx,
        records: Vec::new(),
        failed: 0,
        keep_going: request.continue_on_error || plan.on_failure == "continue",
        publish_snapshot: allow_node_ids,
    };
    run.execute(&plan.steps);
    let passed = run.records.len() - run.failed;
    Ok(json!({
        "flow": plan.name, "device": serial, "dry_run": false, "total": plan.steps.len(),
        "executed": run.records.len(), "passed": passed, "failed": run.failed,
        "ok": run.failed == 0, "cost_s": started.elapsed().as_secs_f64(), "steps": run.records
    }))
}

struct Run<'a> {
    ctx: &'a Ctx<'a>,
    records: Vec<Value>,
    failed: usize,
    keep_going: bool,
    publish_snapshot: bool,
}

impl Run<'_> {
    fn execute(&mut self, steps: &[Step]) {
        for step in steps {
            if self.stopped() {
                break;
            }
            let started = Instant::now();
            let result = match step {
                Step::Atomic(name, action) => self.atomic(action).map(Some).map_err(|e| (*name, e)),
                Step::Repeat(count, body) => {
                    for _ in 0..*count {
                        if self.stopped() || body.is_empty() {
                            break;
                        }
                        self.execute(body);
                    }
                    Ok(None)
                }
                Step::If(text, yes, no) => self
                    .visible(text)
                    .map(|found| {
                        self.execute(if found { yes } else { no });
                        None
                    })
                    .map_err(|e| ("if", e)),
                Step::While(text, max, body) => self
                    .while_visible(text, *max, body)
                    .map(|()| None)
                    .map_err(|e| ("while", e)),
            };
            match result {
                Ok(None) => {}
                Ok(Some(detail)) => self.record(step.name(), true, started, detail),
                Err((name, err)) => {
                    self.failed += 1;
                    self.record(name, false, started, json!({"error": err.message, "error_code": err.code, "hint": err.suggestion}));
                }
            }
        }
    }

    fn record(&mut self, name: &str, ok: bool, started: Instant, detail: Value) {
        self.records
            .push(json!({"step": self.records.len() + 1, "action": name,
            "ok": ok, "cost_s": started.elapsed().as_secs_f64(), "detail": detail}));
    }

    fn stopped(&self) -> bool {
        self.failed > 0 && !self.keep_going
    }

    fn visible(&self, text: &str) -> Result<bool> {
        Ok(!text.is_empty() && contains(&upstream::observe(self.ctx)?, text))
    }

    fn while_visible(&mut self, text: &str, max: u64, body: &[Step]) -> Result<()> {
        for _ in 0..max {
            if self.stopped() || !self.visible(text)? {
                break;
            }
            self.execute(body);
        }
        Ok(())
    }

    fn atomic(&self, action: &Action) -> Result<Value> {
        match action {
            Action::Tool(name, args) => upstream::call(self.ctx, name, args),
            Action::Wait(duration) => {
                std::thread::sleep(*duration);
                Ok(json!({"slept": duration.as_secs_f64()}))
            }
            Action::Screenshot(path) => write_screenshot(self.ctx, path),
            Action::Snapshot => {
                let data = if self.publish_snapshot {
                    upstream::call(self.ctx, "android_snapshot", &json!({}))?
                } else {
                    upstream::observe(self.ctx)?
                };
                Ok(json!({"package": data["package"], "nodes": data["node_count"]}))
            }
            Action::Assert(conditions) => conditions.check(&upstream::observe(self.ctx)?),
        }
    }
}

pub(crate) fn write_screenshot(ctx: &Ctx<'_>, path: &Path) -> Result<Value> {
    screen::ensure_local_path(path)?;
    if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
        fs::create_dir_all(parent)
            .map_err(|e| AppError::new("SCREENSHOT_FAILED", e.to_string()))?;
    }
    let args = crate::args::ScreenshotArgs {
        path: Some(path.to_owned()),
    };
    Ok(screen::screenshot(ctx, &args)?.data)
}

fn contains(snapshot: &Value, text: &str) -> bool {
    snapshot["nodes"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|node| node["text"].as_str())
        .any(|item| item.contains(text))
}

#[cfg(test)]
mod tests;
