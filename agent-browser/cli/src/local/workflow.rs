use std::collections::HashSet;

use serde_json::{json, Value};

use crate::validation::{is_valid_session_name, sanitize_session_component};

#[path = "workflow/command.rs"]
mod command;

pub(crate) use command::validate_command;

const MAX_NESTING: usize = 8;
const MAX_REPEAT: u64 = 20;
const MAX_COMMANDS: usize = 200;
const MAX_NODES: usize = 400;
const MAX_ARGUMENT_BYTES: usize = 64 * 1024;

enum Step<'a> {
    Command(Vec<String>),
    Repeat {
        count: u64,
        steps: Vec<Step<'a>>,
    },
    Condition {
        pointer: &'a str,
        equals: &'a Value,
        then_steps: Vec<Step<'a>>,
        else_steps: Vec<Step<'a>>,
    },
}

struct Job<'a> {
    session: String,
    path: String,
    steps: Vec<Step<'a>>,
}

enum Plan<'a> {
    Single(Job<'a>),
    Parallel(Vec<Job<'a>>),
}

type SendCommand<'a> = dyn Fn(&str, &[String]) -> Result<Value, String> + Sync + 'a;

pub(crate) fn run(
    plan: &Value,
    session: &str,
    send: impl Fn(&str, &[String]) -> Result<Value, String> + Sync,
) -> Result<Value, String> {
    let plan = parse(plan, session)?;
    match plan {
        Plan::Single(mut job) => {
            if let Some(registered) = super::workspace::registered_session(&job.session)? {
                job.session = registered;
            }
            super::workspace::ensure_automation(&job.session)?;
            Ok(run_job(job, &send))
        }
        Plan::Parallel(mut jobs) => {
            for job in &mut jobs {
                job.session = super::workspace::registered_session(&job.session)?
                    .ok_or_else(|| invalid(&job.path, "Workspace is not registered"))?;
                super::workspace::ensure_automation(&job.session)?;
            }
            validate_distinct(&jobs)?;
            Ok(run_parallel(jobs, &send))
        }
    }
}

fn parse<'a>(plan: &'a Value, session: &str) -> Result<Plan<'a>, String> {
    let mut budget = ValidationBudget {
        flags: crate::flags::try_parse_flags(&[])
            .map_err(|_| "Cannot read browser command configuration".to_string())?,
        static_nodes: 0,
        argument_bytes: 0,
    };
    let mut cost = Cost::default();
    let plan = if matches_keys(plan, &["steps"], 1) {
        if !is_valid_session_name(session) {
            return Err(invalid("/", "Invalid workspace session name"));
        }
        let job = parse_job(
            &plan["steps"],
            session,
            "/steps".into(),
            &mut budget,
            &mut cost,
        )?;
        Plan::Single(job)
    } else if matches_keys(plan, &["jobs"], 1) {
        let jobs = plan["jobs"]
            .as_array()
            .filter(|jobs| (2..=4).contains(&jobs.len()))
            .ok_or_else(|| invalid("/jobs", "Expected two to four workspace jobs"))?;
        let mut parsed = Vec::with_capacity(jobs.len());
        for (index, job) in jobs.iter().enumerate() {
            let path = format!("/jobs/{index}");
            if !matches_keys(job, &["session", "steps"], 2) {
                return Err(invalid(&path, "Expected session and steps"));
            }
            let session = job["session"]
                .as_str()
                .filter(|session| is_valid_session_name(session))
                .ok_or_else(|| invalid(&path, "Invalid workspace session name"))?;
            parsed.push(parse_job(
                &job["steps"],
                session,
                format!("{path}/steps"),
                &mut budget,
                &mut cost,
            )?);
        }
        validate_distinct(&parsed)?;
        Plan::Parallel(parsed)
    } else {
        return Err(invalid("/", "Expected exactly one of steps or jobs"));
    };
    Ok(plan)
}

fn parse_job<'a>(
    raw: &'a Value,
    session: &str,
    path: String,
    budget: &mut ValidationBudget,
    cost: &mut Cost,
) -> Result<Job<'a>, String> {
    let (steps, step_cost) = parse_steps(raw, &path, 1, budget)?;
    if steps.is_empty() {
        return Err(invalid(&path, "Expected at least one step"));
    }
    *cost = cost.add(step_cost, &path)?;
    Ok(Job {
        session: session.to_string(),
        path,
        steps,
    })
}

