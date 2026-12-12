use std::fs::{self, File, OpenOptions, TryLockError};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::native::state::{create_private_dir, get_state_dir};
use crate::validation::{is_valid_session_name, sanitize_session_component, session_name_error};

#[derive(Debug, Deserialize, Serialize)]
struct Workspace {
    session: String,
    paused: bool,
}

fn root() -> PathBuf {
    get_state_dir().join("workspaces")
}

/// Mirrors the normal browser profile path, including how the default profile
/// handles names made entirely of separators.
fn session_key(session: &str) -> Result<String, String> {
    if !is_valid_session_name(session) {
        return Err(session_name_error(session));
    }
    let key = sanitize_session_component(session);
    Ok(if key.is_empty() {
        "default".into()
    } else {
        key
    })
}

fn validate_new_session(key: &str) -> Result<(), String> {
    let device_number = |prefix| {
        key.strip_prefix(prefix).is_some_and(|suffix| {
            matches!(
                suffix,
                "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³"
            )
        })
    };
    if !is_valid_session_name(key)
        || matches!(key, "con" | "prn" | "aux" | "nul")
        || device_number("com")
        || device_number("lpt")
    {
        return Err(format!(
            "Workspace name '{key}' cannot be used as a Windows session name"
        ));
    }
    Ok(())
}

fn entry_path(root: &Path, key: &str) -> PathBuf {
    root.join(format!("workspace-{key}.json"))
}

fn read_entry(path: &Path) -> Result<Option<Workspace>, String> {
    match fs::read(path) {
        Ok(bytes) => {
            let entry: Workspace = serde_json::from_slice(&bytes)
                .map_err(|error| format!("Invalid workspace record {}: {error}", path.display()))?;
            let key = session_key(&entry.session)?;
            validate_new_session(&key)?;
            if path.file_name() != entry_path(Path::new(""), &key).file_name() {
                return Err("Workspace record does not match its session".into());
            }
            Ok(Some(entry))
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(format!(
            "Cannot read workspace record {}: {error}",
            path.display()
        )),
    }
}

fn write_entry(path: &Path, entry: &Workspace) -> Result<(), String> {
    let data = serde_json::to_vec(entry).map_err(|error| error.to_string())?;
    let temp = path.with_extension(format!("{}.tmp", uuid::Uuid::new_v4()));
    let result = (|| -> io::Result<()> {
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temp)?;
        file.write_all(&data)?;
        file.sync_all()?;
        drop(file);
        fs::rename(&temp, path)
    })();
    if result.is_err() {
        let _ = fs::remove_file(&temp);
    }
    result.map_err(|error| format!("Cannot save workspace record {}: {error}", path.display()))
}

fn open_lock(root: &Path, key: &str) -> Result<File, String> {
    create_private_dir(root).map_err(|error| {
        format!(
            "Cannot create workspace directory {}: {error}",
            root.display()
        )
    })?;
    OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(root.join(format!("workspace-{key}.lock")))
        .map_err(|error| format!("Cannot open workspace lock for '{key}': {error}"))
}

fn paused_error(session: &str) -> String {
    format!("Workspace '{session}' is handed off. Resume the workspace before running automation.")
}

fn ensure_entry_automation(root: &Path, key: &str) -> Result<(), String> {
    if let Some(entry) = read_entry(&entry_path(root, key))? {
        if entry.paused {
            return Err(paused_error(&entry.session));
        }
    }
    Ok(())
}

pub(crate) fn ensure_automation(session: &str) -> Result<(), String> {
    ensure_entry_automation(&root(), &session_key(session)?)
}

/// Holds the shared admission lock until browser work completes. Handoff
/// takes the exclusive lock and cannot acknowledge a pause before work drains.
pub(crate) fn begin_automation(session: &str) -> Result<File, String> {
    begin_at(&root(), session)
}

fn begin_at(root: &Path, session: &str) -> Result<File, String> {
    let key = session_key(session)?;
    let lock = open_lock(root, &key)?;
    lock.try_lock_shared().map_err(|error| match error {
        TryLockError::WouldBlock => {
            format!("Workspace '{key}' is changing state. Retry the command.")
        }
        TryLockError::Error(error) => format!("Cannot lock workspace '{key}': {error}"),
    })?;
    ensure_entry_automation(root, &key)?;
    Ok(lock)
}

pub(crate) fn registered_session(session: &str) -> Result<Option<String>, String> {
    Ok(read_entry(&entry_path(&root(), &session_key(session)?))?.map(|entry| entry.session))
}

pub(crate) fn registered(session: &str) -> Result<bool, String> {
    Ok(registered_session(session)?.is_some())
}

fn list(root: &Path) -> Result<Value, String> {
    let files = match fs::read_dir(root) {
        Ok(files) => files,
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            return Ok(json!({"workspaces": []}));
        }
        Err(error) => return Err(format!("Cannot list workspaces: {error}")),
    };
    let mut workspaces = Vec::new();
    for file in files {
        let file = file.map_err(|error| format!("Cannot list workspaces: {error}"))?;
        let name = file.file_name();
        let name = name.to_string_lossy();
        if name.starts_with("workspace-") && name.ends_with(".json") {
            if let Some(entry) = read_entry(&file.path())? {
                workspaces.push(entry);
            }
        }
    }
    workspaces.sort_by(|a, b| a.session.cmp(&b.session));
    Ok(json!({"workspaces": workspaces}))
}

