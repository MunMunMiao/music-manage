//! `rv-db`-owned rows that another crate reads or writes inside its own
//! [`LibraryDatabase::with_read`](crate::LibraryDatabase::with_read) /
//! [`with_transaction`](crate::LibraryDatabase::with_transaction) scope, so the change commits
//! together with that crate's own tables.
//!
//! `rv-db` is the only crate that issues SQL against the library and settings tables
//! (`docs/project-decisions.md` #28). The agent keeps namespaced metadata and compaction
//! checkpoints as `settings` rows and checks a worklist exists before scoping a conversation
//! to it; it does both through these functions instead of its own SQL.

use rusqlite::{Connection, OptionalExtension};

use crate::library_repo::{delete_setting_on_conn, get_setting_on_conn, set_setting_on_conn};
use crate::schema::DbResult;

/// The stored value of the `settings` row `key`, if any.
pub fn get_setting(conn: &Connection, key: &str) -> DbResult<Option<String>> {
    get_setting_on_conn(conn, key)
}

/// Inserts or replaces the `settings` row `key`.
pub fn put_setting(conn: &Connection, key: &str, value: &str) -> DbResult<()> {
    set_setting_on_conn(conn, key, value)
}

/// Deletes the `settings` row `key`; returns how many rows went (0 or 1).
pub fn delete_setting(conn: &Connection, key: &str) -> DbResult<usize> {
    delete_setting_on_conn(conn, key)
}

/// Deletes every `settings` row whose key starts with `prefix` and ends with `suffix`.
///
/// The prefix is matched as a key range, so the scan reads only that namespace's rows
/// (`load_settings_inner` skips the same range when it loads the app settings).
pub fn delete_settings_matching(conn: &Connection, prefix: &str, suffix: &str) -> DbResult<usize> {
    let Some(upper) = prefix_successor(prefix) else {
        return Ok(0);
    };
    let doomed = {
        let mut stmt = conn.prepare_cached(
            r#"SELECT "id", "key" FROM "settings" WHERE "key" >= ?1 AND "key" < ?2"#,
        )?;
        let rows = stmt.query_map((prefix, upper.as_str()), |row| {
            Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?))
        })?;
        let mut doomed = Vec::new();
        for row in rows {
            let (id, key) = row?;
            if key.starts_with(prefix) && key.ends_with(suffix) {
                doomed.push(id);
            }
        }
        doomed
    };
    if doomed.is_empty() {
        return Ok(0);
    }
    let mut delete = conn.prepare_cached(r#"DELETE FROM "settings" WHERE "id" = ?1"#)?;
    let mut removed = 0;
    for id in doomed {
        removed += delete.execute([id])?;
    }
    Ok(removed)
}

/// Whether worklist `id` exists.
pub fn worklist_exists(conn: &Connection, id: i64) -> DbResult<bool> {
    Ok(conn
        .prepare_cached(r#"SELECT 1 FROM "worklists" WHERE "id" = ?1 LIMIT 1"#)?
        .query_row([id], |row| row.get::<_, i64>(0))
        .optional()?
        .is_some())
}

/// The smallest string greater than every string that starts with `prefix`: the prefix with
/// its last character incremented. `None` for an empty prefix (no upper bound).
fn prefix_successor(prefix: &str) -> Option<String> {
    let mut chars = prefix.chars();
    let last = chars.next_back()?;
    let next = (u32::from(last) + 1..=u32::from(char::MAX)).find_map(char::from_u32)?;
    let mut upper = chars.as_str().to_owned();
    upper.push(next);
    Some(upper)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::LibraryDatabase;

    #[test]
    fn settings_rows_round_trip_and_namespace_deletes_stay_in_range() {
        let db = LibraryDatabase::open_in_memory().unwrap();
        db.with_transaction(|tx| {
            put_setting(tx, "__ai_meta__:a:1", "1")?;
            put_setting(tx, "__ai_meta__:b:1", "2")?;
            put_setting(tx, "__ai_meta__:a:12", "3")?;
            // `_` must not act as a wildcard: this key is outside the namespace.
            put_setting(tx, "xxaiXmetaYY:a:1", "4")?;
            put_setting(tx, "locale", "\"en-US\"")?;
            Ok(())
        })
        .unwrap();
        let removed = db
            .with_transaction(|tx| delete_settings_matching(tx, "__ai_meta__:", ":1"))
            .unwrap();
        assert_eq!(removed, 2);
        db.with_read(|conn| {
            assert_eq!(get_setting(conn, "__ai_meta__:a:1")?, None);
            assert_eq!(get_setting(conn, "__ai_meta__:b:1")?, None);
            assert_eq!(get_setting(conn, "__ai_meta__:a:12")?.as_deref(), Some("3"));
            assert_eq!(get_setting(conn, "xxaiXmetaYY:a:1")?.as_deref(), Some("4"));
            assert_eq!(get_setting(conn, "locale")?.as_deref(), Some("\"en-US\""));
            Ok(())
        })
        .unwrap();
        assert_eq!(
            db.with_transaction(|tx| delete_setting(tx, "locale"))
                .unwrap(),
            1
        );
    }

    #[test]
    fn worklist_exists_checks_the_id() {
        let db = LibraryDatabase::open_in_memory().unwrap();
        let default = db.default_worklist_id();
        db.with_read(|conn| {
            assert!(worklist_exists(conn, default)?);
            assert!(!worklist_exists(conn, default + 1_000)?);
            Ok(())
        })
        .unwrap();
    }

    #[test]
    fn prefix_successor_increments_the_last_char() {
        assert_eq!(
            prefix_successor("__ai_meta__:").as_deref(),
            Some("__ai_meta__;")
        );
        assert_eq!(prefix_successor(""), None);
    }
}
