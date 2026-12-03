use super::{AppError, Duration, Result, Value, contains, json};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

pub(super) struct Plan {
    pub name: String,
    pub on_failure: String,
    pub steps: Vec<Step>,
}

impl Plan {
    pub fn parse(raw: &str) -> Result<Self> {
        let data: Value = serde_json::from_str(raw.trim_start_matches('\u{feff}'))
            .map_err(|e| AppError::new("FLOW_INVALID_JSON", e.to_string()))?;
        let on_failure = data
            .get("on_failure")
            .map(|v| string(v, "on_failure"))
            .transpose()?
            .unwrap_or("stop");
        if !matches!(on_failure, "stop" | "continue") {
            return Err(AppError::invalid("on_failure must be stop or continue"));
        }
        Ok(Self {
            name: data["name"].as_str().unwrap_or("未命名流程").into(),
            on_failure: on_failure.into(),
            steps: sequence(&data["steps"], 0)?,
        })
    }
}

pub(super) enum Step {
    Atomic(&'static str, Action),
    Repeat(u64, Vec<Self>),
    If(String, Vec<Self>, Vec<Self>),
    While(String, u64, Vec<Self>),
}

impl Step {
    pub fn check_selectors(&self) -> Result<()> {
        match self {
            Self::Atomic(_, Action::Tool(_, args)) => crate::upstream::check_selector_args(args),
            Self::Atomic(..) => Ok(()),
            Self::Repeat(_, body) | Self::While(_, _, body) => {
                body.iter().try_for_each(Self::check_selectors)
            }
            Self::If(_, yes, no) => yes.iter().chain(no).try_for_each(Self::check_selectors),
        }
    }

    pub fn name(&self) -> &'static str {
        match self {
            Self::Atomic(name, _) => name,
            Self::Repeat(..) => "repeat",
            Self::If(..) => "if",
            Self::While(..) => "while",
        }
    }

    pub fn changes_device(&self) -> bool {
        match self {
            Self::Atomic(_, Action::Tool(..)) => true,
            Self::Atomic(..) => false,
            Self::Repeat(_, body) | Self::While(_, _, body) => {
                body.iter().any(Self::changes_device)
            }
            Self::If(_, yes, no) => yes.iter().chain(no).any(Self::changes_device),
        }
    }
}

