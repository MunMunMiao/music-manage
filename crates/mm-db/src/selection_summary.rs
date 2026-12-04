//! Selection totals behind `selection_summary` and `worklists.selectionSummary`: count,
//! duration, containers, cover and shared tag fields of a set of track ids.
//!
//! Up to 64 ids are read with one `IN (…)` statement per power-of-two bucket; larger
//! selections use a grouped `json_each` pass that stops comparing a field once it is mixed.
//! Moved here from `mm-app` so the SQL lives with the crate that owns `tracks`
//! (`docs/project-decisions.md` #28).

use std::collections::BTreeMap;
use std::sync::OnceLock;

use mm_core::{
    InvocationMetricsRegistry, SelectionCoverKind, SelectionCoverSummary, SelectionSharedField,
    SelectionSummary,
};
use rusqlite::types::ValueRef;
use rusqlite::{Connection, OptionalExtension};

use crate::schema::{DatabaseError, DbResult};

const SMALL_SELECTION_THRESHOLD: usize = 64;
const BIT_TITLE: u16 = 1 << 0;
const BIT_ARTIST: u16 = 1 << 1;
const BIT_ALBUM: u16 = 1 << 2;
const BIT_ALBUM_ARTIST: u16 = 1 << 3;
const BIT_GENRE: u16 = 1 << 4;
const BIT_COMMENT: u16 = 1 << 5;
const BIT_YEAR: u16 = 1 << 6;
const BIT_TRACK_NO: u16 = 1 << 7;
const BIT_DISC_NO: u16 = 1 << 8;
const ALL_FIELD_BITS: u16 = (1 << 9) - 1;

const SELECTION_REF_COLUMNS: &str = r#"
"tracks"."id", "tracks"."duration_ms", "tracks"."container", "tracks"."has_cover", "tracks"."cover_hash",
"tracks"."title", "tracks"."artist", "tracks"."album", "tracks"."album_artist", "tracks"."genre",
"tracks"."comment", "tracks"."year", "tracks"."track_no", "tracks"."disc_no"
"#;

#[derive(Default)]
enum TextFieldAcc {
    #[default]
    Unseen,
    AllEmpty,
    AllSame(String),
    Mixed,
}

impl TextFieldAcc {
    #[inline]
    fn observe_ref(&mut self, value: Option<&str>) -> bool {
        let s = value.unwrap_or("");
        match self {
            Self::Unseen => {
                if s.is_empty() {
                    *self = Self::AllEmpty;
                } else {
                    *self = Self::AllSame(s.to_owned());
                }
            }
            Self::AllEmpty => {
                if !s.is_empty() {
                    *self = Self::Mixed;
                    return true;
                }
            }
            Self::AllSame(first) => {
                if s != first {
                    *self = Self::Mixed;
                    return true;
                }
            }
            Self::Mixed => return true,
        }
        false
    }

    fn finish(self) -> SelectionSharedField {
        match self {
            Self::Unseen | Self::AllEmpty => SelectionSharedField::Empty,
            Self::AllSame(value) => SelectionSharedField::Same { value },
            Self::Mixed => SelectionSharedField::Mixed,
        }
    }
}

#[derive(Default)]
enum IntFieldAcc {
    #[default]
    Unseen,
    AllEmpty,
    AllSame(i64),
    Mixed,
}

impl IntFieldAcc {
    #[inline]
    fn observe(&mut self, value: Option<i64>) -> bool {
        match (&*self, value) {
            (Self::Unseen, None) => *self = Self::AllEmpty,
            (Self::Unseen, Some(v)) => *self = Self::AllSame(v),
            (Self::AllEmpty, None) => {}
            (Self::AllEmpty, Some(_)) => {
                *self = Self::Mixed;
                return true;
            }
            (Self::AllSame(first), Some(v)) if *first == v => {}
            (Self::AllSame(_), _) => {
                *self = Self::Mixed;
                return true;
            }
            (Self::Mixed, _) => return true,
        }
        false
    }

    fn finish(self) -> SelectionSharedField {
        match self {
            Self::Unseen | Self::AllEmpty => SelectionSharedField::Empty,
            Self::AllSame(value) => SelectionSharedField::Same {
                value: value.to_string(),
            },
            Self::Mixed => SelectionSharedField::Mixed,
        }
    }
}

fn empty_selection_summary() -> SelectionSummary {
    SelectionSummary {
        count: 0,
        total_duration_ms: 0,
        by_container: BTreeMap::new(),
        cover: SelectionCoverSummary {
            kind: SelectionCoverKind::None,
            sample_track_id: None,
            preview_url: None,
        },
        shared_fields: BTreeMap::new(),
    }
}

#[inline]
fn col_opt_str<'a>(row: &'a rusqlite::Row<'_>, idx: usize) -> rusqlite::Result<Option<&'a str>> {
    match row.get_ref(idx)? {
        ValueRef::Null => Ok(None),
        ValueRef::Text(bytes) => std::str::from_utf8(bytes).map(Some).map_err(|err| {
            rusqlite::Error::FromSqlConversionFailure(
                idx,
                rusqlite::types::Type::Text,
                Box::new(err),
            )
        }),
        other => Err(rusqlite::Error::InvalidColumnType(
            idx,
            String::new(),
            other.data_type(),
        )),
    }
}

#[inline]
fn col_opt_i64(row: &rusqlite::Row<'_>, idx: usize) -> rusqlite::Result<Option<i64>> {
    match row.get_ref(idx)? {
        ValueRef::Null => Ok(None),
        ValueRef::Integer(v) => Ok(Some(v)),
        other => Err(rusqlite::Error::InvalidColumnType(
            idx,
            String::new(),
            other.data_type(),
        )),
    }
}

const SMALL_IN_BUCKET_COUNT: usize = 5; // buckets 4..=64 (2^2 .. 2^6)

fn small_bucket_slot(bucket: usize) -> usize {
    debug_assert!(bucket.is_power_of_two() && (4..=SMALL_SELECTION_THRESHOLD).contains(&bucket));
    (bucket.trailing_zeros() as usize) - 2
}

