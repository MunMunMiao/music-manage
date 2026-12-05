//! Streaming scan writes: bounded buffering, per-batch commits, and what a cancelled or failed
//! scan leaves in the database. Every bound is a deterministic count.

use std::fs;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use rv_db::LibraryRepository;
use rv_taglib::{TaglibPictureInput, TaglibWriteOptions, write_audio_metadata};

use super::common::{Scratch, open_db, png_bytes, write_sine_wav};
use crate::scanner::{ScanOptions, ScanProbe, ScanProgress, import_library_paths};
use crate::support::test_counters::cover_hashes_under;

fn tiny_wav_bytes(scratch: &Scratch) -> Vec<u8> {
    let seed = scratch.path("seed.wav");
    write_sine_wav(&seed, 8_000, 1);
    let bytes = fs::read(&seed).unwrap();
    fs::remove_file(seed).unwrap();
    bytes
}

fn track_count(db: &rv_db::LibraryDatabase) -> usize {
    LibraryRepository::new(db.clone())
        .managed_track_paths()
        .unwrap()
        .len()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_ten_thousand_file_scan_buffers_at_most_two_batches() {
    const FILES: usize = 10_000;
    const BATCH: usize = 64;
    const CONCURRENCY: usize = 4;
    // The writer's batch, a full channel, and one row per reader waiting to hand over.
    const BOUND: usize = 2 * BATCH + CONCURRENCY;

    let scratch = Scratch::new();
    let library = scratch.path("library");
    fs::create_dir_all(&library).unwrap();
    let wav = tiny_wav_bytes(&scratch);
    for index in 0..FILES {
        fs::write(library.join(format!("{index:05}.wav")), &wav).unwrap();
    }
    let db = open_db();
    let probe = Arc::new(ScanProbe {
        disable_time_flush: true,
        ..ScanProbe::default()
    });
    let events = Arc::new(Mutex::new(Vec::<ScanProgress>::new()));
    let report = import_library_paths(
        &db,
        &[library],
        &ScanOptions {
            concurrency: Some(CONCURRENCY),
            batch_size: Some(BATCH),
            worklist_id: Some(db.default_worklist_id()),
            on_progress: Some(Arc::new({
                let events = Arc::clone(&events);
                move |progress| events.lock().unwrap().push(progress)
            })),
            probe: Some(Arc::clone(&probe)),
            ..ScanOptions::default()
        },
    )
    .await
    .unwrap();

    assert_eq!((report.added, report.failed), (FILES as i64, 0));
    assert_eq!(track_count(&db), FILES);
    assert_eq!(
        LibraryRepository::new(db.clone())
            .worklist_track_ids(db.default_worklist_id())
            .unwrap()
            .len(),
        FILES,
        "every batch adds its own worklist membership"
    );
    let peak = probe.peak_buffered_rows.load(Ordering::SeqCst);
    assert!(
        peak > 0 && peak <= BOUND,
        "peak buffered rows {peak} > {BOUND}"
    );
    assert_eq!(probe.committed_rows.load(Ordering::SeqCst), FILES);
    assert_eq!(
        probe.committed_batches.load(Ordering::SeqCst),
        FILES.div_ceil(BATCH)
    );
    assert_eq!(probe.max_batch_rows.load(Ordering::SeqCst), BATCH);

    // Progress reports committed rows: when file k is reported, at most BOUND rows are still
    // uncommitted, so `added` trails `processed` by at most BOUND.
    let events = events.lock().unwrap();
    assert_eq!(events.len(), FILES);
    for event in events.iter() {
        assert!(
            event.added >= event.processed - BOUND as i64,
            "progress {} reported only {} committed",
            event.processed,
            event.added
        );
    }
    assert!(events.last().unwrap().added >= (FILES - BOUND) as i64);
}

#[tokio::test]
async fn a_failed_scan_keeps_its_committed_batches_and_drops_the_partial_one() {
    let scratch = Scratch::new();
    let wav = tiny_wav_bytes(&scratch);
    let inputs = (0..5)
        .map(|index| {
            let path = scratch.path(&format!("{index}.wav"));
            fs::write(&path, &wav).unwrap();
            path
        })
        .collect::<Vec<_>>();
    let db = open_db();
    let probe = Arc::new(ScanProbe {
        disable_time_flush: true,
        ..ScanProbe::default()
    });
    let error = import_library_paths(
        &db,
        &inputs,
        &ScanOptions {
            concurrency: Some(1),
            batch_size: Some(2),
            on_progress: Some(Arc::new(|progress| {
                assert!(progress.processed < 5, "scan failure at the fifth file");
            })),
            probe: Some(Arc::clone(&probe)),
            ..ScanOptions::default()
        },
    )
    .await
    .unwrap_err();
    let crate::ScanError::Database(error) = error;
    assert!(error.message.contains("scan failure at the fifth file"));
    // Rows 1-4 filled two batches before the failure; row 5 was the partial remainder.
    assert_eq!(probe.committed_batches.load(Ordering::SeqCst), 2);
    assert_eq!(track_count(&db), 4);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_cancelled_scan_commits_every_row_it_read() {
    let scratch = Scratch::new();
    let wav = tiny_wav_bytes(&scratch);
    let inputs = (0..12)
        .map(|index| {
            let path = scratch.path(&format!("{index:02}.wav"));
            fs::write(&path, &wav).unwrap();
            path
        })
        .collect::<Vec<_>>();
    let db = open_db();
    let cancel = Arc::new(AtomicBool::new(false));
    let reported = Arc::new(Mutex::new(Vec::new()));
    let report = import_library_paths(
        &db,
        &inputs,
        &ScanOptions {
            concurrency: Some(1),
            batch_size: Some(2),
            cancel: Some(Arc::clone(&cancel)),
            on_progress: Some(Arc::new({
                let (cancel, reported) = (Arc::clone(&cancel), Arc::clone(&reported));
                move |progress| {
                    if progress.processed == 3 {
                        cancel.store(true, Ordering::SeqCst);
                    }
                    reported.lock().unwrap().push(progress.processed);
                }
            })),
            probe: Some(Arc::new(ScanProbe {
                disable_time_flush: true,
                ..ScanProbe::default()
            })),
            ..ScanOptions::default()
        },
    )
    .await
    .unwrap();
    assert!(report.cancelled);
    let read = reported.lock().unwrap().len();
    assert!((3..=12).contains(&read), "read {read} files");
    // Every row read before the cancel reached the database, the partial batch included.
    assert_eq!(report.added, read as i64);
    assert_eq!(track_count(&db), read);
}

#[tokio::test]
async fn a_scan_hashes_each_embedded_cover_once_per_file() {
    let scratch = Scratch::new();
    let root = scratch.path("covers");
    fs::create_dir_all(&root).unwrap();
    write_sine_wav(&root.join("seed.wav"), 44_100, 900);
    super::common::convert(
        &root.join("seed.wav"),
        &root.join("album.flac"),
        &["-c:a", "flac"],
    );
    fs::remove_file(root.join("seed.wav")).unwrap();
    write_audio_metadata(
        &root.join("album.flac"),
        &TaglibWriteOptions {
            properties: None,
            pictures: Some(vec![TaglibPictureInput {
                data: png_bytes(),
                mime_type: Some("image/png".into()),
                description: Some(String::new()),
                picture_type: Some("Front Cover".into()),
            }]),
            id3v2_version: None,
        },
    )
    .unwrap();
    fs::copy(root.join("album.flac"), root.join("single.flac")).unwrap();
    fs::write(
        root.join("album.cue"),
        "FILE \"album.flac\" WAVE\n  TRACK 01 AUDIO\n    INDEX 01 00:00:00\n  TRACK 02 AUDIO\n    INDEX 01 00:00:20\n  TRACK 03 AUDIO\n    INDEX 01 00:00:40\n  TRACK 04 AUDIO\n    INDEX 01 00:00:60\n",
    )
    .unwrap();
    let canonical_root = fs::canonicalize(&root).unwrap();
    let db = open_db();
    let report = import_library_paths(&db, &[root], &ScanOptions::default())
        .await
        .unwrap();
    assert_eq!((report.added, report.failed), (5, 0));

    // One hash for the CUE sheet's backing file (shared by its four tracks), one for the
    // standalone copy.
    assert_eq!(cover_hashes_under(&canonical_root), 2);
    let repo = LibraryRepository::new(db.clone());
    let tracks = repo.get_tracks(&[1, 2, 3, 4, 5]).unwrap();
    let hashes = tracks
        .iter()
        .map(|track| track.row.cover_hash.clone().expect("cover hash"))
        .collect::<std::collections::HashSet<_>>();
    assert_eq!(hashes.len(), 1, "identical artwork hashes identically");
    assert!(tracks[..4].iter().all(|track| track.row.cue_path.is_some()));
}
