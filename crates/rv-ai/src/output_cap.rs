//! Bounds on everything a tool hands back to the model.
//!
//! Library read tools already page their results to [`crate::MAX_TOOL_PAYLOAD_BYTES`]; the
//! caps here are the backstop for every tool family (library, mutation, skill, MCP) and for
//! error text, so no single result can flood the context window or the stored history.
//! Text is cut on a `char` boundary (never inside a UTF-8 sequence, so CJK text stays valid)
//! and every cut says so with an explicit marker.

use std::borrow::Cow;
use std::io::Write;

use rig::message::ToolResultContent;
use rig::tool::{DynamicTool, ToolExecutionError, ToolOutput};
use serde_json::{Map, Value};

/// Largest tool output, in chars, that enters model context. Above the library tools' own
/// 48 KiB page budget, so a paged library result always passes through unchanged.
pub(crate) const MAX_TOOL_OUTPUT_CHARS: usize = 64 * 1024;
/// Largest tool error text, in chars.
pub(crate) const MAX_TOOL_ERROR_CHARS: usize = 4 * 1024;
/// Most entries a mutation result lists per array (updated ids, warnings, failures, outcomes).
pub(crate) const MAX_MUTATION_LIST_ITEMS: usize = 100;

/// The longest prefix of `text` with at most `max_chars` chars, or `None` when the whole
/// text fits. The cut always falls on a `char` boundary.
pub(crate) fn clip_chars(text: &str, max_chars: usize) -> Option<&str> {
    if text.len() <= max_chars {
        return None;
    }
    let end = text.char_indices().nth(max_chars).map(|(index, _)| index)?;
    Some(&text[..end])
}

/// `text` cut to `max_chars` chars plus a marker naming how much was left out.
pub(crate) fn truncate_marked(text: &str, max_chars: usize) -> Cow<'_, str> {
    match clip_chars(text, max_chars) {
        None => Cow::Borrowed(text),
        Some(clipped) => {
            let omitted = text[clipped.len()..].chars().count();
            Cow::Owned(format!(
                "{clipped}\n…[truncated: {omitted} more characters omitted]"
            ))
        }
    }
}

/// Counts the chars of a JSON serialization without building the string.
struct CharCounter(usize);

