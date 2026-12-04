//! What a library scan compares against, and the path-spelling repair it runs first.
//!
//! `mm-media`'s scanner decides what changed; these reads and the repair are the SQL it used
//! to issue against `tracks`, `library_roots` and `worklist_tracks` itself
//! (`docs/project-decisions.md` #28).

use std::borrow::Cow;

use rusqlite::{Connection, OptionalExtension, params};

use crate::library_repo::LibraryRepository;
use crate::schema::DbResult;

/// A stored track's file stamp, for an incremental scan of standalone files.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrackStamp {
    pub path: String,
    /// `track_key` is a standalone file's (`file:*`), not a CUE track's.
    pub is_file: bool,
    pub size: i64,
    pub mtime: i64,
    pub missing: bool,
    pub has_error: bool,
}

/// A stored track's scan state when CUE sheets are scanned too. The `cue_*`, tag and
/// `cue_tags_json` fields are `None` for standalone files.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrackScanState {
    pub path: String,
    pub track_key: String,
    pub cue_path: Option<String>,
    pub cue_start_ms: Option<i64>,
    pub cue_end_ms: Option<i64>,
    pub size: i64,
    pub mtime: i64,
    pub container: String,
    pub codec: String,
    pub duration_ms: i64,
    pub bitrate: Option<i64>,
    pub sample_rate: Option<i64>,
    pub channels: Option<i64>,
    pub bit_depth: Option<i64>,
    pub title: Option<String>,
    pub artist: Option<String>,
    pub album: Option<String>,
    pub album_artist: Option<String>,
    pub genre: Option<String>,
    pub year: Option<i64>,
    pub comment: Option<String>,
    pub has_cover: bool,
    pub cover_hash: Option<String>,
    pub missing: bool,
    pub has_error: bool,
    /// The CUE track's `tags` JSON.
    pub cue_tags_json: Option<String>,
}