fn push_placeholders(out: &mut String, count: usize) {
    out.reserve(count.saturating_mul(2));
    for i in 0..count {
        if i > 0 {
            out.push(',');
        }
        out.push('?');
    }
}

fn small_ref_sql(worklist_some: bool, bucket: usize) -> &'static str {
    static WL: [OnceLock<String>; SMALL_IN_BUCKET_COUNT] =
        [const { OnceLock::new() }; SMALL_IN_BUCKET_COUNT];
    static NO_WL: [OnceLock<String>; SMALL_IN_BUCKET_COUNT] =
        [const { OnceLock::new() }; SMALL_IN_BUCKET_COUNT];
    let table = if worklist_some { &WL } else { &NO_WL };
    table[small_bucket_slot(bucket)]
        .get_or_init(|| {
            let mut sql = String::with_capacity(bucket * 2 + 256);
            sql.push_str("SELECT ");
            sql.push_str(SELECTION_REF_COLUMNS);
            sql.push_str(r#" FROM "tracks""#);
            if worklist_some {
                sql.push_str(
                    r#" INNER JOIN "worklist_tracks" "wt" ON "wt"."track_id" = "tracks"."id" AND "wt"."worklist_id" = ?"#,
                );
            }
            sql.push_str(r#" WHERE "tracks"."id" IN ("#);
            push_placeholders(&mut sql, bucket);
            sql.push(')');
            sql
        })
        .as_str()
}

fn encode_i64_json_array(ids: &[i64]) -> String {
    let mut buf: Vec<u8> = Vec::with_capacity(ids.len() * 7 + 2);
    buf.push(b'[');
    let mut tmp = [0_u8; 21];
    for (idx, &id) in ids.iter().enumerate() {
        if idx > 0 {
            buf.push(b',');
        }
        let negative = id < 0;
        let mut mag = id.unsigned_abs();
        let mut pos = tmp.len();
        loop {
            pos -= 1;
            tmp[pos] = b'0' + (mag % 10) as u8;
            mag /= 10;
            if mag == 0 {
                break;
            }
        }
        if negative {
            pos -= 1;
            tmp[pos] = b'-';
        }
        buf.extend_from_slice(&tmp[pos..]);
    }
    buf.push(b']');
    // SAFETY-FREE invariant: `buf` only contains ASCII `[`, `]`, `,`, `-`, and `'0'..='9'`.
    String::from_utf8(buf).expect("ASCII integer JSON array")
}

impl TextFieldAcc {
    #[inline]
    fn seed_param(&self) -> (i64, &str) {
        match self {
            Self::Unseen => unreachable!("TextFieldAcc::seed_param called while Unseen"),
            Self::AllEmpty => (1, ""),
            Self::AllSame(val) => (1, val.as_str()),
            Self::Mixed => (0, ""),
        }
    }

    #[inline]
    fn mark_mixed(&mut self) {
        *self = Self::Mixed;
    }
}

impl IntFieldAcc {
    #[inline]
    fn seed_param(&self) -> (i64, Option<i64>) {
        match self {
            Self::Unseen => unreachable!("IntFieldAcc::seed_param called while Unseen"),
            Self::AllEmpty => (1, None),
            Self::AllSame(val) => (1, Some(*val)),
            Self::Mixed => (0, None),
        }
    }

    #[inline]
    fn mark_mixed(&mut self) {
        *self = Self::Mixed;
    }
}

const FAST4_JSON_WL_SQL: &str = r#"
WITH "sel"("id") AS (SELECT "value" FROM json_each(?1))
SELECT "t"."container", COUNT(*), COALESCE(SUM("t"."duration_ms"), 0), SUM("t"."has_cover" != 0)
FROM "sel"
CROSS JOIN "tracks" "t" ON "t"."id" = "sel"."id"
CROSS JOIN "worklist_tracks" "wt" ON "wt"."worklist_id" = ?2 AND "wt"."track_id" = "t"."id"
GROUP BY "t"."container"
"#;

const FAST4_JSON_NO_WL_SQL: &str = r#"
WITH "sel"("id") AS (SELECT "value" FROM json_each(?1))
SELECT "t"."container", COUNT(*), COALESCE(SUM("t"."duration_ms"), 0), SUM("t"."has_cover" != 0)
FROM "sel"
CROSS JOIN "tracks" "t" ON "t"."id" = "sel"."id"
GROUP BY "t"."container"
"#;

const SHORT_CIRCUIT_EQ_JSON_WL_SQL: &str = r#"
WITH "sel"("id") AS (SELECT "value" FROM json_each(?1))
SELECT
  "t"."container",
  COUNT(*),
  COALESCE(SUM("t"."duration_ms"), 0),
  SUM("t"."has_cover" != 0),
  MAX(?3  AND ("t"."has_cover" = 0 OR "t"."cover_hash" IS NOT ?4)),
  MAX(?5  AND COALESCE("t"."title", '') != ?6),
  MAX(?7  AND COALESCE("t"."artist", '') != ?8),
  MAX(?9  AND COALESCE("t"."album", '') != ?10),
  MAX(?11 AND COALESCE("t"."album_artist", '') != ?12),
  MAX(?13 AND COALESCE("t"."genre", '') != ?14),
  MAX(?15 AND COALESCE("t"."comment", '') != ?16),
  MAX(?17 AND "t"."year" IS NOT ?18),
  MAX(?19 AND "t"."track_no" IS NOT ?20),
  MAX(?21 AND "t"."disc_no" IS NOT ?22)
FROM "sel"
CROSS JOIN "tracks" "t" ON "t"."id" = "sel"."id"
CROSS JOIN "worklist_tracks" "wt" ON "wt"."worklist_id" = ?2 AND "wt"."track_id" = "t"."id"
GROUP BY "t"."container"
"#;

const SHORT_CIRCUIT_EQ_JSON_NO_WL_SQL: &str = r#"
WITH "sel"("id") AS (SELECT "value" FROM json_each(?1))
SELECT
  "t"."container",
  COUNT(*),
  COALESCE(SUM("t"."duration_ms"), 0),
  SUM("t"."has_cover" != 0),
  MAX(?2  AND ("t"."has_cover" = 0 OR "t"."cover_hash" IS NOT ?3)),
  MAX(?4  AND COALESCE("t"."title", '') != ?5),
  MAX(?6  AND COALESCE("t"."artist", '') != ?7),
  MAX(?8  AND COALESCE("t"."album", '') != ?9),
  MAX(?10 AND COALESCE("t"."album_artist", '') != ?11),
  MAX(?12 AND COALESCE("t"."genre", '') != ?13),
  MAX(?14 AND COALESCE("t"."comment", '') != ?15),
  MAX(?16 AND "t"."year" IS NOT ?17),
  MAX(?18 AND "t"."track_no" IS NOT ?19),
  MAX(?20 AND "t"."disc_no" IS NOT ?21)
FROM "sel"
CROSS JOIN "tracks" "t" ON "t"."id" = "sel"."id"
GROUP BY "t"."container"
"#;

struct SelectionSummaryAcc {
    count: i64,
    total_duration_ms: i64,
    containers: Vec<(String, i64)>,
    covered_count: i64,
    sample_track_id: Option<i64>,
    common_cover_hash: Option<Option<String>>,
    cover_hash_active: bool,
    active_fields: u16,
    f_title: TextFieldAcc,
    f_artist: TextFieldAcc,
    f_album: TextFieldAcc,
    f_album_artist: TextFieldAcc,
    f_genre: TextFieldAcc,
    f_comment: TextFieldAcc,
    f_year: IntFieldAcc,
    f_track_no: IntFieldAcc,
    f_disc_no: IntFieldAcc,
}

impl Default for SelectionSummaryAcc {
    fn default() -> Self {
        Self {
            count: 0,
            total_duration_ms: 0,
            containers: Vec::with_capacity(6),
            covered_count: 0,
            sample_track_id: None,
            common_cover_hash: None,
            cover_hash_active: true,
            active_fields: ALL_FIELD_BITS,
            f_title: TextFieldAcc::default(),
            f_artist: TextFieldAcc::default(),
            f_album: TextFieldAcc::default(),
            f_album_artist: TextFieldAcc::default(),
            f_genre: TextFieldAcc::default(),
            f_comment: TextFieldAcc::default(),
            f_year: IntFieldAcc::default(),
            f_track_no: IntFieldAcc::default(),
            f_disc_no: IntFieldAcc::default(),
        }
    }
}

impl SelectionSummaryAcc {
    #[inline]
    fn add_container(&mut self, container: &str, delta: i64) {
        if let Some((_, slot)) = self.containers.iter_mut().find(|(k, _)| k == container) {
            *slot += delta;
        } else {
            self.containers.push((container.to_owned(), delta));
        }
    }

    fn observe_ref_batch(
        &mut self,
        conn: &Connection,
        worklist_id: Option<i64>,
        slice: &[i64],
    ) -> DbResult<usize> {
        let bucket = selection_in_bucket(slice.len());
        let mut stmt = conn.prepare_cached(small_ref_sql(worklist_id.is_some(), bucket))?;
        let pad_id = slice[0];
        let pad_len = bucket - slice.len();
        let id_iter = slice
            .iter()
            .copied()
            .chain(std::iter::repeat_n(pad_id, pad_len));
        let mut rows = if let Some(wl_id) = worklist_id {
            stmt.query(rusqlite::params_from_iter(
                std::iter::once(wl_id).chain(id_iter),
            ))?
        } else {
            stmt.query(rusqlite::params_from_iter(id_iter))?
        };

        let mut best_cover_pos = usize::MAX;
        let mut rows_read = 0_usize;
        while let Some(row) = rows.next()? {
            rows_read += 1;
            let id: i64 = row.get(0)?;
            let duration_ms: i64 = row.get(1)?;
            let container_str = col_opt_str(row, 2)?.unwrap_or("");
            let has_cover = row.get::<_, i64>(3)? != 0;

            self.count += 1;
            self.total_duration_ms += duration_ms;
            self.add_container(container_str, 1);

            if has_cover {
                self.covered_count += 1;
                if best_cover_pos > 0 {
                    // Only search up to `best_cover_pos` since anything later cannot beat it.
                    if let Some(pos) = slice[..best_cover_pos.min(slice.len())]
                        .iter()
                        .position(|&x| x == id)
                    {
                        best_cover_pos = pos;
                        self.sample_track_id = Some(id);
                    }
                }
                if self.cover_hash_active {
                    let hash_ref = col_opt_str(row, 4)?.filter(|h| !h.is_empty());
                    match &self.common_cover_hash {
                        None => {
                            self.common_cover_hash = Some(hash_ref.map(str::to_owned));
                            if hash_ref.is_none() {
                                self.cover_hash_active = false;
                            }
                        }
                        Some(Some(expected)) => {
                            if hash_ref != Some(expected.as_str()) {
                                self.common_cover_hash = Some(None);
                                self.cover_hash_active = false;
                            }
                        }
                        Some(None) => {
                            self.cover_hash_active = false;
                        }
                    }
                }
            } else if self.cover_hash_active {
                // At least one track lacks cover -> `cover_kind` cannot be `Same`.
                self.common_cover_hash = Some(None);
                self.cover_hash_active = false;
            }

            if self.active_fields != 0 {
                if (self.active_fields & BIT_TITLE) != 0
                    && self.f_title.observe_ref(col_opt_str(row, 5)?)
                {
                    self.active_fields &= !BIT_TITLE;
                }
                if (self.active_fields & BIT_ARTIST) != 0
                    && self.f_artist.observe_ref(col_opt_str(row, 6)?)
                {
                    self.active_fields &= !BIT_ARTIST;
                }
                if (self.active_fields & BIT_ALBUM) != 0
                    && self.f_album.observe_ref(col_opt_str(row, 7)?)
                {
                    self.active_fields &= !BIT_ALBUM;
                }
                if (self.active_fields & BIT_ALBUM_ARTIST) != 0
                    && self.f_album_artist.observe_ref(col_opt_str(row, 8)?)
                {
                    self.active_fields &= !BIT_ALBUM_ARTIST;
                }
                if (self.active_fields & BIT_GENRE) != 0
                    && self.f_genre.observe_ref(col_opt_str(row, 9)?)
                {
                    self.active_fields &= !BIT_GENRE;
                }
                if (self.active_fields & BIT_COMMENT) != 0
                    && self.f_comment.observe_ref(col_opt_str(row, 10)?)
                {
                    self.active_fields &= !BIT_COMMENT;
                }
                if (self.active_fields & BIT_YEAR) != 0
                    && self.f_year.observe(col_opt_i64(row, 11)?)
                {
                    self.active_fields &= !BIT_YEAR;
                }
                if (self.active_fields & BIT_TRACK_NO) != 0
                    && self.f_track_no.observe(col_opt_i64(row, 12)?)
                {
                    self.active_fields &= !BIT_TRACK_NO;
                }
                if (self.active_fields & BIT_DISC_NO) != 0
                    && self.f_disc_no.observe(col_opt_i64(row, 13)?)
                {
                    self.active_fields &= !BIT_DISC_NO;
                }
            }
        }
        Ok(rows_read)
    }

    fn finish(self) -> SelectionSummary {
        if self.count == 0 {
            return empty_selection_summary();
        }
        let cover_kind = if self.covered_count == 0 {
            SelectionCoverKind::None
        } else if self.covered_count == self.count
            && matches!(self.common_cover_hash, Some(Some(_)))
        {
            SelectionCoverKind::Same
        } else {
            SelectionCoverKind::Mixed
        };

        let mut shared_fields = BTreeMap::new();
        shared_fields.insert("title".to_owned(), self.f_title.finish());
        shared_fields.insert("artist".to_owned(), self.f_artist.finish());
        shared_fields.insert("album".to_owned(), self.f_album.finish());
        shared_fields.insert("albumArtist".to_owned(), self.f_album_artist.finish());
        shared_fields.insert("genre".to_owned(), self.f_genre.finish());
        shared_fields.insert("comment".to_owned(), self.f_comment.finish());
        shared_fields.insert("year".to_owned(), self.f_year.finish());
        shared_fields.insert("trackNo".to_owned(), self.f_track_no.finish());
        shared_fields.insert("discNo".to_owned(), self.f_disc_no.finish());

        SelectionSummary {
            count: self.count,
            total_duration_ms: self.total_duration_ms,
            by_container: self.containers.into_iter().collect(),
            cover: SelectionCoverSummary {
                kind: cover_kind,
                sample_track_id: self.sample_track_id,
                preview_url: self
                    .sample_track_id
                    .map(|id| format!("mm-media://cover/{id}")),
            },
            shared_fields,
        }
    }
}

pub(crate) fn summarize_selection_on_conn(
    conn: &Connection,
    telemetry: &InvocationMetricsRegistry,
    worklist_id: Option<i64>,
    track_ids: &[i64],
) -> DbResult<SelectionSummary> {
    if let Some(wl_id) = worklist_id {
        let mut exists_stmt =
            conn.prepare_cached(r#"SELECT 1 FROM "worklists" WHERE "id" = ?1 LIMIT 1"#)?;
        let found: Option<i64> = exists_stmt
            .query_row([wl_id], |row| row.get(0))
            .optional()?;
        telemetry.record_db_query(usize::from(found.is_some()));
        if found.is_none() {
            return Err(DatabaseError::not_found(format!(
                "Worklist {wl_id} not found"
            )));
        }
    }

    if track_ids.is_empty() {
        return Ok(empty_selection_summary());
    }

    let unique = mm_core::dedup_ids(track_ids);
    if unique.len() <= SMALL_SELECTION_THRESHOLD {
        let mut acc = SelectionSummaryAcc::default();
        let rows_read = acc.observe_ref_batch(conn, worklist_id, &unique)?;
        telemetry.record_db_query(rows_read);
        Ok(acc.finish())
    } else {
        summarize_large_grouped_pass(conn, telemetry, worklist_id, &unique)
    }
}

fn selection_in_bucket(len: usize) -> usize {
    len.next_power_of_two().clamp(4, SMALL_SELECTION_THRESHOLD)
}

fn summarize_large_grouped_pass(
    conn: &Connection,
    telemetry: &InvocationMetricsRegistry,
    worklist_id: Option<i64>,
    unique: &[i64],
) -> DbResult<SelectionSummary> {
    let mut acc = SelectionSummaryAcc::default();
    // Probe a tiny prefix first so Mixed fields (and sample_track_id) settle and every field leaves Unseen.
    let mut offset = 0_usize;
    let mut probe_len = 16_usize;
    while offset < unique.len() && acc.count == 0 {
        let end = (offset + probe_len).min(unique.len());
        acc.observe_ref_batch(conn, worklist_id, &unique[offset..end])?;
        offset = end;
        probe_len = (probe_len * 2).min(SMALL_SELECTION_THRESHOLD);
    }

    if offset < unique.len() {
        let remaining = &unique[offset..];
        let ids_json = encode_i64_json_array(remaining);
        if acc.active_fields == 0 && !acc.cover_hash_active {
            let sql = if worklist_id.is_some() {
                FAST4_JSON_WL_SQL
            } else {
                FAST4_JSON_NO_WL_SQL
            };
            let mut stmt = conn.prepare_cached(sql)?;
            let mut rows = if let Some(wl_id) = worklist_id {
                stmt.query((&ids_json, wl_id))?
            } else {
                stmt.query([&ids_json])?
            };
            while let Some(row) = rows.next()? {
                let container = col_opt_str(row, 0)?.unwrap_or("");
                let g_count: i64 = row.get(1)?;
                let g_dur: i64 = row.get(2)?;
                let g_cov: i64 = row.get(3)?;
                acc.count += g_count;
                acc.total_duration_ms += g_dur;
                acc.covered_count += g_cov;
                acc.add_container(container, g_count);
            }
        } else {
            let (c_flag, c_expected): (i64, &str) = if acc.cover_hash_active {
                match &acc.common_cover_hash {
                    Some(Some(expected)) => (1, expected.as_str()),
                    _ => (0, ""),
                }
            } else {
                (0, "")
            };
            let (t_flag, t_exp) = acc.f_title.seed_param();
            let (ar_flag, ar_exp) = acc.f_artist.seed_param();
            let (al_flag, al_exp) = acc.f_album.seed_param();
            let (aa_flag, aa_exp) = acc.f_album_artist.seed_param();
            let (g_flag, g_exp) = acc.f_genre.seed_param();
            let (cm_flag, cm_exp) = acc.f_comment.seed_param();
            let (y_flag, y_exp) = acc.f_year.seed_param();
            let (tn_flag, tn_exp) = acc.f_track_no.seed_param();
            let (dn_flag, dn_exp) = acc.f_disc_no.seed_param();

            let mut mismatch_mask = 0_u16;
            let sql = if worklist_id.is_some() {
                SHORT_CIRCUIT_EQ_JSON_WL_SQL
            } else {
                SHORT_CIRCUIT_EQ_JSON_NO_WL_SQL
            };
            let mut stmt = conn.prepare_cached(sql)?;
            let mut rows = if let Some(wl_id) = worklist_id {
                stmt.query(rusqlite::params![
                    &ids_json, wl_id, c_flag, c_expected, t_flag, t_exp, ar_flag, ar_exp, al_flag,
                    al_exp, aa_flag, aa_exp, g_flag, g_exp, cm_flag, cm_exp, y_flag, y_exp,
                    tn_flag, tn_exp, dn_flag, dn_exp
                ])?
            } else {
                stmt.query(rusqlite::params![
                    &ids_json, c_flag, c_expected, t_flag, t_exp, ar_flag, ar_exp, al_flag, al_exp,
                    aa_flag, aa_exp, g_flag, g_exp, cm_flag, cm_exp, y_flag, y_exp, tn_flag,
                    tn_exp, dn_flag, dn_exp
                ])?
            };
            while let Some(row) = rows.next()? {
                let container = col_opt_str(row, 0)?.unwrap_or("");
                let g_count: i64 = row.get(1)?;
                let g_dur: i64 = row.get(2)?;
                let g_cov: i64 = row.get(3)?;
                acc.count += g_count;
                acc.total_duration_ms += g_dur;
                acc.covered_count += g_cov;
                acc.add_container(container, g_count);

                if c_flag != 0 && row.get::<_, i64>(4)? != 0 {
                    mismatch_mask |= 1 << 9;
                }
                if t_flag != 0 && row.get::<_, i64>(5)? != 0 {
                    mismatch_mask |= BIT_TITLE;
                }
                if ar_flag != 0 && row.get::<_, i64>(6)? != 0 {
                    mismatch_mask |= BIT_ARTIST;
                }
                if al_flag != 0 && row.get::<_, i64>(7)? != 0 {
                    mismatch_mask |= BIT_ALBUM;
                }
                if aa_flag != 0 && row.get::<_, i64>(8)? != 0 {
                    mismatch_mask |= BIT_ALBUM_ARTIST;
                }
                if g_flag != 0 && row.get::<_, i64>(9)? != 0 {
                    mismatch_mask |= BIT_GENRE;
                }
                if cm_flag != 0 && row.get::<_, i64>(10)? != 0 {
                    mismatch_mask |= BIT_COMMENT;
                }
                if y_flag != 0 && row.get::<_, i64>(11)? != 0 {
                    mismatch_mask |= BIT_YEAR;
                }
                if tn_flag != 0 && row.get::<_, i64>(12)? != 0 {
                    mismatch_mask |= BIT_TRACK_NO;
                }
                if dn_flag != 0 && row.get::<_, i64>(13)? != 0 {
                    mismatch_mask |= BIT_DISC_NO;
                }
            }

            if (mismatch_mask & (1 << 9)) != 0 {
                acc.common_cover_hash = Some(None);
                acc.cover_hash_active = false;
            }
            if (mismatch_mask & BIT_TITLE) != 0 {
                acc.f_title.mark_mixed();
            }
            if (mismatch_mask & BIT_ARTIST) != 0 {
                acc.f_artist.mark_mixed();
            }
            if (mismatch_mask & BIT_ALBUM) != 0 {
                acc.f_album.mark_mixed();
            }
            if (mismatch_mask & BIT_ALBUM_ARTIST) != 0 {
                acc.f_album_artist.mark_mixed();
            }
            if (mismatch_mask & BIT_GENRE) != 0 {
                acc.f_genre.mark_mixed();
            }
            if (mismatch_mask & BIT_COMMENT) != 0 {
                acc.f_comment.mark_mixed();
            }
            if (mismatch_mask & BIT_YEAR) != 0 {
                acc.f_year.mark_mixed();
            }
            if (mismatch_mask & BIT_TRACK_NO) != 0 {
                acc.f_track_no.mark_mixed();
            }
            if (mismatch_mask & BIT_DISC_NO) != 0 {
                acc.f_disc_no.mark_mixed();
            }
        }

        if acc.covered_count > 0 && acc.sample_track_id.is_none() {
            acc.sample_track_id = find_first_covered_track_id(conn, worklist_id, &ids_json)?;
        }
    }
    telemetry.record_db_query(usize::try_from(acc.count).unwrap_or(usize::MAX));

    Ok(acc.finish())
}

fn find_first_covered_track_id(
    conn: &Connection,
    worklist_id: Option<i64>,
    ids_json: &str,
) -> DbResult<Option<i64>> {
    const WL_SQL: &str = r#"
        WITH "sel"("ord", "id") AS (SELECT "key", "value" FROM json_each(?1))
        SELECT "t"."id"
        FROM "sel"
        CROSS JOIN "tracks" "t" ON "t"."id" = "sel"."id"
        CROSS JOIN "worklist_tracks" "wt" ON "wt"."worklist_id" = ?2 AND "wt"."track_id" = "t"."id"
        WHERE "t"."has_cover" != 0
        ORDER BY CAST("sel"."ord" AS INTEGER) ASC
        LIMIT 1
    "#;
    const NO_WL_SQL: &str = r#"
        WITH "sel"("ord", "id") AS (SELECT "key", "value" FROM json_each(?1))
        SELECT "t"."id"
        FROM "sel"
        CROSS JOIN "tracks" "t" ON "t"."id" = "sel"."id"
        WHERE "t"."has_cover" != 0
        ORDER BY CAST("sel"."ord" AS INTEGER) ASC
        LIMIT 1
    "#;
    let mut stmt = conn.prepare_cached(if worklist_id.is_some() {
        WL_SQL
    } else {
        NO_WL_SQL
    })?;
    let found = if let Some(wl_id) = worklist_id {
        stmt.query_row((ids_json, wl_id), |row| row.get(0))
            .optional()?
    } else {
        stmt.query_row([ids_json], |row| row.get(0)).optional()?
    };
    Ok(found)
}

/// The chunked `IN (…)` summarizer `mm-db` used before the fast path moved here; kept as the
/// oracle the fast path is compared with.
#[cfg(test)]
mod reference {
    use std::collections::{BTreeMap, HashMap};

    use mm_core::{
        InvocationMetricsRegistry, SelectionCoverKind, SelectionCoverSummary, SelectionSharedField,
        SelectionSummary,
    };
    use rusqlite::{Connection, OptionalExtension};

    use crate::library_repo::{flag, placeholders};
    use crate::schema::{DatabaseError, DbResult};

    const TRACK_SELECTION_SELECT: &str = r#"
    "tracks"."id", "tracks"."duration_ms", "tracks"."container", "tracks"."has_cover", "tracks"."cover_hash",
    "tracks"."title", "tracks"."artist", "tracks"."album", "tracks"."album_artist", "tracks"."genre",
    "tracks"."comment", "tracks"."year", "tracks"."track_no", "tracks"."disc_no"
    "#;

    #[derive(Default)]
    enum TextFieldAcc {
        #[default]
        Unseen,
        AllEmpty,
        AllSame(String),
        Mixed,
    }

    impl TextFieldAcc {
        #[inline]
        fn observe(&mut self, value: Option<&str>) {
            let s = value.unwrap_or("");
            match self {
                Self::Unseen => {
                    if s.is_empty() {
                        *self = Self::AllEmpty;
                    } else {
                        *self = Self::AllSame(s.to_owned());
                    }
                }
                Self::AllEmpty => {
                    if !s.is_empty() {
                        *self = Self::Mixed;
                    }
                }
                Self::AllSame(first) => {
                    if s != first {
                        *self = Self::Mixed;
                    }
                }
                Self::Mixed => {}
            }
        }

        fn finish(self) -> SelectionSharedField {
            match self {
                Self::Unseen | Self::AllEmpty => SelectionSharedField::Empty,
                Self::AllSame(value) => SelectionSharedField::Same { value },
                Self::Mixed => SelectionSharedField::Mixed,
            }
        }
    }

    #[derive(Default)]
    enum IntFieldAcc {
        #[default]
        Unseen,
        AllEmpty,
        AllSame(i64),
        Mixed,
    }

    impl IntFieldAcc {
        #[inline]
        fn observe(&mut self, value: Option<i64>) {
            match (&*self, value) {
                (Self::Unseen, None) => *self = Self::AllEmpty,
                (Self::Unseen, Some(v)) => *self = Self::AllSame(v),
                (Self::AllEmpty, None) => {}
                (Self::AllEmpty, Some(_)) => *self = Self::Mixed,
                (Self::AllSame(first), Some(v)) if *first == v => {}
                (Self::AllSame(_), _) => *self = Self::Mixed,
                (Self::Mixed, _) => {}
            }
        }

        fn finish(self) -> SelectionSharedField {
            match self {
                Self::Unseen | Self::AllEmpty => SelectionSharedField::Empty,
                Self::AllSame(value) => SelectionSharedField::Same {
                    value: value.to_string(),
                },
                Self::Mixed => SelectionSharedField::Mixed,
            }
        }
    }

    fn empty_selection_summary() -> SelectionSummary {
        SelectionSummary {
            count: 0,
            total_duration_ms: 0,
            by_container: BTreeMap::new(),
            cover: SelectionCoverSummary {
                kind: SelectionCoverKind::None,
                sample_track_id: None,
                preview_url: None,
            },
            shared_fields: BTreeMap::new(),
        }
    }

    pub(super) fn summarize(
        conn: &Connection,
        telemetry: &InvocationMetricsRegistry,
        worklist_id: Option<i64>,
        track_ids: &[i64],
    ) -> DbResult<SelectionSummary> {
        if let Some(wl_id) = worklist_id {
            let mut exists_stmt =
                conn.prepare_cached(r#"SELECT 1 FROM "worklists" WHERE "id" = ?1 LIMIT 1"#)?;
            let found: Option<i64> = exists_stmt
                .query_row([wl_id], |row| row.get(0))
                .optional()?;
            telemetry.record_db_query(usize::from(found.is_some()));
            if found.is_none() {
                return Err(DatabaseError::not_found(format!(
                    "Worklist {wl_id} not found"
                )));
            }
        }

        if track_ids.is_empty() {
            return Ok(empty_selection_summary());
        }

        let mut pos_by_id = HashMap::with_capacity(track_ids.len());
        let mut unique = Vec::with_capacity(track_ids.len());
        for &id in track_ids {
            let next_pos = unique.len();
            if pos_by_id.entry(id).or_insert(next_pos) == &next_pos {
                unique.push(id);
            }
        }

        let mut count = 0_i64;
        let mut total_duration_ms = 0_i64;
        let mut by_container: BTreeMap<String, i64> = BTreeMap::new();
        let mut covered_count = 0_i64;
        let mut best_cover_pos = usize::MAX;
        let mut sample_track_id: Option<i64> = None;
        let mut common_cover_hash: Option<Option<String>> = None; // None = no cover yet, Some(Some(h)) = all same hash, Some(None) = mixed/missing hash

        let mut f_title = TextFieldAcc::default();
        let mut f_artist = TextFieldAcc::default();
        let mut f_album = TextFieldAcc::default();
        let mut f_album_artist = TextFieldAcc::default();
        let mut f_genre = TextFieldAcc::default();
        let mut f_comment = TextFieldAcc::default();
        let mut f_year = IntFieldAcc::default();
        let mut f_track_no = IntFieldAcc::default();
        let mut f_disc_no = IntFieldAcc::default();

        for chunk in unique.chunks(500) {
            let sql = if worklist_id.is_some() {
                format!(
                    r#"SELECT {TRACK_SELECTION_SELECT}
                       FROM "tracks"
                       INNER JOIN "worklist_tracks" "wt"
                         ON "wt"."track_id" = "tracks"."id" AND "wt"."worklist_id" = ?
                       WHERE "tracks"."id" IN ({})"#,
                    placeholders(chunk.len())
                )
            } else {
                format!(
                    r#"SELECT {TRACK_SELECTION_SELECT} FROM "tracks" WHERE "tracks"."id" IN ({})"#,
                    placeholders(chunk.len())
                )
            };
            let mut stmt = conn.prepare_cached(&sql)?;
            let mut observe_row = |row: &rusqlite::Row<'_>| -> rusqlite::Result<()> {
                let id: i64 = row.get(0)?;
                let duration_ms: i64 = row.get(1)?;
                let container: String = row.get(2)?;
                let has_cover = flag(row.get(3)?);
                let cover_hash: Option<String> = row.get(4)?;
                let title: Option<String> = row.get(5)?;
                let artist: Option<String> = row.get(6)?;
                let album: Option<String> = row.get(7)?;
                let album_artist: Option<String> = row.get(8)?;
                let genre: Option<String> = row.get(9)?;
                let comment: Option<String> = row.get(10)?;
                let year: Option<i64> = row.get(11)?;
                let track_no: Option<i64> = row.get(12)?;
                let disc_no: Option<i64> = row.get(13)?;

                count += 1;
                total_duration_ms += duration_ms;
                if let Some(slot) = by_container.get_mut(&container) {
                    *slot += 1;
                } else {
                    by_container.insert(container, 1);
                }

                if has_cover {
                    covered_count += 1;
                    if let Some(&pos) = pos_by_id.get(&id)
                        && pos < best_cover_pos
                    {
                        best_cover_pos = pos;
                        sample_track_id = Some(id);
                    }
                    match &common_cover_hash {
                        None => {
                            common_cover_hash = Some(cover_hash.filter(|h| !h.is_empty()));
                        }
                        Some(Some(expected)) => {
                            if cover_hash.as_deref() != Some(expected.as_str()) {
                                common_cover_hash = Some(None);
                            }
                        }
                        Some(None) => {}
                    }
                }

                f_title.observe(title.as_deref());
                f_artist.observe(artist.as_deref());
                f_album.observe(album.as_deref());
                f_album_artist.observe(album_artist.as_deref());
                f_genre.observe(genre.as_deref());
                f_comment.observe(comment.as_deref());
                f_year.observe(year);
                f_track_no.observe(track_no);
                f_disc_no.observe(disc_no);
                Ok(())
            };

            let mut chunk_rows = 0usize;
            if let Some(wl_id) = worklist_id {
                let params_iter = std::iter::once(&wl_id).chain(chunk.iter());
                let mut rows = stmt.query(rusqlite::params_from_iter(params_iter))?;
                while let Some(row) = rows.next()? {
                    observe_row(row)?;
                    chunk_rows += 1;
                }
            } else {
                let mut rows = stmt.query(rusqlite::params_from_iter(chunk.iter()))?;
                while let Some(row) = rows.next()? {
                    observe_row(row)?;
                    chunk_rows += 1;
                }
            }
            telemetry.record_db_query(chunk_rows);
        }

        if count == 0 {
            return Ok(empty_selection_summary());
        }

        let cover_kind = if covered_count == 0 {
            SelectionCoverKind::None
        } else if covered_count == count && matches!(common_cover_hash, Some(Some(_))) {
            SelectionCoverKind::Same
        } else {
            SelectionCoverKind::Mixed
        };

        let mut shared_fields = BTreeMap::new();
        shared_fields.insert("title".to_owned(), f_title.finish());
        shared_fields.insert("artist".to_owned(), f_artist.finish());
        shared_fields.insert("album".to_owned(), f_album.finish());
        shared_fields.insert("albumArtist".to_owned(), f_album_artist.finish());
        shared_fields.insert("genre".to_owned(), f_genre.finish());
        shared_fields.insert("comment".to_owned(), f_comment.finish());
        shared_fields.insert("year".to_owned(), f_year.finish());
        shared_fields.insert("trackNo".to_owned(), f_track_no.finish());
        shared_fields.insert("discNo".to_owned(), f_disc_no.finish());

        Ok(SelectionSummary {
            count,
            total_duration_ms,
            by_container,
            cover: SelectionCoverSummary {
                kind: cover_kind,
                sample_track_id,
                preview_url: sample_track_id.map(|id| format!("mm-media://cover/{id}")),
            },
            shared_fields,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{LibraryDatabase, LibraryRepository, NewTrack};

    fn worklist_selection_summary(
        repo: &LibraryRepository,
        worklist_id: i64,
        track_ids: &[i64],
    ) -> DbResult<SelectionSummary> {
        repo.summarize_worklist_selection(worklist_id, track_ids)
    }

    fn selection_summary(
        repo: &LibraryRepository,
        track_ids: &[i64],
    ) -> DbResult<SelectionSummary> {
        repo.summarize_selection(track_ids)
    }

    fn reference_summary(
        repo: &LibraryRepository,
        worklist_id: Option<i64>,
        track_ids: &[i64],
    ) -> SelectionSummary {
        let telemetry = repo.handle().telemetry();
        repo.handle()
            .with_read(|conn| reference::summarize(conn, telemetry, worklist_id, track_ids))
            .unwrap()
    }

    #[test]
    fn selection_summary_matches_the_chunked_reference_across_edge_cases() {
        let db = LibraryDatabase::open_in_memory().unwrap();
        let repo = LibraryRepository::new(db.clone());
        let wl = db.default_worklist_id();
        let other_wl = repo.create_worklist("Other", None).unwrap().id;

        let mk = |idx: usize,
                  container: &str,
                  title: Option<&str>,
                  artist: Option<&str>,
                  genre: Option<&str>,
                  year: Option<i64>,
                  has_cover: bool,
                  cover_hash: Option<&str>| NewTrack {
            path: format!("/lib/{idx}.{container}"),
            track_key: format!("file:/lib/{idx}.{container}"),
            cue_path: None,
            cue_track_no: None,
            cue_start_ms: None,
            cue_end_ms: None,
            size: 1_000 + idx as i64,
            mtime: 100,
            container: container.to_owned(),
            codec: container.to_owned(),
            duration_ms: 10_000 + idx as i64 * 100,
            bitrate: Some(320),
            sample_rate: Some(44_100),
            channels: Some(2),
            bit_depth: Some(16),
            title: title.map(str::to_owned),
            artist: artist.map(str::to_owned),
            album: Some("".to_owned()),
            album_artist: None,
            genre: genre.map(str::to_owned),
            year,
            track_no: Some(0),
            track_total: None,
            disc_no: Some(1),
            disc_total: None,
            comment: Some("Note".to_owned()),
            has_cover,
            cover_hash: cover_hash.map(str::to_owned),
            tags: BTreeMap::new(),
            writable: true,
            scan_error: None,
        };

        let mut tracks = vec![
            mk(
                0,
                "flac",
                Some("A"),
                Some(""),
                Some("Jazz"),
                Some(0),
                false,
                None,
            ),
            mk(
                1,
                "flac",
                Some("B"),
                None,
                Some("Jazz"),
                Some(0),
                true,
                Some("h1"),
            ),
            mk(
                2,
                "mp3",
                Some("A"),
                Some(""),
                Some("Jazz"),
                Some(0),
                true,
                Some("h1"),
            ),
            mk(
                3,
                "mp3",
                Some(""),
                Some("X"),
                Some("Rock"),
                None,
                true,
                Some(""),
            ),
        ];
        // Add > 64 tracks to exercise large grouped SQL path as well:
        for idx in 4..140 {
            tracks.push(mk(
                idx,
                if idx % 2 == 0 { "flac" } else { "mp3" },
                Some(&format!("T{idx}")),
                Some("Artist"),
                Some("Jazz"),
                Some(2020),
                idx % 3 != 0,
                if idx % 3 != 0 { Some("h_same") } else { None },
            ));
        }

        let report = repo.upsert_tracks(&tracks).unwrap();
        let ids: Vec<i64> = (0..140)
            .map(|i| {
                let c = if i == 0 || i == 1 || (i >= 4 && i % 2 == 0) {
                    "flac"
                } else {
                    "mp3"
                };
                report.track_ids_by_key[&format!("file:/lib/{i}.{c}")]
            })
            .collect();
        repo.add_tracks_to_worklist(wl, &ids).unwrap();
        repo.add_tracks_to_worklist(other_wl, &[ids[1], ids[2]])
            .unwrap();

        // Check empty, missing worklist, small, duplicate, reversed, mixed cover hash, empty string vs null, large (>64):
        assert_eq!(
            worklist_selection_summary(&repo, wl, &[]).unwrap(),
            reference_summary(&repo, Some(wl), &[])
        );
        assert!(worklist_selection_summary(&repo, 999_999, &[]).is_err());

        for subset in [
            vec![ids[0]],
            vec![ids[0], ids[1], ids[2], ids[0]],
            vec![ids[2], ids[1], ids[0]],
            vec![ids[0], ids[1], ids[3]],
            vec![ids[1], ids[2]],
            vec![ids[0], 999_999],
            vec![999_999],
            ids.clone(),
            ids.iter().rev().copied().collect(),
        ] {
            assert_eq!(
                worklist_selection_summary(&repo, wl, &subset).unwrap(),
                reference_summary(&repo, Some(wl), &subset),
                "worklist summary mismatch for subset len {}",
                subset.len()
            );
            assert_eq!(
                worklist_selection_summary(&repo, other_wl, &subset).unwrap(),
                reference_summary(&repo, Some(other_wl), &subset),
                "other_wl summary mismatch for subset len {}",
                subset.len()
            );
            assert_eq!(
                selection_summary(&repo, &subset).unwrap(),
                reference_summary(&repo, None, &subset),
                "library summary mismatch for subset len {}",
                subset.len()
            );
        }

        // Verify trackNo=0 is treated as Same("0") and empty album "" + None albumArtist as Empty:
        let s012 = worklist_selection_summary(&repo, wl, &[ids[0], ids[1], ids[2]]).unwrap();
        assert_eq!(
            s012.shared_fields.get("trackNo"),
            Some(&SelectionSharedField::Same { value: "0".into() })
        );
        assert_eq!(
            s012.shared_fields.get("album"),
            Some(&SelectionSharedField::Empty)
        );
        assert_eq!(
            s012.shared_fields.get("artist"),
            Some(&SelectionSharedField::Empty)
        );
        assert_eq!(
            s012.shared_fields.get("year"),
            Some(&SelectionSharedField::Same { value: "0".into() })
        );
    }
}
