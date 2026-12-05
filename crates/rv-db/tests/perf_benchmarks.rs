//! 10,000-track SQLite performance benchmarks, EXPLAIN QUERY PLAN checks,
//! and telemetry snapshot verification for `mm-db`.
//!
//! The wall-clock scaling benchmarks here are ignored; `tests/complexity.rs` guards the
//! same paths in CI with deterministic SQLite instruction counts.

#[path = "support/assert_linear.rs"]
mod assert_linear;
#[path = "support/library_fixture.rs"]
mod library_fixture;

use assert_linear::{assert_linear, min_elapsed};
use library_fixture::make_tracks;
use rv_core::{
    LibraryFilters, LibraryQuery, ListField, MetricCategory, SearchColumn, SettingsKey,
    SettingsPatch, SortDir, SortField, SortSpec, ThemePreference,
};
use rv_db::{
    LibraryDatabase, LibraryRepository, MAX_QUERY_LIMIT, SettingsService, TrackQueryOptions,
};
use std::time::{Duration, Instant};

fn percentile_us(samples: &mut [u128], pct: usize) -> u128 {
    samples.sort_unstable();
    let idx = ((samples.len() - 1) * pct) / 100;
    samples[idx]
}

fn assert_library_scales(sizes: &[usize]) {
    let tracks = make_tracks(*sizes.last().expect("library sizes"));
    assert_linear(["bulk track insert", "LibraryQuery page"], sizes, |count| {
        let db = LibraryDatabase::open_in_memory().expect("memory database");
        let repo = LibraryRepository::new(db);
        let start = Instant::now();
        let inserted = repo.upsert_tracks(&tracks[..count]).expect("bulk insert");
        let insert_elapsed = start.elapsed();
        assert_eq!(inserted.inserted, count as i64);
        assert_eq!(inserted.updated, 0);

        let query = LibraryQuery {
            text: Some("Symphony".to_owned()),
            offset: Some((count / 10) as i64),
            limit: Some(100),
            ..LibraryQuery::default()
        };
        let query_elapsed = min_elapsed(|| {
            let start = Instant::now();
            let page = repo.query_tracks(&query).expect("query page");
            let elapsed = start.elapsed();
            assert_eq!(page.total, (count / 5) as i64);
            assert_eq!(page.rows.len(), 100);
            elapsed
        });
        [insert_elapsed, query_elapsed]
    });
}

#[test]
#[ignore = "benchmark: wall-clock scaling is too noisy on shared CI runners; \
            tests/complexity.rs guards this path with instruction counts"]
fn bulk_insert_and_library_query_scale_linearly() {
    assert_library_scales(&[1_000, 2_000, 5_000, 10_000]);
}

#[test]
#[ignore = "benchmark: nightly 100k-track wall-clock complexity regression"]
fn bulk_insert_and_library_query_scale_linearly_to_100k() {
    assert_library_scales(&[10_000, 20_000, 50_000, 100_000]);
}

