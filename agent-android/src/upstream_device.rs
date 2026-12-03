use crate::commands::{self, Ctx};
use crate::error::{AppError, Result};
use serde_json::{Value, json};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

#[path = "upstream_device_doctor.rs"]
mod doctor;
#[path = "upstream_device_logs.rs"]
mod logs;

pub fn call(ctx: &Ctx<'_>, name: &str, args: &Value) -> Result<Value> {
    match name {
        "android_devices" => devices(ctx),
        "android_doctor" => doctor::run(ctx),
        "android_logcat" => logs::logcat(ctx, args),
        "android_crashes" => logs::crashes(ctx, args),
        "android_launch" => launch(ctx, args),
        _ => Err(AppError::invalid(format!(
            "Unknown upstream device tool: {name}"
        ))),
    }
}

pub fn screenshot_png(ctx: &Ctx<'_>, _args: &Value) -> Result<Vec<u8>> {
    let png = ctx.adb.exec_out(&["screencap", "-p"])?;
    if commands::screen::png_dimensions(&png).is_some() {
        return Ok(png);
    }
    screenshot_via_pull(ctx)
}

fn screenshot_via_pull(ctx: &Ctx<'_>) -> Result<Vec<u8>> {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let suffix = format!(
        "{}_{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    );
    let remote = format!("/sdcard/_agent_android_shot_{suffix}.png");
    let local = std::env::temp_dir().join(format!("agent_android_shot_{suffix}.png"));
    ctx.adb.shell(&["screencap", "-p", &remote])?;
    let local_text = local.display().to_string();
    let pulled = ctx
        .adb
        .run_device(&["pull", &remote, &local_text], Duration::from_secs(60));
    let _ = ctx.adb.shell(&["rm", "-f", &remote]);
    let outcome = pulled.and_then(|_| {
        std::fs::read(&local).map_err(|error| {
            AppError::new(
                "SCREENSHOT_FAILED",
                format!("Could not read pulled PNG: {error}"),
            )
        })
    });
    let _ = std::fs::remove_file(&local);
    let png = outcome?;
    if commands::screen::png_dimensions(&png).is_none() {
        return Err(AppError::new(
            "SCREENSHOT_FAILED",
            "adb pull did not return a PNG image",
        ));
    }
    Ok(png)
}

fn devices(ctx: &Ctx<'_>) -> Result<Value> {
    let devices = ctx.adb.devices()?;
    let items = devices
        .iter()
        .map(|device| {
            json!({
                "serial": device.serial,
                "state": device.state,
                "model": device.model.as_deref().unwrap_or(""),
                "emulator": emulator(&device.serial),
            })
        })
        .collect::<Vec<_>>();
    Ok(json!({"devices": items}))
}

fn emulator(serial: &str) -> Option<&'static str> {
    let port = serial
        .rsplit_once(':')
        .map(|(_, port)| port)
        .or_else(|| serial.strip_prefix("emulator-"))?
        .parse::<u16>()
        .ok()?;
    match port {
        16384 => Some("MuMu 12"),
        7555 => Some("MuMu 6"),
        5555 => Some("LDPlayer / BlueStacks 5 / Genymotion"),
        5554 => Some("LDPlayer / Android AVD"),
        62001 => Some("Nox"),
        21503 => Some("MEmu"),
        5625 => Some("BlueStacks 5"),
        58526 => Some("WSA"),
        6555 => Some("TT"),
        53001 => Some("Haimawan"),
        _ => None,
    }
}

fn launch(ctx: &Ctx<'_>, args: &Value) -> Result<Value> {
    let package = args
        .get("package")
        .and_then(Value::as_str)
        .ok_or_else(|| AppError::invalid("package is required"))?;
    commands::apps::validate_package(package)?;
    ctx.check_write("launch")?;
    let serial = ctx.adb.serial()?.to_string();
    let report = ctx.adb.shell_report(&[
        "monkey",
        "-p",
        package,
        "-c",
        "android.intent.category.LAUNCHER",
        "1",
    ])?;
    if report.text.contains("No activities found") {
        return Err(AppError::new(
            "LAUNCH_NO_ENTRY",
            format!("Package {package} has no launcher activity"),
        ));
    }
    if injected_events(&report.text) {
        return Ok(action(&serial, package, "monkey", None));
    }
    let resolution = ctx
        .adb
        .shell(&["cmd", "package", "resolve-activity", "--brief", package])?;
    let component = resolution
        .lines()
        .rev()
        .map(str::trim)
        .find(|line| line.contains(package) && safe_component(line))
        .ok_or_else(|| AppError::new("LAUNCH_FAILED", "Could not resolve a launcher activity"))?;
    let started = ctx.adb.shell_report(&["am", "start", "-n", component])?;
    if started.text.contains("Error") || started.text.contains("Exception") {
        return Err(AppError::new("LAUNCH_FAILED", started.text));
    }
    started.check()?;
    Ok(action(&serial, package, "am_start", Some(component)))
}

fn injected_events(output: &str) -> bool {
    output.lines().any(|line| {
        line.trim()
            .strip_prefix("Events injected:")
            .and_then(|count| count.trim().parse::<u32>().ok())
            .is_some_and(|count| count > 0)
    })
}

fn safe_component(component: &str) -> bool {
    component.contains('/')
        && component.chars().all(|character| {
            character.is_ascii_alphanumeric() || matches!(character, '.' | '_' | '-' | '/')
        })
}

fn action(serial: &str, package: &str, method: &str, component: Option<&str>) -> Value {
    let mut result = json!({
        "device": serial,
        "action": "launch",
        "package": package,
        "method": method,
        "next": "重新执行 snapshot 确认界面变化",
    });
    if let Some(component) = component {
        result["component"] = json!(component);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::{emulator, injected_events};

    #[test]
    fn emulator_names_match_known_upstream_ports() {
        assert_eq!(emulator("127.0.0.1:16384"), Some("MuMu 12"));
        assert_eq!(emulator("emulator-5554"), Some("LDPlayer / Android AVD"));
        assert_eq!(emulator("USB123"), None);
    }

    #[test]
    fn monkey_requires_a_positive_injection_count() {
        assert!(injected_events("Events injected: 1\n"));
        assert!(!injected_events("Events injected: 0\n"));
        assert!(!injected_events("Events injected: nope\n"));
    }
}
