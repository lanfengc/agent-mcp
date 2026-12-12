use super::{fail, finish, workflow, workspace, Operation};
use crate::{commands, connection, DaemonOptions, Flags};
use serde_json::{json, Value};
use std::collections::HashSet;
use std::sync::Mutex;

/// Share one daemon per target across the steps of this invocation. Never
/// hold the bookkeeping lock over a daemon call, including parallel launches.
#[derive(Default)]
struct Sessions {
    parallel: bool,
    started: Mutex<HashSet<String>>,
    relaunched: Mutex<HashSet<String>>,
}

impl Sessions {
    fn send(
        &self,
        session: &str,
        args: &[String],
        flags: &Flags,
        options: &DaemonOptions,
    ) -> Result<Value, String> {
        let _admission = workspace::begin_automation(session).map_err(|error| {
            if error.contains("is handed off") {
                "workspace_handed_off"
            } else {
                "workspace_unavailable"
            }
        })?;
        let mut cmd = commands::parse_batch_command(args, flags).map_err(|e| e.format())?;
        crate::validate_cdp_flags(flags, &cmd)?;
        let first = self.started.lock().unwrap().insert(session.into());
        let restarted = first && crate::ensure_daemon_for(session, options, false)?.restarted;
        if self.parallel {
            if first {
                let probe = json!({"id": commands::gen_id(), "action": "workspace_check"});
                let reply = connection::send_command(probe, session)?;
                if !reply.success || !reply.data.is_some_and(|d| d["independent"] == true) {
                    return Err("workspace_not_isolated".into());
                }
            }
            cmd["workspaceParallel"] = json!(true);
        }
        if flags.default_timeout.is_none() {
            commands::inherit_wait_timeout(
                &mut cmd,
                connection::running_daemon_default_timeout(session),
            );
        }
        crate::attach_input_mode(&mut cmd, flags);
        crate::attach_plugins_to_command(&mut cmd, &flags.plugins);
        let relaunched = self.relaunched.lock().unwrap().contains(session);
        if let Some(wire) = crate::batch_item_settings(flags, &cmd, relaunched).to_wire() {
            cmd["settings"] = wire;
        }
        let mut response = crate::send_command_with_respawn(cmd, session, options)?;
        if restarted {
            crate::mark_restarted_background(&mut response);
        }
        if crate::response_applied_relaunch(&response) {
            self.relaunched.lock().unwrap().insert(session.into());
        }
        if response.code.as_deref() == Some("outcome_unknown") {
            return Err("outcome_unknown".into());
        }
        if !response.success {
            if let Some(code) = response.code {
                return Err(code);
            }
            return Err(response
                .error
                .unwrap_or_else(|| "Browser command failed".into()));
        }
        if let Some(prompt) = crate::confirmation_prompt_from_response(&response) {
            return Err(format!("confirmation_required: {}", prompt.confirmation_id));
        }
        let mut data = response.data.unwrap_or(Value::Null);
        if args[0] == "type" {
            if let Some(fields) = data.as_object_mut() {
                fields.remove("typed");
            }
        }
        if let (Some(warning), Some(fields)) = (response.warning, data.as_object_mut()) {
            fields.insert("warning".into(), json!(warning));
        }
        Ok(data)
    }
}

pub(crate) fn dispatch(operation: Operation, flags: &Flags, options: &DaemonOptions) {
    let sessions = Sessions {
        parallel: matches!(&operation, Operation::Workflow(plan) if plan.get("jobs").is_some()),
        ..Sessions::default()
    };
    let send = |session: &str, args: &[String]| sessions.send(session, args, flags, options);
    let session = &flags.session;
    let (data, error) = match operation {
        Operation::Workflow(plan) => {
            if plan.get("jobs").is_some() && has_shared_target(flags) {
                fail("Parallel jobs need independent browser sessions. Remove shared profile, restore, state, CDP, auto-connect or provider settings.".into(), flags);
            }
            let data =
                workflow::run(&plan, session, send).unwrap_or_else(|error| fail(error, flags));
            let error = (data["success"] != true).then(|| {
                "Workflow stopped. Check each step before retrying completed actions.".into()
            });
            (data, error)
        }
        Operation::Observe(full) => (
            send(session, &snapshot(full)).unwrap_or_else(|error| fail(error, flags)),
            None,
        ),
        Operation::Act(args, full) => fast_act(&args, full, |args| send(session, args))
            .unwrap_or_else(|error| fail(error, flags)),
    };
    finish(flags, Some(data), error);
}

fn has_shared_target(flags: &Flags) -> bool {
    flags
        .args
        .as_deref()
        .is_some_and(|args| args.contains("--user-data-dir"))
        || flags.profile.is_some()
        || flags.state.is_some()
        || flags.restore.is_some()
        || flags.session_name.is_some()
        || flags.provider.is_some()
        || flags.cdp.is_some()
        || flags.auto_connect
}

fn snapshot(full: bool) -> Vec<String> {
    let mut args = vec![
        "snapshot".into(),
        "-i".into(),
        "-c".into(),
        "--delta".into(),
    ];
    if full {
        args.push("--full".into());
    }
    args
}

fn fast_act(
    args: &[String],
    full: bool,
    mut send: impl FnMut(&[String]) -> Result<Value, String>,
) -> Result<(Value, Option<String>), String> {
    let action = send(args)?;
    Ok(match send(&snapshot(full)) {
        Ok(observation) => (json!({"action": action, "observation": observation}), None),
        Err(error) => (
            json!({"action": action, "actionCompleted": true, "observation": null}),
            Some(format!(
                "Action completed. Only retry fast-observe. {error}"
            )),
        ),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn failed_observation_never_replays_action() {
        let mut calls = Vec::new();
        let (data, error) = fast_act(&["click".into(), "@e2".into()], true, |args| {
            calls.push(args.to_vec());
            if args[0] == "click" {
                Ok(json!({"clicked": true}))
            } else {
                Err("page closed".into())
            }
        })
        .unwrap();
        assert_eq!(calls.len(), 2);
        assert_eq!(calls[1], snapshot(true));
        assert_eq!(data["action"]["clicked"], true);
        assert_eq!(data["actionCompleted"], true);
        assert!(error.unwrap().contains("Only retry fast-observe"));
    }

    #[test]
    fn failed_action_skips_observation() {
        let mut count = 0;
        let result = fast_act(&["back".into()], false, |_| {
            count += 1;
            Err("outcome_unknown".into())
        });
        assert_eq!(result.unwrap_err(), "outcome_unknown");
        assert_eq!(count, 1);
    }
}
