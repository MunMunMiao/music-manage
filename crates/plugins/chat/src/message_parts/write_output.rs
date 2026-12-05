//! Parsing and localized summaries of write-tool outputs.

use super::*;

#[cfg_attr(
    not(feature = "test-support"),
    expect(unreachable_pub, reason = "Exposed to chat integration tests")
)]
/// Read `batchId` and optional `updatedTrackIds` from tool output.
pub fn parse_batch_write_output(output: &Value) -> Option<BatchWriteOutput> {
    let value = coerce_object(output)?;
    let batch_id = value
        .get("batchId")
        .or_else(|| value.get("batch_id"))
        .and_then(Value::as_i64)?;
    if batch_id <= 0 {
        return None;
    }
    let updated_track_ids = value
        .get("updatedTrackIds")
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(Value::as_i64)
                .filter(|id| *id > 0)
                .collect()
        })
        .unwrap_or_default();
    Some(BatchWriteOutput {
        batch_id,
        updated_track_ids,
    })
}

#[cfg_attr(
    not(feature = "test-support"),
    expect(unreachable_pub, reason = "Exposed to chat integration tests")
)]
/// Summaries for `transcode_tracks`, `import_paths`, and `remove_from_worklist`.
pub fn format_structured_write_summary(
    locale: Locale,
    tool_name: &str,
    args_raw: &str,
    output: &Value,
) -> Option<StructuredWriteDetails> {
    let value = coerce_object(output)?;
    match tool_name {
        rv_ai::tool_name::TRANSCODE_TRACKS => format_transcode(locale, args_raw, &value),
        rv_ai::tool_name::IMPORT_PATHS => format_import(locale, &value),
        rv_ai::tool_name::REMOVE_FROM_WORKLIST => format_remove(locale, &value),
        _ => None,
    }
}

fn format_transcode(
    locale: Locale,
    args_raw: &str,
    value: &Value,
) -> Option<StructuredWriteDetails> {
    let completed = non_negative(value.get("completed"))?;
    let failed = non_negative(value.get("failed"))?;
    let outcomes = value.get("outcomes").and_then(Value::as_array);
    let mut outputs = Vec::new();
    let mut errors = Vec::new();
    if let Some(outcomes) = outcomes {
        for item in outcomes {
            if let Some(path) = item.get("outputPath").and_then(Value::as_str) {
                let trimmed = path.trim();
                if !trimmed.is_empty() {
                    outputs.push(trimmed.to_owned());
                }
            }
            if let Some(message) = item.get("errorMessage").and_then(Value::as_str) {
                let trimmed = message.trim();
                if !trimmed.is_empty() {
                    errors.push(trimmed.to_owned());
                }
            }
        }
    }
    let args = parse_json_object(args_raw);
    let explicit_dir = args.as_ref().and_then(|object| {
        object
            .get("destDir")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(str::to_owned)
    });
    let output_dir =
        explicit_dir.or_else(|| outputs.first().and_then(|path| parent_directory(path)));
    Some(StructuredWriteDetails {
        summary: t_args(
            locale,
            "agent.write.transcodeSummary",
            &[
                ("succeeded", &completed.to_string()),
                ("failed", &failed.to_string()),
            ],
        ),
        output_dir,
        outputs,
        errors,
    })
}

fn format_import(locale: Locale, value: &Value) -> Option<StructuredWriteDetails> {
    let added = non_negative(value.get("added"))?;
    let updated = non_negative(value.get("updated"))?;
    let skipped = non_negative(value.get("skipped"))?;
    let failed = non_negative(value.get("failed"))?;
    let mut errors = Vec::new();
    if let Some(failures) = value.get("failures").and_then(Value::as_array) {
        for item in failures {
            let path = item.get("path").and_then(Value::as_str).unwrap_or("");
            let message = item.get("message").and_then(Value::as_str).unwrap_or("");
            if !path.is_empty() || !message.is_empty() {
                errors.push(format!("{path}: {message}"));
            }
        }
    }
    Some(StructuredWriteDetails {
        summary: t_args(
            locale,
            "agent.write.importSummary",
            &[
                ("added", &added.to_string()),
                ("updated", &updated.to_string()),
                ("skipped", &skipped.to_string()),
                ("failed", &failed.to_string()),
            ],
        ),
        output_dir: None,
        outputs: Vec::new(),
        errors,
    })
}

fn format_remove(locale: Locale, value: &Value) -> Option<StructuredWriteDetails> {
    let count = non_negative(value.get("count"))?;
    let summary = if count == 1 {
        t(locale, "agent.write.removeSummaryOne").to_owned()
    } else {
        t_args(
            locale,
            "agent.write.removeSummaryMany",
            &[("count", &count.to_string())],
        )
    };
    Some(StructuredWriteDetails {
        summary,
        output_dir: None,
        outputs: Vec::new(),
        errors: Vec::new(),
    })
}

fn non_negative(value: Option<&Value>) -> Option<i64> {
    let number = value?.as_i64()?;
    (number >= 0).then_some(number)
}

fn coerce_object(output: &Value) -> Option<Value> {
    match output {
        Value::String(text) => {
            let trimmed = text.trim();
            if trimmed.is_empty() {
                return None;
            }
            serde_json::from_str(trimmed).ok()
        }
        Value::Object(_) => Some(output.clone()),
        _ => None,
    }
}

pub(crate) fn parse_json_object(raw: &str) -> Option<Map<String, Value>> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    serde_json::from_str::<Value>(trimmed)
        .ok()
        .and_then(|value| value.as_object().cloned())
}

fn parent_directory(file_path: &str) -> Option<String> {
    let normalized = file_path.replace('\\', "/");
    let index = normalized.rfind('/')?;
    if index == 0 {
        return None;
    }
    Some(normalized[..index].to_owned())
}

/// Pretty JSON for the trace drawer, or the raw string when it is not JSON.
pub(crate) fn format_json_text(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    match serde_json::from_str::<Value>(trimmed) {
        Ok(value) => serde_json::to_string_pretty(&value).unwrap_or_else(|_| trimmed.to_owned()),
        Err(_) => trimmed.to_owned(),
    }
}
