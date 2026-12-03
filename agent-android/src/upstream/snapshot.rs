use crate::commands::{Ctx, device, snapshot as native};
use crate::error::{AppError, Result};
use roxmltree::{Document, Node};
use serde_json::{Value, json};
use std::path::PathBuf;

pub fn take(ctx: &Ctx<'_>, args: &Value) -> Result<Value> {
    capture(ctx, args, true)
}

pub fn read(ctx: &Ctx<'_>, args: &Value) -> Result<Value> {
    capture(ctx, args, false)
}

fn capture(ctx: &Ctx<'_>, args: &Value, publish: bool) -> Result<Value> {
    let full = args.get("full").and_then(Value::as_bool).unwrap_or(false);
    let compact = args
        .get("compact")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let serial = ctx.adb.serial()?.to_string();
    let (mut all, source) = match crate::upstream_bridge::snapshot(ctx) {
        Ok(value) if value.get("nodes").and_then(Value::as_array).is_some() => (
            value["nodes"].as_array().cloned().unwrap_or_default(),
            "accessibility",
        ),
        _ => (parse_nodes(&native::raw_xml(ctx)?)?, "uiautomator"),
    };
    for (index, node) in all.iter_mut().enumerate() {
        if node.get("id").and_then(Value::as_str).is_none() {
            node["id"] = json!(format!("n{index}"));
        }
        if node.get("password") == Some(&json!(true))
            && std::env::var_os("AGENT_ANDROID_UNMASK").is_none()
        {
            node["text"] = json!("••••••");
            node["masked"] = json!(true);
        }
    }
    let package = all
        .iter()
        .filter_map(|node| node.get("package").and_then(Value::as_str))
        .find(|name| !name.is_empty())
        .unwrap_or("")
        .to_string();
    let screen = device::screen_size(ctx)
        .map(|(width, height)| json!([width, height]))
        .unwrap_or_else(|_| json!([0, 0]));
    let raw_count = all.len();
    let visible: Vec<Value> = all
        .iter()
        .filter(|node| (full || meaningful(node)) && visible_bounds(node))
        .cloned()
        .collect();
    let count = visible.len();
    let nodes: Vec<Value> = if compact {
        visible.iter().map(compact_node).collect()
    } else {
        visible
    };
    let stored = json!({
        "device": serial,
        "screen": screen,
        "package": package,
        "nodes": all,
        "node_count": raw_count
    });
    if publish {
        save(ctx, &stored)?;
    }
    Ok(json!({
        "device": serial,
        "screen": screen,
        "package": package,
        "node_count": count,
        "raw_node_count": raw_count,
        "filtered_out": raw_count.saturating_sub(count),
        "nodes": nodes,
        "compact": compact,
        "source": source,
        "usage": "用 element.id 作为 tap/input 的 target；每次操作后重新 snapshot 确认结果",
        "warning": "uiautomator 可能返回过期层级；涉及关键判断时请配合 screenshot 交叉验证"
    }))
}

fn visible_bounds(node: &Value) -> bool {
    let Some(bounds) = node["bounds"].as_array() else {
        return false;
    };
    let value = |index| bounds.get(index).and_then(Value::as_i64).unwrap_or(0);
    value(2) > value(0) && value(3) > value(1)
}

pub fn load(ctx: &Ctx<'_>) -> Result<Value> {
    let path = cache_path(ctx)?;
    let bytes = std::fs::read(path).map_err(|_| {
        AppError::new(
            "SNAPSHOT_NOT_FOUND",
            "No recent upstream snapshot for this device",
        )
        .with_suggestion("Call android_snapshot in upstream mcp first")
    })?;
    serde_json::from_slice(&bytes)
        .map_err(|error| AppError::new("STATE_READ_FAILED", format!("Invalid snapshot: {error}")))
}

