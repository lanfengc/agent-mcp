use crate::commands::{self, Ctx};
use crate::error::Result;
use serde_json::{Value, json};
use std::fs;

pub(super) fn run(ctx: &Ctx<'_>) -> Result<Value> {
    let mut checks = Vec::new();
    let adb = match ctx.adb.version() {
        Ok(version) => {
            checks.push(check(
                "adb",
                "ok",
                format!("{} ({version})", ctx.adb.exe_display().unwrap_or_default()),
                &[],
            ));
            true
        }
        Err(error) => {
            checks.push(check(
                "adb",
                "fail",
                error.message,
                &["Install Android platform-tools or set AGENT_ANDROID_ADB"],
            ));
            false
        }
    };
    let devices = if adb { ctx.adb.devices().ok() } else { None };
    match &devices {
        Some(items) if items.iter().any(|item| item.ready()) => checks.push(check(
            "devices",
            "ok",
            format!(
                "{} online device(s)",
                items.iter().filter(|item| item.ready()).count()
            ),
            &[],
        )),
        Some(items) => checks.push(check(
            "devices",
            "fail",
            format!("No online device; {} listed", items.len()),
            &["Connect a device and accept its USB debugging prompt"],
        )),
        None => checks.push(check(
            "devices",
            "fail",
            "Could not list devices".into(),
            &["Check adb server and connection"],
        )),
    }
    let selected = ctx.adb.serial().ok().filter(|serial| {
        devices.as_ref().is_some_and(|items| {
            items
                .iter()
                .any(|item| item.ready() && item.serial == *serial)
        })
    });
    if selected.is_some() {
        let remote = format!("/sdcard/_agent_android_probe_{}.xml", std::process::id());
        let dump = ctx.adb.shell(&["uiautomator", "dump", &remote]);
        let _ = ctx.adb.shell(&["rm", "-f", &remote]);
        let works = dump
            .as_ref()
            .is_ok_and(|output| output.contains("dumped to"));
        checks.push(check(
            "uiautomator",
            if works { "ok" } else { "warn" },
            if works {
                "UI hierarchy dump available"
            } else {
                "UI hierarchy dump unavailable"
            }
            .into(),
            if works {
                &[]
            } else {
                &["Check UI animation and accessibility; the optional companion can provide snapshots"]
            },
        ));
        match commands::device::screen_size(ctx) {
            Ok((width, height)) => {
                checks.push(check("screen", "ok", format!("{width}x{height}"), &[]))
            }
            Err(error) => checks.push(check("screen", "warn", error.message, &[])),
        }
    } else {
        checks.push(check(
            "uiautomator",
            "info",
            "No selected device".into(),
            &[],
        ));
        checks.push(check("screen", "info", "No selected device".into(), &[]));
    }
    checks.push(cache_check(ctx));
    let companion = if selected.is_some() {
        crate::upstream_bridge::health(ctx).unwrap_or(false)
    } else {
        false
    };
    checks.push(check(
        "companion",
        if companion { "ok" } else { "info" },
        if companion {
            "Companion service reachable"
        } else {
            "Companion service unavailable or no device selected"
        }
        .into(),
        if companion {
            &[]
        } else {
            &["Use an enabled ADBKeyboard, or explicitly configure the optional companion token"]
        },
    ));
    checks.push(resource_check(ctx, selected.is_some()));
    checks.push(check(
        "environment",
        if selected.is_some() { "ok" } else { "warn" },
        selected.map_or_else(
            || "No ready device selected".to_string(),
            |serial| {
                format!(
                    "Selected {serial}{}",
                    super::emulator(serial)
                        .map(|name| format!(" ({name})"))
                        .unwrap_or_default()
                )
            },
        ),
        &[],
    ));
    let failed = checks
        .iter()
        .filter(|item| item["status"] == "fail")
        .count();
    let warned = checks
        .iter()
        .filter(|item| item["status"] == "warn")
        .count();
    let next_actions = checks
        .iter()
        .flat_map(|item| item["fix"].as_array().into_iter().flatten().cloned())
        .collect::<Vec<_>>();
    Ok(json!({
        "ok": failed == 0,
        "summary": format!("{} checks: {failed} failed, {warned} warnings", checks.len()),
        "checks": checks,
        "next_actions": next_actions,
    }))
}

fn resource_check(ctx: &Ctx<'_>, selected: bool) -> Value {
    if !selected {
        return check("resources", "info", "No selected device".into(), &[]);
    }
    let battery = ctx
        .adb
        .shell(&["dumpsys", "battery"])
        .ok()
        .and_then(|output| {
            output.lines().find_map(|line| {
                line.trim()
                    .strip_prefix("level:")
                    .and_then(|level| level.trim().parse::<u32>().ok())
            })
        });
    let free_mb = ctx
        .adb
        .shell(&["df", "-k", "/data"])
        .ok()
        .and_then(|output| {
            output.lines().last().and_then(|line| {
                line.split_whitespace()
                    .nth(3)
                    .and_then(|value| value.parse::<u64>().ok())
                    .map(|kilobytes| kilobytes / 1024)
            })
        });
    let low = battery.is_some_and(|level| level < 15) || free_mb.is_some_and(|free| free < 200);
    let status = if low {
        "warn"
    } else if battery.is_some() || free_mb.is_some() {
        "ok"
    } else {
        "info"
    };
    let detail = format!(
        "Battery: {}; free /data: {} MiB",
        battery.map_or_else(|| "unknown".to_string(), |level| format!("{level}%")),
        free_mb.map_or_else(|| "unknown".to_string(), |free| free.to_string()),
    );
    check("resources", status, detail, &[])
}

fn cache_check(ctx: &Ctx<'_>) -> Value {
    let path = ctx.home.join(format!(".write_test_{}", std::process::id()));
    let writable = fs::create_dir_all(ctx.home)
        .and_then(|_| fs::write(&path, b"ok"))
        .is_ok();
    if writable {
        let _ = fs::remove_file(&path);
    }
    check(
        "cache",
        if writable { "ok" } else { "fail" },
        ctx.home.display().to_string(),
        if writable {
            &[]
        } else {
            &["Set a writable Android state directory"]
        },
    )
}

fn check(name: &str, status: &str, detail: String, fix: &[&str]) -> Value {
    json!({"name": name, "status": status, "detail": detail, "fix": fix})
}
