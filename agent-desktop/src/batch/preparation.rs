use agent_desktop_core::{
    AdapterError, AppError, DeliverySemantics, ErrorCode, PermissionReport,
    commands::batch::BatchCommand, context::CommandContext,
};
use serde_json::{Value, json};

use crate::cli::Commands;

pub(super) const MAX_BATCH_JSON_BYTES: usize = 1024 * 1024;
pub(crate) const MAX_BATCH_ENTRIES: usize = 64;

pub(super) struct PreparedCommand {
    pub name: String,
    pub command: Commands,
    pub context: CommandContext,
}

type ParsedEntry = (usize, String, Commands, Option<String>);

/// A batch asks the platform for a permission report only when some entry
/// reads one. Input that does not parse asks for it, so the entry error
/// still surfaces from the normal preparation path.
pub(crate) fn any_entry_needs_permission_report(input: &str) -> bool {
    let Ok(items) = agent_desktop_core::commands::batch::parse_commands(input) else {
        return true;
    };
    items.into_iter().any(|item| {
        super::parse_command(item).map_or(true, |command| {
            crate::command_policy::requires_permission_report(&command)
        })
    })
}

/// Parses every entry before platform state or permissions are read.
pub(crate) fn validate_entries(input: &str) -> Result<(), AppError> {
    parse_entries(input).map(|_| ())
}

pub(crate) fn check_entries(
    input: &str,
    check: fn(&Commands) -> Result<(), AppError>,
) -> Result<(), AppError> {
    for (index, name, command, _) in parse_entries(input)? {
        check(&command).map_err(|error| located_error(index, &name, error))?;
    }
    Ok(())
}

pub(super) fn prepare(
    input: &str,
    permission_report: &PermissionReport,
    context: &CommandContext,
) -> Result<Vec<PreparedCommand>, AppError> {
    let parsed = parse_for_context(input, Some(context))?;
    for (index, name, command, _) in &parsed {
        crate::command_policy::preflight(command, permission_report)
            .map_err(|error| located_error(*index, name, error))?;
    }
    parsed
        .into_iter()
        .map(|(index, name, command, session)| {
            let item_context = context
                .for_batch_item(session)
                .map_err(|error| located_error(index, &name, error))?;
            crate::command_policy::preflight_context(&command, &item_context)
                .map_err(|error| located_error(index, &name, error))?;
            Ok(PreparedCommand {
                name,
                command,
                context: item_context,
            })
        })
        .collect()
}

fn parse_entries(input: &str) -> Result<Vec<ParsedEntry>, AppError> {
    parse_for_context(input, None)
}

fn parse_for_context(
    input: &str,
    context: Option<&CommandContext>,
) -> Result<Vec<ParsedEntry>, AppError> {
    let items = parse_items(input)?;
    let mut parsed = Vec::with_capacity(items.len());
    for (index, mut item) in items.into_iter().enumerate() {
        if let Some(context) = context
            && let Some(window_id) = context.target_window()
        {
            super::act_scope::bind_and_check_ref(&mut item, window_id, context)
                .map_err(|error| located_error(index, &item.command, error))?;
        }
        parsed.push(parse_entry(index, item)?);
    }
    Ok(parsed)
}

pub(super) fn parse_items(input: &str) -> Result<Vec<BatchCommand>, AppError> {
    if input.len() > MAX_BATCH_JSON_BYTES {
        return Err(limit_error(
            "Batch JSON exceeds the input limit",
            json!({ "actual_bytes": input.len(), "max_bytes": MAX_BATCH_JSON_BYTES }),
        ));
    }
    let items = agent_desktop_core::commands::batch::parse_commands(input)?;
    if items.len() > MAX_BATCH_ENTRIES {
        return Err(limit_error(
            "Batch contains too many entries",
            json!({ "actual_entries": items.len(), "max_entries": MAX_BATCH_ENTRIES }),
        ));
    }
    Ok(items)
}

fn parse_entry(index: usize, item: BatchCommand) -> Result<ParsedEntry, AppError> {
    let name = item.command.clone();
    let session = item.session.clone();
    if let Some(session) = session.as_deref() {
        agent_desktop_core::context::validate_session_id(session)
            .map_err(|error| located_error(index, &name, error))?;
    }
    let command = super::parse_command(item).map_err(|error| located_error(index, &name, error))?;
    crate::command_policy::validate_args(&command)
        .map_err(|error| located_error(index, &name, error))?;
    Ok((index, name, command, session))
}

pub(super) fn located_error(index: usize, command: &str, error: AppError) -> AppError {
    match error {
        AppError::Adapter(mut source) => {
            let cause_details = source.details.take();
            let mut details = json!({ "batch_index": index, "batch_command": command });
            if let Some(cause_details) = cause_details {
                details["cause_details"] = cause_details;
            }
            source.message = format!(
                "Batch entry {index} ('{command}') failed validation: {}",
                source.message
            );
            source.details = Some(details);
            source.disposition = DeliverySemantics::not_delivered();
            source.into()
        }
        other => AdapterError::new(ErrorCode::Internal, other.to_string())
            .with_details(json!({ "batch_index": index, "batch_command": command }))
            .with_disposition(DeliverySemantics::not_delivered())
            .into(),
    }
}

fn limit_error(message: &str, details: Value) -> AppError {
    AdapterError::new(ErrorCode::InvalidArgs, message)
        .with_suggestion("Split the batch or narrow commands that return large payloads")
        .with_details(details)
        .with_disposition(DeliverySemantics::not_delivered())
        .into()
}