#[test]
fn ten_thousand_track_hot_paths_query_plans_and_telemetry() {
    let dir = tempfile::tempdir().unwrap();
    let db_path = dir.path().join("bench.db");
    let db = LibraryDatabase::open(&db_path).unwrap();
    db.reset_telemetry();
    db.telemetry()
        .set_slow_call_threshold(Duration::from_millis(250));

    let repo = LibraryRepository::new(db.clone());
    let settings = SettingsService::new(db.clone());
    let tracks = make_tracks(10_000);

    // 1. 10k initial insert + 10k idempotent update
    let t0 = Instant::now();
    let report = repo.upsert_tracks(&tracks).unwrap();
    let insert_us = t0.elapsed().as_micros();
    assert_eq!(report.inserted, 10_000);
    assert_eq!(report.updated, 0);

    let t0 = Instant::now();
    let report2 = repo.upsert_tracks(&tracks).unwrap();
    let update_us = t0.elapsed().as_micros();
    assert_eq!(report2.inserted, 0);
    assert_eq!(report2.updated, 10_000);

    let wl_id = db.default_worklist_id();
    let all_ids: Vec<i64> = report.track_ids_by_key.values().copied().collect();

    let t0 = Instant::now();
    let added = repo.add_tracks_to_worklist(wl_id, &all_ids).unwrap();
    let wl_add_us = t0.elapsed().as_micros();
    assert_eq!(added, 10_000);

    // 2. FTS5 trigram search (all columns + scoped column + pagination)
    let fts_query = LibraryQuery {
        text: Some("Symphony".to_owned()),
        limit: Some(100),
        ..LibraryQuery::default()
    };
    let mut fts_samples = Vec::with_capacity(30);
    for _ in 0..30 {
        let s = Instant::now();
        let page = repo.query_tracks(&fts_query).unwrap();
        assert_eq!(page.total, 2000);
        assert_eq!(page.rows.len(), 100);
        fts_samples.push(s.elapsed().as_micros());
    }
    let fts_page_2 = repo
        .query_tracks(&LibraryQuery {
            text: Some("Symphony".to_owned()),
            search_fields: Some(vec![SearchColumn::Title]),
            offset: Some(1950),
            limit: Some(100),
            ..LibraryQuery::default()
        })
        .unwrap();
    assert_eq!(fts_page_2.total, 2000);
    assert_eq!(fts_page_2.rows.len(), 50);

    // 3. Filtered sort by container + path
    let filter_sort_query = LibraryQuery {
        filters: Some(LibraryFilters {
            format: Some("flac".to_owned()),
            ..LibraryFilters::default()
        }),
        sort: Some(SortSpec {
            field: SortField::Path,
            dir: SortDir::Asc,
        }),
        limit: Some(200),
        ..LibraryQuery::default()
    };
    let mut sort_samples = Vec::with_capacity(30);
    for _ in 0..30 {
        let s = Instant::now();
        let page = repo.query_tracks(&filter_sort_query).unwrap();
        assert_eq!(page.total, 2000);
        assert_eq!(page.rows.len(), 200);
        sort_samples.push(s.elapsed().as_micros());
    }

    // 4. Overview & view_counts (unscoped + worklist-scoped)
    let mut overview_samples = Vec::with_capacity(30);
    for _ in 0..30 {
        let s = Instant::now();
        let ov = repo.overview(None).unwrap();
        assert_eq!(ov.total_tracks, 10_000);
        assert_eq!(ov.missing.cover, 5_000);
        overview_samples.push(s.elapsed().as_micros());
    }
    let scoped_ov = repo.overview(Some(wl_id)).unwrap();
    assert_eq!(scoped_ov.total_tracks, 10_000);

    let mut counts_samples = Vec::with_capacity(30);
    for _ in 0..30 {
        let s = Instant::now();
        let vc = repo.view_counts(None).unwrap();
        assert_eq!(vc.all, 10_000);
        assert_eq!(vc.needs_attention, 5_000);
        counts_samples.push(s.elapsed().as_micros());
    }
    let scoped_vc = repo.view_counts(Some(wl_id)).unwrap();
    assert_eq!(scoped_vc.all, 10_000);

    // 5. Facet aggregations (albums, artists, format values)
    let mut albums_samples = Vec::with_capacity(20);
    for _ in 0..20 {
        let s = Instant::now();
        let albums = repo.list_albums(None).unwrap();
        assert_eq!(albums.len(), 1000);
        albums_samples.push(s.elapsed().as_micros());
    }

    let mut artists_samples = Vec::with_capacity(20);
    for _ in 0..20 {
        let s = Instant::now();
        let artists = repo.list_artists(None).unwrap();
        assert_eq!(artists.len(), 200);
        artists_samples.push(s.elapsed().as_micros());
    }

    let mut values_samples = Vec::with_capacity(30);
    for _ in 0..30 {
        let s = Instant::now();
        let vals = repo.list_field_values(ListField::Format, None).unwrap();
        assert_eq!(vals.len(), 5);
        values_samples.push(s.elapsed().as_micros());
    }

    // 6. Diff-only reorder on 10k worklist
    let mut reordered = all_ids.clone();
    let len = reordered.len();
    reordered.swap(len - 2, len - 1);
    let mut reorder_samples = Vec::with_capacity(10);
    for _ in 0..10 {
        let s = Instant::now();
        repo.reorder_worklist_tracks(wl_id, &reordered).unwrap();
        reorder_samples.push(s.elapsed().as_micros());
        reordered.swap(len - 2, len - 1);
    }

    // 7. Settings round-trip + cached reads
    settings
        .set(SettingsPatch {
            theme: Some(Some(ThemePreference::Dark)),
            ..SettingsPatch::default()
        })
        .unwrap();
    let mut settings_samples = Vec::with_capacity(100);
    for _ in 0..100 {
        let s = Instant::now();
        let loaded = settings.get().unwrap();
        assert_eq!(loaded.theme, ThemePreference::Dark);
        settings_samples.push(s.elapsed().as_micros());
    }
    settings.reset(vec![SettingsKey::Theme]).unwrap();

    // 8. Verify EXPLAIN QUERY PLAN uses covering / composite indexes (no table scan + temp B-tree)
    db.with_conn(|conn| {
        for (label, sql, must_contain_index) in [
            (
                "sort_path",
                r#"EXPLAIN QUERY PLAN SELECT "id" FROM "tracks" WHERE "container" = 'flac' ORDER BY "path" ASC, "id" ASC LIMIT 200"#,
                "tracks_container_path_id",
            ),
            (
                "list_albums",
                r#"EXPLAIN QUERY PLAN SELECT COALESCE("tracks"."album_artist", "tracks"."artist", '') AS "group_artist", "tracks"."album" AS "album", MIN("tracks"."year"), COUNT(*), MAX("tracks"."has_cover"), CAST(TOTAL("tracks"."duration_ms") AS INTEGER), MAX("tracks"."added_at") FROM "tracks" WHERE "tracks"."album" IS NOT NULL AND "tracks"."album" != '' GROUP BY COALESCE("tracks"."album_artist", "tracks"."artist", ''), "tracks"."album" ORDER BY COALESCE("tracks"."album_artist", "tracks"."artist", '') ASC, "tracks"."album" ASC"#,
                "tracks_album_group_cover",
            ),
            (
                "list_artists",
                r#"EXPLAIN QUERY PLAN SELECT "tracks"."artist", "tracks"."artist_key", "tracks"."album_key", COUNT(*) FROM "tracks" WHERE "tracks"."artist" IS NOT NULL AND "tracks"."artist" != '' GROUP BY "tracks"."artist", "tracks"."artist_key", "tracks"."album_key""#,
                "tracks_artist_group_cover",
            ),
            (
                "list_format",
                r#"EXPLAIN QUERY PLAN SELECT "t"."container" AS "val", COUNT(*) AS "cnt" FROM "tracks" "t" WHERE "t"."container" IS NOT NULL AND "t"."container" != '' GROUP BY "t"."container" ORDER BY "cnt" DESC, "val" ASC"#,
                "COVERING INDEX",
            ),
            (
                "edit_items_batch",
                r#"EXPLAIN QUERY PLAN SELECT "id", "track_id" FROM "edit_items" WHERE "batch_id" = 1 ORDER BY "id" ASC"#,
                "edit_items_batch_id_idx",
            ),
        ] {
            let mut stmt = conn.prepare(sql)?;
            let plans: Vec<String> = stmt
                .query_map((), |r| r.get::<_, String>(3))?
                .collect::<Result<_, _>>()?;
            let joined = plans.join(" | ");
            println!("EQP [{label}]: {plans:?}");
            assert!(
                joined.contains(must_contain_index),
                "Expected query plan for {label} to use {must_contain_index}, got: {joined}"
            );
        }
        Ok(())
    })
    .unwrap();

    // 9. Verify telemetry snapshot accuracy
    let snap = db.telemetry_snapshot();
    assert!(snap.sqlite.query_count >= 250);
    assert!(snap.sqlite.write_count >= 3);
    assert!(snap.sqlite.transaction_count >= 14);
    assert!(snap.sqlite.rows_written >= 30_000);
    assert!(snap.sqlite.rows_read >= 10_000);

    let upsert_metrics = snap.operation("db.upsert_tracks").unwrap();
    assert_eq!(upsert_metrics.call_count, 2);
    assert_eq!(upsert_metrics.error_count, 0);
    assert_eq!(upsert_metrics.category, MetricCategory::DbRepo);
    assert!(upsert_metrics.min_us <= upsert_metrics.p50_us);
    assert!(upsert_metrics.p50_us <= upsert_metrics.p95_us);
    assert!(upsert_metrics.p95_us <= upsert_metrics.p99_us);
    assert!(upsert_metrics.p99_us <= upsert_metrics.max_us);

    let query_metrics = snap.operation("db.query_tracks").unwrap();
    assert_eq!(query_metrics.call_count, 61);
    assert_eq!(query_metrics.error_count, 0);

    let settings_metrics = snap.operation("db.settings_get").unwrap();
    assert_eq!(settings_metrics.call_count, 100);

    drop(settings);
    drop(repo);
    drop(db);

    // 10. Warm 10k-DB reopen + 1k batch upsert benchmarks
    let mut warm_open_samples = Vec::with_capacity(5);
    for _ in 0..5 {
        let s = Instant::now();
        let reopened = LibraryDatabase::open(&db_path).unwrap();
        warm_open_samples.push(s.elapsed().as_micros());
        drop(reopened);
    }

    let db_1k_path = dir.path().join("bench_1k.db");
    let db_1k = LibraryDatabase::open(&db_1k_path).unwrap();
    let repo_1k = LibraryRepository::new(db_1k);
    let tracks_1k = make_tracks(1_000);
    let t0 = Instant::now();
    let rep_1k_ins = repo_1k.upsert_tracks(&tracks_1k).unwrap();
    let upsert_1k_insert_us = t0.elapsed().as_micros();
    assert_eq!((rep_1k_ins.inserted, rep_1k_ins.updated), (1_000, 0));

    let t0 = Instant::now();
    let rep_1k_upd = repo_1k.upsert_tracks(&tracks_1k).unwrap();
    let upsert_1k_update_us = t0.elapsed().as_micros();
    assert_eq!((rep_1k_upd.inserted, rep_1k_upd.updated), (0, 1_000));

    println!("=== MM-DB BENCHMARK ===");
    println!(
        "warm_db_open_p50_us={} p95_us={}",
        percentile_us(&mut warm_open_samples, 50),
        percentile_us(&mut warm_open_samples, 95)
    );
    println!(
        "upsert_1k_insert_us={upsert_1k_insert_us} ({:.0} tracks/s)",
        1_000.0 * 1_000_000.0 / upsert_1k_insert_us as f64
    );
    println!(
        "upsert_1k_update_us={upsert_1k_update_us} ({:.0} tracks/s)",
        1_000.0 * 1_000_000.0 / upsert_1k_update_us as f64
    );
    println!(
        "upsert_10k_insert_us={insert_us} ({:.0} tracks/s)",
        10_000.0 * 1_000_000.0 / insert_us as f64
    );
    println!(
        "upsert_10k_update_us={update_us} ({:.0} tracks/s)",
        10_000.0 * 1_000_000.0 / update_us as f64
    );
    println!(
        "worklist_add_10k_us={wl_add_us} ({:.0} tracks/s)",
        10_000.0 * 1_000_000.0 / wl_add_us as f64
    );
    println!(
        "fts5_search_p50_us={} p95_us={}",
        percentile_us(&mut fts_samples, 50),
        percentile_us(&mut fts_samples, 95)
    );
    println!(
        "filter_sort_path_p50_us={} p95_us={}",
        percentile_us(&mut sort_samples, 50),
        percentile_us(&mut sort_samples, 95)
    );
    println!(
        "overview_p50_us={} p95_us={}",
        percentile_us(&mut overview_samples, 50),
        percentile_us(&mut overview_samples, 95)
    );
    println!(
        "view_counts_p50_us={} p95_us={}",
        percentile_us(&mut counts_samples, 50),
        percentile_us(&mut counts_samples, 95)
    );
    println!(
        "list_albums_p50_us={} p95_us={}",
        percentile_us(&mut albums_samples, 50),
        percentile_us(&mut albums_samples, 95)
    );
    println!(
        "list_artists_p50_us={} p95_us={}",
        percentile_us(&mut artists_samples, 50),
        percentile_us(&mut artists_samples, 95)
    );
    println!(
        "list_format_values_p50_us={} p95_us={}",
        percentile_us(&mut values_samples, 50),
        percentile_us(&mut values_samples, 95)
    );
    println!(
        "reorder_10k_tail_swap_p50_us={} p95_us={}",
        percentile_us(&mut reorder_samples, 50),
        percentile_us(&mut reorder_samples, 95)
    );
    println!(
        "settings_get_p50_us={} p95_us={}",
        percentile_us(&mut settings_samples, 50),
        percentile_us(&mut settings_samples, 95)
    );
}