impl Write for CharCounter {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        // serde_json writes whole UTF-8 sequences; count the bytes that start a char.
        self.0 += bytes.iter().filter(|byte| (**byte & 0xC0) != 0x80).count();
        Ok(bytes.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

fn json_chars(value: &Value) -> usize {
    let mut counter = CharCounter(0);
    let _ = serde_json::to_writer(&mut counter, value);
    counter.0
}

/// `output` with its text and JSON blocks held to [`MAX_TOOL_OUTPUT_CHARS`] in total. A block
/// that does not fit is cut (JSON as its compact text) with a marker, and later text or JSON
/// blocks are dropped; images pass through.
pub(crate) fn cap_tool_output(output: ToolOutput) -> ToolOutput {
    cap_tool_output_to(output, MAX_TOOL_OUTPUT_CHARS)
}

fn cap_tool_output_to(output: ToolOutput, max_chars: usize) -> ToolOutput {
    let fits = output
        .as_content()
        .iter()
        .map(|block| match block {
            ToolResultContent::Text(text) => text.text.chars().count(),
            ToolResultContent::Json { value } => json_chars(value),
            ToolResultContent::Image(_) => 0,
        })
        .sum::<usize>()
        <= max_chars;
    if fits {
        return output;
    }
    let mut remaining = max_chars;
    let mut capped = Vec::new();
    let mut dropped = 0_usize;
    for block in output.into_content() {
        let text = match block {
            ToolResultContent::Image(_) => {
                capped.push(block);
                continue;
            }
            _ if remaining == 0 => {
                dropped += 1;
                continue;
            }
            ToolResultContent::Json { ref value } if json_chars(value) <= remaining => {
                remaining -= json_chars(value);
                capped.push(block);
                continue;
            }
            ToolResultContent::Json { value } => value.to_string(),
            ToolResultContent::Text(text) => text.text,
        };
        let chars = text.chars().count();
        if chars <= remaining {
            remaining -= chars;
            capped.push(ToolResultContent::text(text));
        } else {
            capped.push(ToolResultContent::text(
                truncate_marked(&text, remaining).into_owned(),
            ));
            remaining = 0;
        }
    }
    if dropped > 0 {
        capped.push(ToolResultContent::text(format!(
            "…[truncated: {dropped} more result blocks omitted]"
        )));
    }
    ToolOutput::content(capped).unwrap_or_else(|_| ToolOutput::text(""))
}

/// `error` with the text the model sees held to [`MAX_TOOL_ERROR_CHARS`].
pub(crate) fn cap_tool_error(error: ToolExecutionError) -> ToolExecutionError {
    let output = error.model_output();
    let oversized = match output.as_text() {
        Some(text) => text.len() > MAX_TOOL_ERROR_CHARS,
        None => true,
    };
    if !oversized {
        return error;
    }
    let capped = cap_tool_output_to(output.clone(), MAX_TOOL_ERROR_CHARS);
    if &capped == output {
        return error;
    }
    error.with_model_output(capped)
}

/// A tool call's result with both caps applied.
pub(crate) fn cap_tool_result(
    result: Result<ToolOutput, ToolExecutionError>,
) -> Result<ToolOutput, ToolExecutionError> {
    result.map(cap_tool_output).map_err(cap_tool_error)
}

/// A mutation result (an edit receipt, an import report, a transcode summary) with every
/// array longer than [`MAX_MUTATION_LIST_ITEMS`] cut to its first entries. The cut array keeps
/// its key; `<key>Total` gives the full length and `truncated` is set. Scalars such as
/// `batchId`, which undo and compaction rely on, are never touched.
pub(crate) fn cap_mutation_result(value: Value) -> Value {
    let Value::Object(object) = value else {
        return value;
    };
    let mut out = Map::with_capacity(object.len());
    let mut truncated = false;
    let mut totals = Vec::new();
    for (key, entry) in object {
        match entry {
            Value::Array(mut items) if items.len() > MAX_MUTATION_LIST_ITEMS => {
                totals.push((format!("{key}Total"), items.len()));
                items.truncate(MAX_MUTATION_LIST_ITEMS);
                truncated = true;
                out.insert(key, Value::Array(items));
            }
            other => {
                out.insert(key, other);
            }
        }
    }
    for (key, total) in totals {
        out.insert(key, Value::from(total));
    }
    if truncated {
        out.insert("truncated".to_owned(), Value::Bool(true));
    }
    Value::Object(out)
}

/// `tool` with [`cap_tool_result`] applied to every call, keeping its definition,
/// annotations and liveness. Used for tools whose results this crate does not build, such as
/// MCP tools.
pub(crate) fn bounded_tool(tool: DynamicTool) -> DynamicTool {
    let definition = tool.definition();
    let annotations = definition.annotations.clone();
    let live = tool.clone();
    DynamicTool::new_with_context(
        definition.name,
        definition.description,
        definition.parameters,
        move |context, args| {
            let tool = tool.clone();
            Box::pin(async move { cap_tool_result(tool.run_with(context, args).await) })
        },
    )
    .with_annotations(annotations)
    .with_liveness(move || live.is_live())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn clipping_respects_char_boundaries_and_marks_the_cut() {
        let cjk = "音乐库".repeat(10);
        assert_eq!(clip_chars(&cjk, 30), None);
        assert_eq!(clip_chars(&cjk, 4), Some("音乐库音"));
        let marked = truncate_marked(&cjk, 4);
        assert!(marked.starts_with("音乐库音\n…[truncated: 26 more characters omitted]"));
        assert_eq!(truncate_marked("short", 10), "short");
        // A mixed-width string never splits a multi-byte sequence.
        let mixed = "a🎵b音c".repeat(100);
        for max in 0..20 {
            if let Some(clipped) = clip_chars(&mixed, max) {
                assert_eq!(clipped.chars().count(), max);
            }
        }
    }

    #[test]
    fn oversized_text_and_json_blocks_are_cut_with_a_marker() {
        let text = "日".repeat(100);
        let output = ToolOutput::content(vec![
            ToolResultContent::text(text.clone()),
            ToolResultContent::Json {
                value: json!({"rows": vec!["x".repeat(10); 20]}),
            },
            ToolResultContent::text("after"),
        ])
        .unwrap();
        let capped = cap_tool_output_to(output, 150);
        let blocks = capped.as_content();
        assert_eq!(blocks[0].as_text(), Some(text.as_str()));
        let cut = blocks[1]
            .as_text()
            .expect("oversized JSON becomes marked text");
        assert!(cut.starts_with("{\"rows\":[\"xxxxxxxxxx\""), "{cut}");
        assert!(cut.contains("…[truncated:"), "{cut}");
        assert_eq!(
            blocks[2].as_text(),
            Some("…[truncated: 1 more result blocks omitted]")
        );
        let small = ToolOutput::json(json!({"ok": true}));
        assert_eq!(cap_tool_output_to(small.clone(), 150), small);
    }

    #[test]
    fn errors_are_capped_on_what_the_model_sees() {
        let error = ToolExecutionError::other("e".repeat(MAX_TOOL_ERROR_CHARS * 3));
        let capped = cap_tool_error(error);
        let feedback = capped.model_feedback().expect("text feedback");
        assert!(feedback.chars().count() < MAX_TOOL_ERROR_CHARS + 64);
        assert!(feedback.contains("…[truncated:"));
        let short = cap_tool_error(ToolExecutionError::other("short"));
        assert_eq!(short.model_feedback(), Some("short"));
    }

    #[test]
    fn mutation_results_keep_scalars_and_count_cut_lists() {
        let ids = (1..=1_000).collect::<Vec<i64>>();
        let capped = cap_mutation_result(json!({
            "batchId": 7,
            "updatedTrackIds": ids,
            "unsavedWarnings": [],
        }));
        assert_eq!(capped["batchId"], 7);
        assert_eq!(
            capped["updatedTrackIds"].as_array().unwrap().len(),
            MAX_MUTATION_LIST_ITEMS
        );
        assert_eq!(capped["updatedTrackIdsTotal"], 1_000);
        assert_eq!(capped["truncated"], true);
        assert_eq!(capped["unsavedWarnings"], json!([]));
        let small = json!({"batchId": 1, "updatedTrackIds": [1, 2]});
        assert_eq!(cap_mutation_result(small.clone()), small);
    }
}
