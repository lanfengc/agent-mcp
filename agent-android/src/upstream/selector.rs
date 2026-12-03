use crate::bounds::Point;
use crate::commands::Ctx;
use crate::error::{AppError, Result};
use serde_json::{Value, json};

use super::snapshot;

pub fn resolve(ctx: &Ctx<'_>, target: &str) -> Result<Value> {
    if coordinates(target.trim()).is_some() {
        return find(&[], target);
    }
    if !super::is_node_ref(target) {
        let fresh = snapshot::read(ctx, &json!({"full": true}))?;
        let nodes = fresh["nodes"]
            .as_array()
            .ok_or_else(|| AppError::new("UI_NOT_AVAILABLE", "Fresh snapshot has no nodes"))?;
        return find(nodes, target);
    }
    let cached = snapshot::load(ctx)?;
    let nodes = cached["nodes"]
        .as_array()
        .ok_or_else(|| AppError::new("STATE_READ_FAILED", "Snapshot nodes are missing"))?;
    find(nodes, target)
}

pub fn find(nodes: &[Value], target: &str) -> Result<Value> {
    let target = target.trim();
    if target.is_empty() {
        return Err(AppError::invalid("target must not be empty"));
    }
    let (query, nth) = split_nth(target);
    if let Some(point) = coordinates(query) {
        return Ok(json!({
            "id": "coord", "text": format!("({},{})", point.x, point.y),
            "center": [point.x, point.y],
            "bounds": [point.x, point.y, point.x, point.y],
            "clickable": false,
            "class": "Coordinate"
        }));
    }
    if query.len() > 1 && query.starts_with('n') && query[1..].chars().all(|c| c.is_ascii_digit()) {
        let node = nodes
            .iter()
            .find(|node| node["id"] == query)
            .ok_or_else(|| {
                AppError::new(
                    "ELEMENT_NOT_FOUND",
                    format!("Node {query} is absent from the latest snapshot"),
                )
            })?;
        return clickable_ancestor(nodes, node);
    }
    let (field, needle, exact_only) = if let Some(value) = query.strip_prefix("text=") {
        ("text", value, true)
    } else if let Some(value) = query.strip_prefix("desc=") {
        ("content_desc", value, true)
    } else if let Some(value) = query.strip_prefix("id=") {
        ("resource_id", value, true)
    } else {
        ("", query, false)
    };
    if needle.trim().is_empty() {
        return Err(AppError::invalid("Target selector value must not be empty"));
    }
    let mut candidates: Vec<&Value> = nodes
        .iter()
        .filter(|node| matches_node(node, field, needle, true))
        .collect();
    if candidates.is_empty() && !exact_only {
        candidates = nodes
            .iter()
            .filter(|node| matches_node(node, field, needle, false))
            .collect();
    }
    if candidates.is_empty() {
        return Err(
            AppError::new("ELEMENT_NOT_FOUND", format!("Cannot find {query}"))
                .with_suggestion("Take a fresh snapshot or scroll to the target"),
        );
    }
    let visible: Vec<&Value> = candidates
        .iter()
        .copied()
        .filter(|node| valid_bounds(node))
        .collect();
    if !visible.is_empty() {
        candidates = visible;
    }
    candidates.sort_by_key(|node| {
        (
            !node["clickable"].as_bool().unwrap_or(false),
            coord(node, 1),
            coord(node, 0),
        )
    });
    let node = candidates.get(nth - 1).ok_or_else(|| {
        AppError::new(
            "ELEMENT_INDEX_OUT_OF_RANGE",
            format!(
                "Only {} matches for {query}; requested {nth}",
                candidates.len()
            ),
        )
    })?;
    clickable_ancestor(nodes, node)
}