#[test]
fn open_with_telemetry_preserves_caller_slow_hook_and_reset_absent_key_records_zero_writes() {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::Duration;

    use rv_core::InvocationMetricsRegistry;

    let hook_hits = Arc::new(AtomicUsize::new(0));
    let hook_hits_ref = Arc::clone(&hook_hits);
    let registry = Arc::new(InvocationMetricsRegistry::new());
    registry.set_slow_call_threshold(Duration::from_micros(1));
    registry.set_slow_call_hook(Some(Arc::new(move |_op, _cat, _elapsed, _thresh, _err| {
        hook_hits_ref.fetch_add(1, Ordering::Relaxed);
    })));

    let db = LibraryDatabase::open_in_memory_with_telemetry(Arc::clone(&registry)).unwrap();
    let settings = SettingsService::new(db.clone());
    registry.reset();
    hook_hits.store(0, Ordering::Relaxed);

    // Resetting an absent key must record 0 rows written (not 1).
    settings.reset(vec![SettingsKey::Theme]).unwrap();
    let snap_absent = db.telemetry_snapshot();
    assert_eq!(snap_absent.sqlite.rows_written, 0);

    // Setting and then resetting an existing key must record 1 + 1 = 2 rows written.
    settings
        .set(SettingsPatch {
            theme: Some(Some(ThemePreference::Dark)),
            ..SettingsPatch::default()
        })
        .unwrap();
    settings.reset(vec![SettingsKey::Theme]).unwrap();
    let snap_present = db.telemetry_snapshot();
    assert_eq!(snap_present.sqlite.rows_written, 2);

    // Ensure caller-installed slow_call_hook was preserved by open_in_memory_with_telemetry.
    registry.record_op(
        rv_core::MetricOp::SettingsGet,
        Duration::from_micros(10),
        false,
    );
    assert!(
        hook_hits.load(Ordering::Relaxed) >= 1,
        "caller slow_call_hook must not be overwritten by LibraryDatabase::open_*_with_telemetry"
    );
}