fn save(ctx: &Ctx<'_>, value: &Value) -> Result<()> {
    let path = cache_path(ctx)?;
    let parent = path
        .parent()
        .ok_or_else(|| AppError::invalid("Invalid snapshot path"))?;
    std::fs::create_dir_all(parent).map_err(|error| {
        AppError::new(
            "STATE_WRITE_FAILED",
            format!("Cannot create snapshot cache: {error}"),
        )
    })?;
    let bytes = serde_json::to_vec(value).map_err(|error| {
        AppError::new(
            "STATE_WRITE_FAILED",
            format!("Cannot serialize snapshot: {error}"),
        )
    })?;
    let temporary = path.with_extension(format!("{}.tmp", std::process::id()));
    std::fs::write(&temporary, bytes).map_err(|error| {
        AppError::new(
            "STATE_WRITE_FAILED",
            format!("Cannot write snapshot: {error}"),
        )
    })?;
    std::fs::rename(&temporary, &path).map_err(|error| {
        AppError::new(
            "STATE_WRITE_FAILED",
            format!("Cannot publish snapshot: {error}"),
        )
    })
}

fn cache_path(ctx: &Ctx<'_>) -> Result<PathBuf> {
    let serial = ctx.adb.serial()?;
    let encoded: String = serial
        .as_bytes()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    Ok(ctx
        .home
        .join("upstream_nodes")
        .join(format!("{encoded}.json")))
}

fn parse_nodes(xml: &str) -> Result<Vec<Value>> {
    let document = Document::parse(xml)
        .map_err(|error| AppError::new("UI_PARSE_FAILED", format!("Invalid UI XML: {error}")))?;
    let root = document.root_element();
    let mut nodes = Vec::new();
    if root.tag_name().name() == "hierarchy" {
        for child in root.children().filter(|node| node.is_element()) {
            walk(child, 0, None, &mut nodes);
        }
    } else {
        walk(root, 0, None, &mut nodes);
    }
    Ok(nodes)
}

fn walk(element: Node<'_, '_>, depth: usize, parent: Option<&str>, nodes: &mut Vec<Value>) {
    let id = format!("n{}", nodes.len());
    let class = element.attribute("class").unwrap_or("");
    let bounds =
        crate::bounds::Bounds::parse(element.attribute("bounds").unwrap_or("")).unwrap_or_default();
    let is_true = |key| element.attribute(key) == Some("true");
    nodes.push(json!({
        "id": id,
        "parent": parent,
        "depth": depth,
        "index": element.attribute("index").and_then(|value| value.parse::<usize>().ok()).unwrap_or(0),
        "text": element.attribute("text").unwrap_or(""),
        "content_desc": element.attribute("content-desc").unwrap_or(""),
        "resource_id": element.attribute("resource-id").unwrap_or(""),
        "class": class.rsplit('.').next().unwrap_or(class),
        "package": element.attribute("package").unwrap_or(""),
        "bounds": [bounds.left, bounds.top, bounds.right, bounds.bottom],
        "center": [bounds.center().x, bounds.center().y],
        "clickable": is_true("clickable"),
        "long_clickable": is_true("long-clickable"),
        "scrollable": is_true("scrollable"),
        "editable": is_true("editable") || class.contains("EditText"),
        "enabled": is_true("enabled"),
        "checked": is_true("checked"),
        "focused": is_true("focused"),
        "password": is_true("password")
    }));
    for child in element.children().filter(|node| node.is_element()) {
        walk(child, depth + 1, Some(&id), nodes);
    }
}

fn meaningful(node: &Value) -> bool {
    ["text", "content_desc", "resource_id"]
        .iter()
        .any(|key| node[*key].as_str().is_some_and(|value| !value.is_empty()))
        || ["clickable", "scrollable", "editable", "checked"]
            .iter()
            .any(|key| node[*key] == true)
}

fn compact_node(node: &Value) -> Value {
    let mut output = serde_json::Map::new();
    for key in [
        "id",
        "text",
        "content_desc",
        "class",
        "bounds",
        "clickable",
        "editable",
        "scrollable",
        "checked",
    ] {
        if let Some(value) = node.get(key) {
            output.insert(key.to_string(), value.clone());
        }
    }
    Value::Object(output)
}

#[cfg(test)]
#[path = "snapshot_tests.rs"]
mod tests;