fn validate_distinct(jobs: &[Job<'_>]) -> Result<(), String> {
    let mut identities = HashSet::new();
    for job in jobs {
        let normalized = sanitize_session_component(&job.session);
        let component = if normalized.is_empty() {
            "default"
        } else {
            &normalized
        };
        // Uppercase also catches lowercase variants that share a Windows path.
        if !identities.insert(component.to_uppercase()) {
            return Err(invalid(
                &job.path,
                "Parallel jobs must use distinct workspace paths",
            ));
        }
    }
    Ok(())
}

struct ValidationBudget {
    flags: crate::flags::Flags,
    static_nodes: usize,
    argument_bytes: usize,
}

#[derive(Clone, Copy, Default)]
struct Cost {
    commands: usize,
    nodes: usize,
}

impl Cost {
    fn add(self, other: Self, path: &str) -> Result<Self, String> {
        Self {
            commands: self.commands + other.commands,
            nodes: self.nodes + other.nodes,
        }
        .checked(path)
    }

    fn checked(self, path: &str) -> Result<Self, String> {
        if self.commands > MAX_COMMANDS || self.nodes > MAX_NODES {
            Err(invalid(path, "Expanded workflow exceeds its step budget"))
        } else {
            Ok(self)
        }
    }
}

fn parse_steps<'a>(
    raw: &'a Value,
    path: &str,
    depth: usize,
    budget: &mut ValidationBudget,
) -> Result<(Vec<Step<'a>>, Cost), String> {
    if depth > MAX_NESTING {
        return Err(invalid(path, "Workflow nesting exceeds eight levels"));
    }
    let steps = raw
        .as_array()
        .ok_or_else(|| invalid(path, "Expected a step array"))?;
    let mut cost = Cost::default();
    let mut parsed = Vec::new();
    for (index, step) in steps.iter().enumerate() {
        let path = format!("{path}/{index}");
        budget.static_nodes += 1;
        if budget.static_nodes > MAX_NODES {
            return Err(invalid(
                &path,
                "Workflow contains too many step definitions",
            ));
        }
        let (step, step_cost) = parse_step(step, &path, depth, budget)?;
        cost = cost.add(step_cost, &path)?;
        parsed.push(step);
    }
    Ok((parsed, cost))
}

fn parse_step<'a>(
    step: &'a Value,
    path: &str,
    depth: usize,
    budget: &mut ValidationBudget,
) -> Result<(Step<'a>, Cost), String> {
    if matches_keys(step, &["command"], 1) {
        let args = command::parse_argv(&step["command"]).map_err(|error| invalid(path, error))?;
        budget.argument_bytes += args.iter().map(String::len).sum::<usize>();
        if budget.argument_bytes > MAX_ARGUMENT_BYTES {
            return Err(invalid(path, "Workflow command arguments exceed 64 KiB"));
        }
        command::validate_with_flags(&args, &budget.flags)
            .map_err(|error| invalid(path, &error))?;
        Ok((
            Step::Command(args),
            Cost {
                commands: 1,
                nodes: 1,
            },
        ))
    } else if matches_keys(step, &["repeat", "steps"], 2) {
        let count = step["repeat"]
            .as_u64()
            .filter(|count| (1..=MAX_REPEAT).contains(count))
            .ok_or_else(|| invalid(path, "Repeat count must be an integer from 1 to 20"))?;
        let (steps, body) =
            parse_steps(&step["steps"], &format!("{path}/steps"), depth + 1, budget)?;
        if steps.is_empty() {
            return Err(invalid(path, "Repeat requires at least one step"));
        }
        let cost = Cost {
            commands: body.commands * count as usize,
            nodes: 1 + body.nodes * count as usize,
        }
        .checked(path)?;
        Ok((Step::Repeat { count, steps }, cost))
    } else if matches_keys(step, &["if", "then", "else"], 2) && step.get("then").is_some() {
        parse_condition(step, path, depth, budget)
    } else {
        Err(invalid(
            path,
            "Expected a command, repeat, or if step with only its defined fields",
        ))
    }
}

fn parse_condition<'a>(
    step: &'a Value,
    path: &str,
    depth: usize,
    budget: &mut ValidationBudget,
) -> Result<(Step<'a>, Cost), String> {
    let condition = &step["if"];
    if !matches_keys(condition, &["pointer", "equals"], 2) {
        return Err(invalid(path, "Condition requires pointer and equals"));
    }
    let pointer = condition["pointer"]
        .as_str()
        .filter(|pointer| is_json_pointer(pointer))
        .ok_or_else(|| invalid(path, "Condition pointer must be a valid JSON Pointer"))?;
    let (then_steps, then_cost) =
        parse_steps(&step["then"], &format!("{path}/then"), depth + 1, budget)?;
    let (else_steps, else_cost) = if let Some(otherwise) = step.get("else") {
        parse_steps(otherwise, &format!("{path}/else"), depth + 1, budget)?
    } else {
        (Vec::new(), Cost::default())
    };
    let cost = Cost {
        commands: then_cost.commands.max(else_cost.commands),
        nodes: 1 + then_cost.nodes.max(else_cost.nodes),
    }
    .checked(path)?;
    Ok((
        Step::Condition {
            pointer,
            equals: &condition["equals"],
            then_steps,
            else_steps,
        },
        cost,
    ))
}