pub fn center(node: &Value) -> Result<Point> {
    let values = node["center"]
        .as_array()
        .ok_or_else(|| AppError::invalid("Node has no center"))?;
    let x = values
        .first()
        .and_then(Value::as_i64)
        .ok_or_else(|| AppError::invalid("Invalid X coordinate"))?;
    let y = values
        .get(1)
        .and_then(Value::as_i64)
        .ok_or_else(|| AppError::invalid("Invalid Y coordinate"))?;
    let x = i32::try_from(x).map_err(|_| AppError::invalid("X coordinate is out of range"))?;
    let y = i32::try_from(y).map_err(|_| AppError::invalid("Y coordinate is out of range"))?;
    if x < 0 || y < 0 {
        return Err(AppError::invalid("Target coordinates must be nonnegative"));
    }
    Ok(Point { x, y })
}

fn split_nth(target: &str) -> (&str, usize) {
    if let Some((query, suffix)) = target.rsplit_once('@')
        && let Ok(nth) = suffix.parse::<usize>()
        && (1..=99).contains(&nth)
    {
        return (query.trim(), nth);
    }
    (target, 1)
}

fn coordinates(value: &str) -> Option<Point> {
    let (x, y) = value.split_once(',')?;
    let x = x.trim().parse::<i32>().ok()?;
    let y = y.trim().parse::<i32>().ok()?;
    (x >= 0 && y >= 0).then_some(Point { x, y })
}

fn matches_node(node: &Value, field: &str, needle: &str, exact: bool) -> bool {
    let needle = needle.trim().to_lowercase();
    let candidate = |key: &str| node[key].as_str().unwrap_or("").trim().to_lowercase();
    if field == "resource_id" {
        let id = candidate(field);
        return id == needle || id.ends_with(&format!("/{needle}"));
    }
    let test = |key: &str| {
        let value = candidate(key);
        if exact {
            value == needle
        } else {
            value.contains(&needle)
        }
    };
    if field.is_empty() {
        test("text") || test("content_desc")
    } else {
        test(field)
    }
}

fn valid_bounds(node: &Value) -> bool {
    let Some(bounds) = node["bounds"].as_array() else {
        return false;
    };
    let value = |index| bounds.get(index).and_then(Value::as_i64).unwrap_or(0);
    value(2) > value(0) && value(3) > value(1)
}

fn coord(node: &Value, index: usize) -> i64 {
    node["bounds"]
        .as_array()
        .and_then(|bounds| bounds.get(index))
        .and_then(Value::as_i64)
        .unwrap_or(0)
}

fn clickable_ancestor(nodes: &[Value], node: &Value) -> Result<Value> {
    let mut current = node;
    for _ in 0..8 {
        if (current["clickable"] == true || current["editable"] == true) && valid_bounds(current) {
            return Ok(current.clone());
        }
        let Some(parent) = current["parent"].as_str() else {
            break;
        };
        let Some(next) = nodes.iter().find(|candidate| candidate["id"] == parent) else {
            break;
        };
        current = next;
    }
    if !valid_bounds(node) && node["id"] != "coord" {
        return Err(AppError::new(
            "ELEMENT_INVISIBLE",
            format!("Node {} has no visible bounds", node["id"]),
        ));
    }
    if node["parent"].is_null() && node["id"] != "coord" {
        let point = center(node)?;
        let closest = nodes
            .iter()
            .filter(|candidate| candidate["id"] != node["id"])
            .filter(|candidate| candidate["clickable"] == true || candidate["editable"] == true)
            .filter(|candidate| valid_bounds(candidate))
            .filter(|candidate| {
                i64::from(point.x) >= coord(candidate, 0)
                    && i64::from(point.x) <= coord(candidate, 2)
                    && i64::from(point.y) >= coord(candidate, 1)
                    && i64::from(point.y) <= coord(candidate, 3)
            })
            .min_by_key(|candidate| {
                (coord(candidate, 2) - coord(candidate, 0))
                    * (coord(candidate, 3) - coord(candidate, 1))
            });
        if let Some(candidate) = closest {
            return Ok(candidate.clone());
        }
    }
    Ok(node.clone())
}

#[cfg(test)]
#[path = "selector_tests.rs"]
mod tests;
