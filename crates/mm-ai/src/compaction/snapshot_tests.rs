use super::{evict_stored, token_sum};
use crate::{StoredMessage, message_text, repair_tool_call_history};
use serde_json::json;

fn sequence(messages: &[StoredMessage]) -> String {
    messages
        .iter()
        .map(|message| {
            let mut line = format!("{}: {}", message.role, message_text(message));
            for call in message.tool_calls.iter().flatten() {
                line.push_str(&format!(
                    " [call {} {}({})]",
                    call.id, call.function.name, call.function.arguments
                ));
            }
            if let Some(id) = &message.tool_call_id {
                line.push_str(&format!(" [result {id}]"));
            }
            if let Some(error) = &message.error {
                line.push_str(&format!(" [error: {error}]"));
            }
            line
        })
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn cjk_compaction_snapshot_preserves_skills_and_active_undo_batches() {
    let skill = "<skill_content name=\"tag-clean\">保留原始音频，只整理标签。</skill_content>";
    let messages: Vec<StoredMessage> = serde_json::from_value(json!([
        {"role": "system", "content": "Manage the library safely."},
        {"role": "user", "content": "统一专辑歌手，保留撤销记录。"},
        {"role": "assistant", "content": "", "toolCalls": [
            {"id": "skill", "type": "function", "function": {
                "name": "load_skill", "arguments": "{\"name\":\"tag-clean\"}"
            }}
        ]},
        {"role": "tool", "name": "load_skill", "toolCallId": "skill", "content": skill},
        {"role": "assistant", "content": "", "toolCalls": [
            {"id": "old-edit", "type": "function", "function": {
                "name": "update_tags", "arguments": "{}"
            }},
            {"id": "edit", "type": "function", "function": {
                "name": "update_tags", "arguments": "{}"
            }}
        ]},
        {"role": "tool", "name": "update_tags", "toolCallId": "old-edit",
         "content": "{\"batchId\":41,\"updatedTrackIds\":[1]}"},
        {"role": "tool", "name": "update_tags", "toolCallId": "edit",
         "content": "{\"batchId\":42,\"updatedTrackIds\":[2,3]}"},
        {"role": "assistant", "content": "", "toolCalls": [
            {"id": "undo", "type": "function", "function": {
                "name": "undo_edit", "arguments": "{\"batchId\":41}"
            }}
        ]},
        {"role": "tool", "name": "undo_edit", "toolCallId": "undo",
         "content": "{\"batchId\":41}"},
        {"role": "assistant", "content": "已核对旧的专辑标签。".repeat(80)},
        {"role": "user", "content": "继续检查下一张专辑。"}
    ]))
    .expect("conversation fixture");

    // Exercise the local CJK-budgeted fallback without a nondeterministic LLM summary.
    let compacted = evict_stored(&messages, 32, 256).expect("history is compacted");
    assert!(token_sum(&messages) > 256);
    assert!(token_sum(&compacted) <= 256);
    assert!(compacted.len() < messages.len());
    let rendered = sequence(&compacted);
    assert!(rendered.contains(skill));
    assert!(rendered.contains("batchId=42"));
    assert!(!rendered.contains("batchId=41"));
    insta::assert_snapshot!(rendered, @r#"
    system: Manage the library safely.
    user: Summary of earlier conversation:
    Original user request:
    统一专辑歌手，保留撤销记录。

    Active undoable edit batches (pass batchId to undo_edit to revert): batchId=42 (update_tags, 2 tracks)

    <skill_content name="tag-clean">保留原始音频，只整理标签。</skill_content>
    user: 继续检查下一张专辑。
    "#);
}

#[test]
fn cancelled_tool_call_repair_snapshot() {
    let mut messages: Vec<StoredMessage> = serde_json::from_value(json!([
        {"role": "user", "content": "Fix the album artist."},
        {"role": "assistant", "content": "Updating tags.", "toolCalls": [
            {"id": "edit-1", "type": "function", "function": {
                "name": "update_tags", "arguments": "{\"trackIds\":[7]}"
            }}
        ]}
    ]))
    .expect("cancelled transcript fixture");

    assert_eq!(repair_tool_call_history(&mut messages), 1);
    insta::assert_snapshot!(sequence(&messages), @r#"
    user: Fix the album artist.
    assistant: Updating tags. [call edit-1 update_tags({"trackIds":[7]})]
    tool: [Tool execution cancelled before completion] [result edit-1] [error: Tool execution cancelled]
    "#);
    assert_eq!(repair_tool_call_history(&mut messages), 0);
}