#[test]
fn scoped_worklist_10k_queries_benchmark() {
    let dir = tempfile::tempdir().unwrap();
    let db = LibraryDatabase::open(dir.path().join("scoped_10k.db")).unwrap();
    let repo = LibraryRepository::new(db.clone());
    let wl = repo.create_worklist("Scoped10k", None).unwrap();

    // Give every track realistic tag JSON (~250 bytes) so `tracks` table size reflects real libraries.
    let mut tracks = make_tracks(10_000);
    for (idx, track) in tracks.iter_mut().enumerate() {
        track.tags.insert(
            "ALBUMARTIST".to_owned(),
            vec![format!("Ensemble {:03}", idx % 200)],
        );
        track.tags.insert(
            "GENRE".to_owned(),
            vec![
                track
                    .genre
                    .clone()
                    .unwrap_or_else(|| "Classical".to_owned()),
            ],
        );
        track
            .tags
            .insert("ENCODER".to_owned(), vec!["Lavf60.16.100".to_owned()]);
        track.tags.insert(
            "COMMENT".to_owned(),
            vec!["24-bit Studio Master Edition Remaster".to_owned()],
        );
    }
    let up = repo.upsert_tracks(&tracks).unwrap();
    let ids: Vec<i64> = tracks
        .iter()
        .map(|t| up.track_ids_by_key[&t.track_key])
        .collect();
    repo.add_tracks_to_worklist(wl.id, &ids).unwrap();

    // Warm queries once.
    let _ = repo.overview(None).unwrap();
    let _ = repo.view_counts(None).unwrap();

    fn measure(mut f: impl FnMut()) -> u128 {
        let mut samples = Vec::with_capacity(20);
        for _ in 0..20 {
            let t0 = Instant::now();
            f();
            samples.push(t0.elapsed().as_micros());
        }
        percentile_us(&mut samples, 50)
    }

    let overview_unscoped_us = measure(|| {
        assert_eq!(repo.overview(None).unwrap().total_tracks, 10_000);
    });
    let view_counts_unscoped_us = measure(|| {
        assert_eq!(repo.view_counts(None).unwrap().all, 10_000);
    });
    let overview_scoped_us = measure(|| {
        assert_eq!(repo.overview(Some(wl.id)).unwrap().total_tracks, 10_000);
    });
    let view_counts_scoped_us = measure(|| {
        assert_eq!(repo.view_counts(Some(wl.id)).unwrap().all, 10_000);
    });
    let query_unscoped_us = measure(|| {
        let page = repo
            .query_tracks(&LibraryQuery {
                limit: Some(200),
                ..LibraryQuery::default()
            })
            .unwrap();
        assert_eq!(page.total, 10_000);
    });
    let query_scoped_us = measure(|| {
        let page = repo
            .query_tracks(&LibraryQuery {
                worklist_id: Some(wl.id),
                limit: Some(200),
                ..LibraryQuery::default()
            })
            .unwrap();
        assert_eq!(page.total, 10_000);
    });
    let albums_scoped_us = measure(|| {
        assert_eq!(repo.list_albums(Some(wl.id)).unwrap().len(), 1_000);
    });
    let artists_scoped_us = measure(|| {
        assert_eq!(repo.list_artists(Some(wl.id)).unwrap().len(), 200);
    });

    // Compare full 10k details (tags_json + comment + scan_error) vs paginated 500-row query_tracks
    // vs single-pass tags-free `query_tracks_table` and tags-free `query_track_details`.
    let query_full_details_10k_us = measure(|| {
        let rows = repo
            .query_track_details(&LibraryQuery::default(), TrackQueryOptions::full())
            .unwrap();
        assert_eq!(rows.len(), 10_000);
        assert!(!rows[0].tags.is_empty());
    });
    let query_paginated_500_10k_us = measure(|| {
        let mut collected = 0usize;
        let mut offset = 0i64;
        loop {
            let page = repo
                .query_tracks(&LibraryQuery {
                    offset: Some(offset),
                    limit: Some(MAX_QUERY_LIMIT),
                    ..LibraryQuery::default()
                })
                .unwrap();
            let n = page.rows.len();
            collected += n;
            offset += n as i64;
            if n < MAX_QUERY_LIMIT as usize || offset >= page.total {
                break;
            }
        }
        assert_eq!(collected, 10_000);
    });
    let query_table_10k_us = measure(|| {
        let page = repo.query_tracks_table(&LibraryQuery::default()).unwrap();
        assert_eq!(page.total, 10_000);
        assert_eq!(page.rows.len(), 10_000);
    });
    let query_light_details_10k_us = measure(|| {
        let rows = repo
            .query_track_details(&LibraryQuery::default(), TrackQueryOptions::table())
            .unwrap();
        assert_eq!(rows.len(), 10_000);
        assert!(rows[0].tags.is_empty());
    });

    db.with_conn(|conn| {
        for (label, sql, assert_no_temp_btree) in [
            (
                "overview_all",
                r#"EXPLAIN QUERY PLAN SELECT COUNT(*), CAST(TOTAL("tracks"."duration_ms") AS INTEGER), COALESCE(SUM("tracks"."size"), 0), COALESCE(SUM(CASE WHEN ("tracks"."title" IS NULL OR "tracks"."title" = '') THEN 1 ELSE 0 END), 0), COALESCE(SUM(CASE WHEN ("tracks"."artist" IS NULL OR "tracks"."artist" = '') THEN 1 ELSE 0 END), 0), COALESCE(SUM(CASE WHEN ("tracks"."album" IS NULL OR "tracks"."album" = '') THEN 1 ELSE 0 END), 0), COALESCE(SUM(CASE WHEN ("tracks"."album_artist" IS NULL OR "tracks"."album_artist" = '') THEN 1 ELSE 0 END), 0), COALESCE(SUM(CASE WHEN ("tracks"."genre" IS NULL OR "tracks"."genre" = '') THEN 1 ELSE 0 END), 0), COALESCE(SUM(CASE WHEN ("tracks"."year" IS NULL) THEN 1 ELSE 0 END), 0), COALESCE(SUM(CASE WHEN ("tracks"."track_no" IS NULL) THEN 1 ELSE 0 END), 0), COALESCE(SUM(CASE WHEN "tracks"."has_cover" = 0 THEN 1 ELSE 0 END), 0) FROM "tracks""#,
                true,
            ),
            (
                "view_counts_all",
                r#"EXPLAIN QUERY PLAN SELECT COUNT(*), COALESCE(SUM(CASE WHEN ("tracks"."missing" != 0 OR ("tracks"."scan_error" IS NOT NULL) OR "tracks"."has_cover" = 0 OR ("tracks"."title" IS NULL OR "tracks"."title" = '') OR ("tracks"."artist" IS NULL OR "tracks"."artist" = '') OR ("tracks"."album" IS NULL OR "tracks"."album" = '')) THEN 1 ELSE 0 END), 0), COALESCE(SUM(CASE WHEN "tracks"."added_at" >= '2026-01-01T00:00:00Z' THEN 1 ELSE 0 END), 0), COALESCE(SUM(CASE WHEN "tracks"."missing" != 0 THEN 1 ELSE 0 END), 0) FROM "tracks""#,
                true,
            ),
            (
                "list_albums_scoped_cross",
                r#"EXPLAIN QUERY PLAN SELECT COALESCE("tracks"."album_artist", "tracks"."artist", '') AS "group_artist", "tracks"."album" AS "album", MIN("tracks"."year"), COUNT(*), MAX("tracks"."has_cover"), CAST(TOTAL("tracks"."duration_ms") AS INTEGER), MAX("tracks"."added_at") FROM "tracks" CROSS JOIN "worklist_tracks" "wt" ON "wt"."track_id" = "tracks"."id" AND "wt"."worklist_id" = 2 WHERE "tracks"."album" IS NOT NULL AND "tracks"."album" != '' GROUP BY COALESCE("tracks"."album_artist", "tracks"."artist", ''), "tracks"."album" ORDER BY COALESCE("tracks"."album_artist", "tracks"."artist", '') ASC, "tracks"."album" ASC"#,
                true,
            ),
            (
                "list_artists_scoped_cross",
                r#"EXPLAIN QUERY PLAN SELECT "tracks"."artist", "tracks"."artist_key", "tracks"."album_key", COUNT(*) FROM "tracks" CROSS JOIN "worklist_tracks" "wt" ON "wt"."track_id" = "tracks"."id" AND "wt"."worklist_id" = 2 WHERE "tracks"."artist" IS NOT NULL AND "tracks"."artist" != '' GROUP BY "tracks"."artist", "tracks"."artist_key", "tracks"."album_key""#,
                true,
            ),
            (
                "query_scoped_wlpos",
                r#"EXPLAIN QUERY PLAN SELECT "tracks"."id" FROM "tracks" INNER JOIN "worklist_tracks" ON "worklist_tracks"."track_id" = "tracks"."id" AND "worklist_tracks"."worklist_id" = 2 ORDER BY "worklist_tracks"."position" ASC, "worklist_tracks"."track_id" ASC LIMIT 200 OFFSET 0"#,
                true,
            ),
        ] {
            let mut stmt = conn.prepare(sql)?;
            let details: Vec<String> = stmt
                .query_map((), |row| row.get::<_, String>(3))?
                .collect::<Result<Vec<_>, _>>()?;
            println!("EQP [{label}]: {details:?}");
            if assert_no_temp_btree {
                let joined = details.join(" | ");
                assert!(
                    !joined.contains("USE TEMP B-TREE"),
                    "Expected no TEMP B-TREE for {label}, got: {joined}"
                );
            }
        }
        Ok(())
    })
    .unwrap();

    println!(
        "\n[MM-DB SCOPED 10K BENCHMARK]\n\
         overview_unscoped_p50_us={overview_unscoped_us} view_counts_unscoped_p50_us={view_counts_unscoped_us}\n\
         overview_scoped_p50_us={overview_scoped_us} view_counts_scoped_p50_us={view_counts_scoped_us}\n\
         query_unscoped_p50_us={query_unscoped_us} query_scoped_p50_us={query_scoped_us}\n\
         albums_scoped_p50_us={albums_scoped_us} artists_scoped_p50_us={artists_scoped_us}\n\
         query_10k_full_details_p50_us={query_full_details_10k_us} query_10k_paginated_500_p50_us={query_paginated_500_10k_us}\n\
         query_10k_table_p50_us={query_table_10k_us} query_10k_light_details_p50_us={query_light_details_10k_us}"
    );
}

#[test]
fn remove_worklist_5k_tracks_benchmark() {
    let dir = tempfile::tempdir().unwrap();
    let db = LibraryDatabase::open(dir.path().join("bench_remove_5k.db")).unwrap();
    let repo = LibraryRepository::new(db.clone());
    let wl = repo.create_worklist("Remove 5k", None).unwrap();
    let tracks = make_tracks(10_000);
    let report = repo.upsert_tracks(&tracks).unwrap();
    let ids: Vec<i64> = tracks
        .iter()
        .map(|row| report.track_ids_by_key[&row.track_key])
        .collect();
    repo.add_tracks_to_worklist(wl.id, &ids).unwrap();

    let t0 = Instant::now();
    let removed = repo
        .remove_tracks_from_worklist(wl.id, &ids[..5_000])
        .unwrap();
    let remove_5k_us = t0.elapsed().as_micros();
    assert_eq!(removed, 5_000);
    println!("\n[MM-DB WORKLIST REMOVE 5K BENCHMARK]\nremove_worklist_5k_us={remove_5k_us}");
}