pub(crate) fn manage(session: &str, op: &str) -> Result<Value, String> {
    if op == "create" && !registered(session)? {
        let key = session_key(session)?;
        for active in crate::connection::walk_daemons().sessions {
            if !active.name.eq_ignore_ascii_case(session)
                && session_key(&active.name).is_ok_and(|name| name == key)
            {
                return Err(format!(
                    "Profile already in use. Register session '{}' instead.",
                    active.name
                ));
            }
        }
    }
    manage_at(&root(), session, op)
}

pub(crate) fn independent(settings: &crate::session_settings::Running) -> bool {
    let options = settings.launch_options();
    matches!(
        settings.connection(),
        crate::session_settings::Connection::Local
    ) && options.profile.is_none()
        && options.storage_state.is_none()
        && settings.restore().key.is_none()
        && !options
            .args
            .iter()
            .any(|a| a.starts_with("--user-data-dir"))
}

fn manage_at(root: &Path, session: &str, op: &str) -> Result<Value, String> {
    if op == "list" {
        return list(root);
    }
    let key = session_key(session)?;
    let path = entry_path(root, &key);
    if op == "switch" {
        return require_entry(&path, &key).map(|entry| json!(entry));
    }
    if !matches!(op, "create" | "handoff" | "resume" | "forget") {
        return Err(format!("Unknown workspace operation '{op}'"));
    }
    let lock = open_lock(root, &key)?;
    lock.lock()
        .map_err(|error| format!("Cannot lock workspace '{key}': {error}"))?;
    if op == "create" {
        if let Some(entry) = read_entry(&path)? {
            return Ok(json!(entry));
        }
        validate_new_session(&key)?;
        if sanitize_session_component(session).is_empty() {
            return Err("A workspace name must contain a letter or number".into());
        }
        let entry = Workspace {
            session: session.to_string(),
            paused: false,
        };
        write_entry(&path, &entry)?;
        return Ok(json!(entry));
    }
    if op == "forget" {
        let Some(entry) = read_entry(&path)? else {
            return Ok(json!({"session": key, "paused": false, "forgotten": false}));
        };
        if entry.paused {
            return Err(paused_error(&entry.session));
        }
        fs::remove_file(&path)
            .map_err(|error| format!("Cannot remove workspace '{}': {error}", entry.session))?;
        return Ok(json!({"session": entry.session, "paused": false, "forgotten": true}));
    }
    let mut entry = require_entry(&path, &key)?;
    let paused = op == "handoff";
    if paused != entry.paused {
        entry.paused = paused;
        write_entry(&path, &entry)?;
    }
    Ok(json!(entry))
}

fn require_entry(path: &Path, key: &str) -> Result<Workspace, String> {
    read_entry(path)?
        .ok_or_else(|| format!("Workspace '{key}' is not registered. Create it first."))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn manages_workspace_state_by_profile_identity() {
        let scratch = tempfile::tempdir().unwrap();
        let root = scratch.path();
        assert!(manage_at(root, "Work_--A", "handoff").is_err());
        assert_eq!(
            manage_at(root, "Work_--A", "create").unwrap(),
            json!({"session": "Work_--A", "paused": false})
        );
        assert_eq!(
            manage_at(root, "_WORK_A-", "switch").unwrap()["session"],
            "Work_--A"
        );
        assert_eq!(
            manage_at(root, "WORK_A", "handoff").unwrap()["paused"],
            true
        );
        assert_eq!(manage_at(root, "work_a", "create").unwrap()["paused"], true);
        assert!(begin_at(root, "Work_-A").is_err());
        assert!(manage_at(root, "work_a", "forget").is_err());
        assert_eq!(
            manage_at(root, "work_a", "list").unwrap()["workspaces"]
                .as_array()
                .unwrap()
                .len(),
            1
        );
        assert_eq!(
            manage_at(root, "WORK_a", "resume").unwrap()["paused"],
            false
        );
        drop(begin_at(root, "work_a").unwrap());
        assert_eq!(
            manage_at(root, "work_a", "forget").unwrap()["forgotten"],
            true
        );
        assert_eq!(
            manage_at(root, "work_a", "forget").unwrap()["forgotten"],
            false
        );
        assert_eq!(
            manage_at(root, "work_a", "list").unwrap()["workspaces"],
            json!([])
        );
    }

    #[test]
    fn rejects_mismatched_workspace_records() {
        let scratch = tempfile::tempdir().unwrap();
        let root = scratch.path();
        assert!(manage_at(root, "___", "create").is_err());
        fs::write(
            entry_path(root, "first"),
            br#"{"session":"second","paused":false}"#,
        )
        .unwrap();
        assert!(manage_at(root, "first", "switch").is_err());
        assert!(begin_at(root, "first").is_err());
    }

    #[test]
    fn parallel_jobs_reject_running_shared_targets() {
        use crate::session_settings::{Key, Running};
        for key in [Key::Cdp, Key::Profile, Key::StorageState, Key::Provider] {
            let mut running = Running::defaults();
            assert!(independent(&running));
            running.set(key, json!("shared"));
            assert!(!independent(&running));
        }
    }

    #[test]
    fn handoff_uses_the_same_lock_as_an_admitted_command() {
        let scratch = tempfile::tempdir().unwrap();
        let root = scratch.path();
        manage_at(root, "demo", "create").unwrap();
        let command = begin_at(root, "DEMO").unwrap();
        let writer = open_lock(root, "demo").unwrap();
        assert!(matches!(writer.try_lock(), Err(TryLockError::WouldBlock)));
        drop(command);
        assert!(writer.try_lock().is_ok());
        drop(writer);
        manage_at(root, "demo", "handoff").unwrap();
        assert!(begin_at(root, "demo").is_err());
        assert!(begin_at(root, "other").is_ok());
    }
}