fn matches_keys(value: &Value, keys: &[&str], min: usize) -> bool {
    value.as_object().is_some_and(|object| {
        object.len() >= min && object.keys().all(|key| keys.contains(&key.as_str()))
    })
}

fn invalid(path: &str, error: &str) -> String {
    format!("{path}: {error}")
}

fn is_json_pointer(value: &str) -> bool {
    if value.is_empty() {
        return true;
    }
    if value.len() > 1024 || !value.starts_with('/') {
        return false;
    }
    let mut bytes = value.bytes();
    while let Some(byte) = bytes.next() {
        if byte == b'~' && !matches!(bytes.next(), Some(b'0' | b'1')) {
            return false;
        }
    }
    true
}

fn run_parallel(jobs: Vec<Job<'_>>, send: &SendCommand<'_>) -> Value {
    let jobs = std::thread::scope(|scope| {
        let workers = jobs
            .into_iter()
            .map(|job| {
                let session = job.session.clone();
                let path = job.path.clone();
                let worker = scope.spawn(move || run_job(job, send));
                (session, path, worker)
            })
            .collect::<Vec<_>>();
        workers
            .into_iter()
            .map(|(session, path, worker)| {
                worker.join().unwrap_or_else(|_| {
                    json!({
                        "session": session,
                        "success": false,
                        "steps": [],
                        "failure": {"path": path, "code": "worker_failed", "attempted": null}
                    })
                })
            })
            .collect::<Vec<_>>()
    });
    json!({"success": jobs.iter().all(|job| job["success"] == true), "jobs": jobs})
}

fn run_job(job: Job<'_>, send: &SendCommand<'_>) -> Value {
    let mut task = Execution {
        session: &job.session,
        send,
        last: None,
        results: Vec::new(),
        iterations: Vec::new(),
    };
    let failure = task.steps(&job.steps, &job.path).err();
    let mut result = json!({
        "session": job.session,
        "success": failure.is_none(),
        "steps": task.results,
    });
    if let Some(failure) = failure {
        result["failure"] = failure;
    }
    result
}

struct Execution<'a> {
    session: &'a str,
    send: &'a SendCommand<'a>,
    last: Option<usize>,
    results: Vec<Value>,
    iterations: Vec<u64>,
}

impl Execution<'_> {
    fn steps(&mut self, steps: &[Step<'_>], path: &str) -> Result<(), Value> {
        for (index, step) in steps.iter().enumerate() {
            self.step(step, &format!("{path}/{index}"))?;
        }
        Ok(())
    }

    fn step(&mut self, step: &Step<'_>, path: &str) -> Result<(), Value> {
        match step {
            Step::Command(args) => self.command(args, path),
            Step::Repeat { count, steps } => {
                let body = format!("{path}/steps");
                for iteration in 1..=*count {
                    self.iterations.push(iteration);
                    let outcome = self.steps(steps, &body);
                    self.iterations.pop();
                    outcome?;
                }
                Ok(())
            }
            Step::Condition {
                pointer,
                equals,
                then_steps,
                else_steps,
            } => {
                let Some(observed) = self
                    .last
                    .and_then(|index| self.results[index]["data"].pointer(pointer))
                else {
                    let failure = self.failure(path, "condition_value_missing", false);
                    self.results.push(failure.clone());
                    return Err(failure);
                };
                let (branch, steps) = if observed == *equals {
                    ("then", then_steps)
                } else {
                    ("else", else_steps)
                };
                self.steps(steps, &format!("{path}/{branch}"))
            }
        }
    }

    fn command(&mut self, args: &[String], path: &str) -> Result<(), Value> {
        match (self.send)(self.session, args) {
            Ok(data) => {
                self.last = Some(self.results.len());
                self.results.push(json!({
                    "path": path, "iterations": self.iterations, "command": args[0],
                    "success": true, "attempted": true, "data": data,
                }));
                Ok(())
            }
            Err(error) => {
                let code = command::failure_code(&error);
                let attempted = !matches!(
                    code,
                    "workspace_handed_off"
                        | "workspace_unavailable"
                        | "workspace_not_isolated"
                        | "confirmation_required"
                );
                let mut failure = self.failure(path, code, attempted);
                failure["command"] = json!(args[0]);
                if let Some(id) = command::confirmation_id(&error) {
                    failure["confirmation_id"] = json!(id);
                }
                self.results.push(failure.clone());
                Err(failure)
            }
        }
    }

    fn failure(&self, path: &str, code: &str, attempted: bool) -> Value {
        json!({
            "path": path, "iterations": self.iterations,
            "success": false, "code": code, "attempted": attempted,
        })
    }
}

#[cfg(test)]
#[path = "workflow/tests.rs"]
mod tests;