impl LibraryRepository {
    /// Calls `visit` with every stored track's `path` and `missing` flag.
    pub fn for_each_track_path(&self, mut visit: impl FnMut(String, bool)) -> DbResult<()> {
        let telemetry = self.handle().telemetry();
        self.handle().with_conn(|conn| {
            let mut statement = conn.prepare_cached(r#"SELECT "path", "missing" FROM "tracks""#)?;
            let mut rows = statement.query([])?;
            let mut count = 0;
            while let Some(row) = rows.next()? {
                visit(row.get(0)?, row.get::<_, i64>(1)? != 0);
                count += 1;
            }
            telemetry.record_db_query(count);
            Ok(())
        })
    }

    /// Calls `visit` with every stored track's [`TrackStamp`].
    pub fn for_each_track_stamp(&self, mut visit: impl FnMut(TrackStamp)) -> DbResult<()> {
        let telemetry = self.handle().telemetry();
        self.handle().with_conn(|conn| {
            let mut statement = conn.prepare_cached(
                r#"SELECT "path", ("track_key" GLOB 'file:*'), "size", "mtime", "missing",
                          ("scan_error" IS NOT NULL)
                   FROM "tracks""#,
            )?;
            let mut rows = statement.query([])?;
            let mut count = 0;
            while let Some(row) = rows.next()? {
                visit(TrackStamp {
                    path: row.get(0)?,
                    is_file: row.get::<_, i64>(1)? != 0,
                    size: row.get(2)?,
                    mtime: row.get(3)?,
                    missing: row.get::<_, i64>(4)? != 0,
                    has_error: row.get::<_, i64>(5)? != 0,
                });
                count += 1;
            }
            telemetry.record_db_query(count);
            Ok(())
        })
    }

    /// Calls `visit` with every stored track's [`TrackScanState`].
    pub fn for_each_track_scan_state(&self, mut visit: impl FnMut(TrackScanState)) -> DbResult<()> {
        let telemetry = self.handle().telemetry();
        self.handle().with_conn(|conn| {
            let mut statement = conn.prepare_cached(
                r#"SELECT "path", "track_key", "cue_path",
                          CASE WHEN "cue_path" IS NOT NULL THEN "cue_start_ms" ELSE NULL END,
                          CASE WHEN "cue_path" IS NOT NULL THEN "cue_end_ms" ELSE NULL END,
                          "size", "mtime", "container", "codec", "duration_ms", "bitrate",
                          "sample_rate", "channels", "bit_depth",
                          CASE WHEN "cue_path" IS NOT NULL THEN "title" ELSE NULL END,
                          CASE WHEN "cue_path" IS NOT NULL THEN "artist" ELSE NULL END,
                          CASE WHEN "cue_path" IS NOT NULL THEN "album" ELSE NULL END,
                          CASE WHEN "cue_path" IS NOT NULL THEN "album_artist" ELSE NULL END,
                          CASE WHEN "cue_path" IS NOT NULL THEN "genre" ELSE NULL END,
                          CASE WHEN "cue_path" IS NOT NULL THEN "year" ELSE NULL END,
                          CASE WHEN "cue_path" IS NOT NULL THEN "comment" ELSE NULL END,
                          "has_cover", "cover_hash",
                          "missing", ("scan_error" IS NOT NULL),
                          CASE WHEN "cue_path" IS NOT NULL THEN "tags" ELSE NULL END
                   FROM "tracks""#,
            )?;
            let mut rows = statement.query([])?;
            let mut count = 0;
            while let Some(row) = rows.next()? {
                visit(TrackScanState {
                    path: row.get(0)?,
                    track_key: row.get(1)?,
                    cue_path: row.get(2)?,
                    cue_start_ms: row.get(3)?,
                    cue_end_ms: row.get(4)?,
                    size: row.get(5)?,
                    mtime: row.get(6)?,
                    container: row.get(7)?,
                    codec: row.get(8)?,
                    duration_ms: row.get(9)?,
                    bitrate: row.get(10)?,
                    sample_rate: row.get(11)?,
                    channels: row.get(12)?,
                    bit_depth: row.get(13)?,
                    title: row.get(14)?,
                    artist: row.get(15)?,
                    album: row.get(16)?,
                    album_artist: row.get(17)?,
                    genre: row.get(18)?,
                    year: row.get(19)?,
                    comment: row.get(20)?,
                    has_cover: row.get::<_, i64>(21)? != 0,
                    cover_hash: row.get(22)?,
                    missing: row.get::<_, i64>(23)? != 0,
                    has_error: row.get::<_, i64>(24)? != 0,
                    cue_tags_json: row.get(25)?,
                });
                count += 1;
            }
            telemetry.record_db_query(count);
            Ok(())
        })
    }

    /// Rewrites stored root paths, track paths, CUE paths and `file:`/`cue:` track keys that
    /// match the GLOB `pattern` to `respell(path)`, in one transaction.
    ///
    /// A track whose respelled key already belongs to another track is merged into that one:
    /// the newer of the two rows' metadata wins, worklist memberships of both are kept (earliest
    /// position and `added_at`), `on_merge(tx, from_id, into_id)` runs so the caller can repoint
    /// rows of its own tables, and the old row is deleted. A root whose respelled path exists
    /// keeps the earliest `added_at` and latest `last_scan_at`.
    pub fn respell_stored_paths(
        &self,
        pattern: &str,
        respell: impl Fn(&str) -> Cow<'_, str>,
        mut on_merge: impl FnMut(&Connection, i64, i64) -> DbResult<()>,
    ) -> DbResult<()> {
        self.handle().with_transaction(|tx| {
            respell_roots(tx, pattern, &respell)?;
            let tracks = {
                let mut statement = tx.prepare_cached(
                    r#"SELECT "id", "path", "track_key", "cue_path" FROM "tracks"
                       WHERE "path" GLOB ?1 OR "cue_path" GLOB ?1
                          OR "track_key" GLOB ?2 OR "track_key" GLOB ?3
                       ORDER BY ("track_key" GLOB ?2 OR "track_key" GLOB ?3)"#,
                )?;
                statement
                    .query_map(
                        params![pattern, format!("file:{pattern}"), format!("cue:{pattern}")],
                        |row| {
                            Ok((
                                row.get::<_, i64>(0)?,
                                row.get::<_, String>(1)?,
                                row.get::<_, String>(2)?,
                                row.get::<_, Option<String>>(3)?,
                            ))
                        },
                    )?
                    .collect::<rusqlite::Result<Vec<_>>>()?
            };
            for (id, path, key, cue_path) in tracks {
                let ordinary_path = respell(&path);
                let ordinary_cue = cue_path.as_deref().map(&respell);
                let ordinary_key = match key.split_once(':') {
                    Some((kind @ ("file" | "cue"), spelling)) => {
                        format!("{kind}:{}", respell(spelling))
                    }
                    _ => key.clone(),
                };
                if ordinary_key != key {
                    let existing: Option<i64> = tx
                        .prepare_cached(r#"SELECT "id" FROM "tracks" WHERE "track_key" = ?1"#)?
                        .query_row([&ordinary_key], |row| row.get(0))
                        .optional()?;
                    if let Some(existing) = existing {
                        merge_track(
                            tx,
                            id,
                            existing,
                            ordinary_path.as_ref(),
                            ordinary_cue.as_deref(),
                        )?;
                        on_merge(tx, id, existing)?;
                        tx.prepare_cached(r#"DELETE FROM "tracks" WHERE "id" = ?1"#)?
                            .execute([id])?;
                        continue;
                    }
                }
                if ordinary_path != path
                    || ordinary_key != key
                    || ordinary_cue.as_deref() != cue_path.as_deref()
                {
                    tx.prepare_cached(
                        r#"UPDATE "tracks" SET "path" = ?2, "track_key" = ?3, "cue_path" = ?4
                           WHERE "id" = ?1"#,
                    )?
                    .execute(params![
                        id,
                        ordinary_path.as_ref(),
                        ordinary_key,
                        ordinary_cue.as_deref()
                    ])?;
                }
            }
            Ok(())
        })
    }
}

fn respell_roots(
    tx: &Connection,
    pattern: &str,
    respell: &impl Fn(&str) -> Cow<'_, str>,
) -> DbResult<()> {
    let roots = {
        let mut statement = tx.prepare_cached(
            r#"SELECT "path", "added_at", "last_scan_at" FROM "library_roots" WHERE "path" GLOB ?1"#,
        )?;
        statement
            .query_map([pattern], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, Option<String>>(2)?,
                ))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?
    };
    for (path, added, last_scan) in roots {
        let ordinary = respell(&path);
        if ordinary == path {
            continue;
        }
        let changed = tx
            .prepare_cached(
                r#"UPDATE OR IGNORE "library_roots" SET "path" = ?2 WHERE "path" = ?1"#,
            )?
            .execute(params![path, ordinary.as_ref()])?;
        if changed == 0 {
            tx.prepare_cached(
                r#"UPDATE "library_roots"
                   SET "added_at" = MIN("added_at", ?2),
                       "last_scan_at" = COALESCE(MAX("last_scan_at", ?3), "last_scan_at", ?3)
                   WHERE "path" = ?1"#,
            )?
            .execute(params![ordinary.as_ref(), added, last_scan])?;
            tx.prepare_cached(r#"DELETE FROM "library_roots" WHERE "path" = ?1"#)?
                .execute([&path])?;
        }
    }
    Ok(())
}

/// Copies `legacy`'s row into `ordinary` when it is the better of the two (present over
/// missing, then newer), and gives `ordinary` every worklist membership `legacy` had.
fn merge_track(
    tx: &Connection,
    legacy: i64,
    ordinary: i64,
    ordinary_path: &str,
    ordinary_cue: Option<&str>,
) -> DbResult<()> {
    tx.prepare_cached(
        r#"UPDATE "tracks" AS ordinary
           SET ("path", "cue_path", "cue_track_no", "cue_start_ms", "cue_end_ms",
                "size", "mtime", "container", "codec", "duration_ms", "bitrate",
                "sample_rate", "channels", "bit_depth", "title", "artist", "album",
                "album_artist", "artist_key", "artist_spelling", "artist_spelling_fold",
                "album_fold", "group_artist_fold", "album_key", "album_id", "artist_id",
                "genre", "year", "track_no", "track_total", "disc_no", "disc_total",
                "comment", "has_cover", "cover_hash", "tags", "writable", "missing",
                "scan_error", "updated_at") =
               (?3, ?4, legacy."cue_track_no", legacy."cue_start_ms", legacy."cue_end_ms",
                legacy."size", legacy."mtime", legacy."container", legacy."codec",
                legacy."duration_ms", legacy."bitrate", legacy."sample_rate",
                legacy."channels", legacy."bit_depth", legacy."title", legacy."artist",
                legacy."album", legacy."album_artist", legacy."artist_key",
                legacy."artist_spelling", legacy."artist_spelling_fold", legacy."album_fold",
                legacy."group_artist_fold", legacy."album_key", legacy."album_id",
                legacy."artist_id", legacy."genre", legacy."year", legacy."track_no",
                legacy."track_total", legacy."disc_no", legacy."disc_total", legacy."comment",
                legacy."has_cover", legacy."cover_hash", legacy."tags", legacy."writable",
                legacy."missing", legacy."scan_error", legacy."updated_at")
           FROM "tracks" AS legacy
           WHERE ordinary."id" = ?2 AND legacy."id" = ?1
             AND ((legacy."missing" = 0 AND ordinary."missing" != 0)
               OR (legacy."missing" = ordinary."missing"
                 AND (legacy."updated_at" > ordinary."updated_at"
                   OR (legacy."updated_at" = ordinary."updated_at"
                     AND legacy."mtime" > ordinary."mtime"))))"#,
    )?
    .execute(params![legacy, ordinary, ordinary_path, ordinary_cue])?;
    // Keep references from both spellings if an earlier scan inserted a duplicate.
    tx.prepare_cached(
        r#"INSERT INTO "worklist_tracks" ("worklist_id", "track_id", "position", "added_at")
           SELECT "worklist_id", ?2, "position", "added_at" FROM "worklist_tracks"
           WHERE "track_id" = ?1
           ON CONFLICT ("worklist_id", "track_id") DO UPDATE
           SET "position" = MIN("position", excluded."position"),
               "added_at" = MIN("added_at", excluded."added_at")"#,
    )?
    .execute(params![legacy, ordinary])?;
    Ok(())
}
