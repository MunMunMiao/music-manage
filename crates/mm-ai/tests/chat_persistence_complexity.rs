//! Deterministic complexity guard for chat persistence (`docs/project-decisions.md` #15, #27).
//!
//! A save used to read and compare every stored message of the conversation, so each turn of
//! an `n`-message chat cost O(n) rows and a whole chat O(n²). Saves now go through the
//! conversation's `MessageLog`: appending a turn, or rewriting the streamed tail, must run the
//! same statements and the same number of SQLite VM instructions at any conversation length.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use mm_ai::{ChatPersistence, StoredMessage};
use mm_db::LibraryDatabase;
use rusqlite::trace::{TraceEvent, TraceEventCodes};
use serde_json::Value;

const SHORT: usize = 100;
const LONG: usize = 2_000;

struct Cost {
    vm_steps: u64,
    statements: Vec<String>,
}

/// Runs `operation` with an instruction counter and a statement trace on `db`'s connection.
fn measure<T>(db: &LibraryDatabase, operation: impl FnOnce() -> T) -> (T, Cost) {
    let steps = Arc::new(AtomicU64::new(0));
    let statements = Arc::new(Mutex::new(Vec::new()));
    {
        let (steps, statements) = (Arc::clone(&steps), Arc::clone(&statements));
        db.with_conn_mut(|conn| {
            conn.progress_handler(
                1,
                Some(move || {
                    steps.fetch_add(1, Ordering::Relaxed);
                    false
                }),
            )?;
            conn.trace_v2(
                TraceEventCodes::SQLITE_TRACE_PROFILE,
                Some(move |event: TraceEvent<'_>| {
                    if let TraceEvent::Profile(stmt, _) = event {
                        statements
                            .lock()
                            .expect("trace log")
                            .push(stmt.sql().split_whitespace().collect::<Vec<_>>().join(" "));
                    }
                }),
            )?;
            Ok(())
        })
        .expect("attach SQLite meters");
    }
    let value = operation();
    db.with_conn_mut(|conn| {
        conn.progress_handler(0, None::<fn() -> bool>)?;
        conn.trace_v2(TraceEventCodes::empty(), None::<fn(TraceEvent<'_>)>)?;
        Ok(())
    })
    .expect("detach SQLite meters");
    let statements = std::mem::take(&mut *statements.lock().expect("trace log"));
    (
        value,
        Cost {
            vm_steps: steps.load(Ordering::Relaxed),
            statements,
        },
    )
}

fn message(role: &str, text: &str, index: usize) -> StoredMessage {
    StoredMessage {
        role: role.to_owned(),
        content: Value::String(text.to_owned()),
        id: Some(format!("{role}-{index}")),
        name: None,
        tool_call_id: None,
        tool_calls: None,
        thinking: None,
        block_order: None,
        error: None,
        mid_conversation_change: None,
        metadata: None,
        structured_output: None,
        created_at: Some("2026-12-01T00:00:00.000Z".to_owned()),
    }
}

/// A conversation holding `length` alternating user/assistant messages.
fn conversation(length: usize) -> (LibraryDatabase, ChatPersistence, i64, Vec<StoredMessage>) {
    let db = LibraryDatabase::open_in_memory().expect("database");
    let conversation_id = db
        .with_conn(|conn| {
            conn.execute(
                r#"INSERT INTO "conversations" ("provider_id", "model", "created_at")
                   VALUES (1, 'model', '2026-12-01T00:00:00.000Z')"#,
                [],
            )?;
            Ok(conn.last_insert_rowid())
        })
        .expect("conversation");
    let history = (0..length)
        .map(|index| {
            let role = if index % 2 == 0 { "user" } else { "assistant" };
            message(role, &format!("message {index} {}", "x".repeat(200)), index)
        })
        .collect::<Vec<_>>();
    let store = ChatPersistence::new(db.clone());
    store
        .save_stored_messages(conversation_id, &history)
        .expect("seed history");
    (db, store, conversation_id, history)
}

/// The cost of saving the next turn (a user prompt and an assistant reply) of a
/// `length`-message conversation through its log.
fn append_turn_cost(length: usize) -> Cost {
    let (db, store, conversation_id, _) = conversation(length);
    let (mut messages, mut log) = store
        .load_stored_messages_logged(conversation_id)
        .expect("load");
    messages.push(message("user", "next prompt", length));
    messages.push(message("assistant", "next reply", length + 1));
    let (saved, cost) = measure(&db, || {
        store.save_stored_messages_logged(&mut log, &messages, length)
    });
    saved.expect("save turn");
    assert_eq!(log.len(), length + 2);
    assert_eq!(
        store.load_stored_messages(conversation_id).expect("reload"),
        messages
    );
    cost
}

/// The cost of rewriting the in-progress streamed assistant message at the end.
fn streamed_tail_cost(length: usize) -> Cost {
    let (db, store, conversation_id, _) = conversation(length);
    let (mut messages, mut log) = store
        .load_stored_messages_logged(conversation_id)
        .expect("load");
    let last = messages.last_mut().expect("tail");
    last.content = Value::String("a longer streamed reply".to_owned());
    let (saved, cost) = measure(&db, || {
        store.save_stored_messages_logged(&mut log, &messages, length - 1)
    });
    saved.expect("save tail");
    assert_eq!(
        store.load_stored_messages(conversation_id).expect("reload"),
        messages
    );
    cost
}

fn assert_independent_of_length(label: &str, short: &Cost, long: &Cost) {
    assert_eq!(
        short.statements, long.statements,
        "{label}: the same statements at {SHORT} and {LONG} messages"
    );
    // Exact counts; the slack only admits B-tree depth effects, not a per-row term (which
    // would grow the count by LONG / SHORT = 20×).
    assert!(
        long.vm_steps <= short.vm_steps + short.vm_steps / 10,
        "{label}: {} VM steps at {SHORT} messages, {} at {LONG}",
        short.vm_steps,
        long.vm_steps
    );
}

#[test]
fn appending_a_turn_costs_the_same_at_any_conversation_length() {
    let short = append_turn_cost(SHORT);
    let long = append_turn_cost(LONG);
    assert_independent_of_length("append", &short, &long);
    let inserts = long
        .statements
        .iter()
        .filter(|sql| sql.starts_with("INSERT INTO \"messages\""))
        .count();
    assert_eq!(inserts, 2, "{:#?}", long.statements);
    assert!(
        long.statements
            .iter()
            .all(|sql| !sql.starts_with("UPDATE") && !sql.starts_with("DELETE")),
        "{:#?}",
        long.statements
    );
}

#[test]
fn rewriting_the_streamed_tail_updates_one_row_at_any_conversation_length() {
    let short = streamed_tail_cost(SHORT);
    let long = streamed_tail_cost(LONG);
    assert_independent_of_length("tail", &short, &long);
    let updates = long
        .statements
        .iter()
        .filter(|sql| sql.starts_with("UPDATE \"messages\""))
        .count();
    assert_eq!(updates, 1, "{:#?}", long.statements);
}

#[test]
fn the_log_lookups_search_an_index() {
    let (db, store, conversation_id, _) = conversation(SHORT);
    let (mut messages, mut log) = store
        .load_stored_messages_logged(conversation_id)
        .expect("load");
    messages.push(message("user", "next", SHORT));
    let (saved, cost) = measure(&db, || {
        store.save_stored_messages_logged(&mut log, &messages, SHORT)
    });
    saved.expect("save");
    db.with_conn(|conn| {
        for sql in cost
            .statements
            .iter()
            .filter(|sql| sql.starts_with("SELECT"))
        {
            let mut plan = conn.prepare(&format!("EXPLAIN QUERY PLAN {sql}"))?;
            let mut rows = plan.raw_query();
            while let Some(row) = rows.next()? {
                let detail: String = row.get(3)?;
                assert!(
                    detail.starts_with("SEARCH"),
                    "`{sql}` plans `{detail}` instead of an index search"
                );
            }
        }
        Ok(())
    })
    .expect("query plans");
}

#[test]
fn a_full_save_without_a_log_still_reads_the_whole_conversation() {
    // The guard above is only meaningful if the unlogged path is visibly linear.
    let cost = |length: usize| {
        let (db, store, conversation_id, mut history) = conversation(length);
        history.push(message("user", "next", length));
        let (saved, cost) = measure(&db, || {
            store.save_stored_messages(conversation_id, &history)
        });
        saved.expect("save");
        cost.vm_steps
    };
    let (short, long) = (cost(SHORT), cost(LONG));
    assert!(
        long > short * 10,
        "unlogged save: {short} VM steps at {SHORT}, {long} at {LONG}"
    );
}

#[test]
fn history_rewrites_delete_only_the_stale_suffix() {
    let (db, store, conversation_id, history) = conversation(10);
    let (_, mut log) = store
        .load_stored_messages_logged(conversation_id)
        .expect("load");
    // Regenerate from message 6: keep 0..6, replace the rest with one new reply.
    let mut rewritten = history[..6].to_vec();
    rewritten.push(message("assistant", "regenerated", 6));
    let (saved, cost) = measure(&db, || {
        store.save_stored_messages_logged(&mut log, &rewritten, 6)
    });
    saved.expect("rewrite");
    assert_eq!(
        cost.statements
            .iter()
            .filter(|sql| sql.starts_with("DELETE FROM \"messages\""))
            .count(),
        1
    );
    assert_eq!(log.len(), 7);
    assert_eq!(
        store.load_stored_messages(conversation_id).expect("reload"),
        rewritten
    );
}

#[test]
fn a_log_left_stale_by_another_writer_is_reread_before_saving() {
    let (_db, store, conversation_id, history) = conversation(4);
    let (_, mut stale) = store
        .load_stored_messages_logged(conversation_id)
        .expect("load");
    // Another writer appends a message the stale log has not seen.
    let mut elsewhere = history.clone();
    elsewhere.push(message("user", "from elsewhere", 4));
    store
        .save_stored_messages(conversation_id, &elsewhere)
        .expect("other writer");

    let mut mine = history;
    mine.push(message("user", "mine", 4));
    mine.push(message("assistant", "reply", 5));
    store
        .save_stored_messages_logged(&mut stale, &mine, 4)
        .expect("save over a stale log");
    assert_eq!(stale.len(), 6);
    assert_eq!(
        store.load_stored_messages(conversation_id).expect("reload"),
        mine
    );
}