pub(super) enum Action {
    Tool(&'static str, Value),
    Wait(Duration),
    Screenshot(PathBuf),
    Snapshot,
    Assert(Conditions),
}

fn sequence(value: &Value, depth: usize) -> Result<Vec<Step>> {
    if depth > 5 {
        return Err(AppError::invalid("Flow nesting exceeds five levels"));
    }
    let array = value
        .as_array()
        .ok_or_else(|| AppError::invalid("Expected an array of flow steps"))?;
    array
        .iter()
        .enumerate()
        .map(|(index, step)| {
            parse_step(step, depth)
                .map_err(|e| AppError::new(e.code, format!("Step {}: {}", index + 1, e.message)))
        })
        .collect()
}

fn parse_step(step: &Value, depth: usize) -> Result<Step> {
    let (name, v) = step
        .as_object()
        .filter(|s| s.len() == 1)
        .and_then(|s| s.iter().next())
        .ok_or_else(|| AppError::invalid("Each step needs exactly one action"))?;
    let body = |key: &str| sequence(&v[key], depth + 1);
    let branch = |key: &str| {
        v.get(key)
            .map(|s| sequence(s, depth + 1))
            .transpose()
            .map(Option::unwrap_or_default)
    };
    let text = |key: &str| string(v, key);
    let (name, action) = match name.as_str() {
        "launch" => (
            "launch",
            Action::Tool("android_launch", json!({"package": text("package")?})),
        ),
        "tap" => (
            "tap",
            Action::Tool("android_tap", json!({"target": text("target")?})),
        ),
        "key" => (
            "key",
            Action::Tool("android_key", json!({"name": text("name")?})),
        ),
        "swipe" => (
            "swipe",
            Action::Tool("android_swipe", json!({"direction": text("direction")?})),
        ),
        "scroll_to" => (
            "scroll_to",
            Action::Tool("android_scroll_to", json!({"target": text("target")?})),
        ),
        "input" => {
            let args = if v.is_string() {
                json!({"text": text("text")?})
            } else {
                v.clone()
            };
            let input: FlowInput =
                serde_json::from_value(args).map_err(|e| AppError::invalid(e.to_string()))?;
            if input.text.is_empty() {
                return Err(AppError::invalid("input requires text"));
            }
            ("input", Action::Tool("android_input", json!(input)))
        }
        "wait" => {
            let seconds = v
                .as_f64()
                .or_else(|| v.as_str()?.parse().ok())
                .unwrap_or(-1.0);
            let duration = Duration::try_from_secs_f64(seconds).map_err(|_| {
                AppError::invalid("wait requires a finite nonnegative duration in seconds")
            })?;
            ("wait", Action::Wait(duration))
        }
        "screenshot" => (
            "screenshot",
            Action::Screenshot(text("screenshot path")?.into()),
        ),
        "snapshot" => ("snapshot", Action::Snapshot),
        "assert" => ("assert", Action::Assert(Conditions::parse(v)?)),
        "repeat" => return Ok(Step::Repeat(count(v, "times", 1)?, body("steps")?)),
        "if" => {
            return Ok(Step::If(
                string(&v["text"], "text")?.into(),
                branch("then")?,
                branch("else")?,
            ));
        }
        "while" => {
            return Ok(Step::While(
                string(&v["text"], "text")?.into(),
                count(v, "max", 10)?,
                body("steps")?,
            ));
        }
        name => {
            return Err(AppError::new(
                "FLOW_UNKNOWN_STEP",
                format!("Unknown action {name}"),
            ));
        }
    };
    Ok(Step::Atomic(name, action))
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct FlowInput {
    text: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    target: Option<String>,
    #[serde(default)]
    clear: bool,
}

fn string<'a>(value: &'a Value, name: &str) -> Result<&'a str> {
    value
        .as_str()
        .filter(|text| !text.is_empty())
        .ok_or_else(|| AppError::invalid(format!("{name} must be a nonempty string")))
}

fn count(object: &Value, key: &str, default: u64) -> Result<u64> {
    object
        .get(key)
        .map(|v| {
            v.as_u64()
                .ok_or_else(|| AppError::invalid(format!("{key} must be an unsigned integer")))
        })
        .transpose()
        .map(|n| n.unwrap_or(default).max(1))
}

#[derive(Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Conditions {
    text: Option<Texts>,
    package: Option<String>,
    node_count_min: Option<u64>,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Texts {
    One(String),
    Many(Vec<String>),
}

impl Conditions {
    fn parse(v: &Value) -> Result<Self> {
        let conditions = if v.is_object() {
            v.clone()
        } else {
            json!({"text": v})
        };
        if conditions.as_object().is_none_or(|obj| obj.is_empty()) {
            return Err(AppError::invalid("assert needs a condition"));
        }
        serde_json::from_value(conditions).map_err(|e| AppError::invalid(e.to_string()))
    }

    pub fn check(&self, snapshot: &Value) -> Result<Value> {
        let texts = match &self.text {
            Some(Texts::One(text)) => std::slice::from_ref(text),
            Some(Texts::Many(texts)) => texts.as_slice(),
            None => &[],
        };
        let mut checked = Vec::new();
        for text in texts {
            if !contains(snapshot, text) {
                return Err(AppError::new(
                    "ASSERT_FAILED",
                    format!("Text not present: {text}"),
                ));
            }
        }
        if self.text.is_some() {
            checked.push("text");
        }
        if let Some(package) = &self.package {
            if snapshot["package"].as_str() != Some(package) {
                return Err(AppError::new(
                    "ASSERT_FAILED",
                    format!("Expected {package}, found {}", snapshot["package"]),
                ));
            }
            checked.push("package");
        }
        if let Some(min) = self.node_count_min {
            if snapshot["node_count"].as_u64().unwrap_or(0) < min {
                return Err(AppError::new(
                    "ASSERT_FAILED",
                    format!("Expected at least {min} nodes"),
                ));
            }
            checked.push("node_count_min");
        }
        Ok(json!({"action":"assert", "passed":true, "checked":checked}))
    }
}
