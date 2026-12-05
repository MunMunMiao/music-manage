//! The synthetic library shared by the `rv-db` wall-clock benchmarks and complexity guards.

use rv_db::NewTrack;
use std::collections::BTreeMap;

/// Builds `count` tracks spread over 200 artists, 500 albums, five containers and six genres.
/// Track `i` is the same for every `count`, so a larger library extends a smaller one.
/// Every fifth title contains "Symphony"; every second track has a cover.
pub(crate) fn make_tracks(count: usize) -> Vec<NewTrack> {
    let containers = ["flac", "mp3", "m4a", "ogg", "wav"];
    let codecs = ["flac", "mp3", "aac", "opus", "pcm_s16le"];
    let genres = ["Classical", "Jazz", "Rock", "Electronic", "Ambient", "Pop"];
    let mut out = Vec::with_capacity(count);
    for i in 0..count {
        let artist_idx = i % 200;
        let album_idx = i % 500;
        let fmt_idx = i % containers.len();
        let genre_idx = i % genres.len();
        let mut tags = BTreeMap::new();
        if i % 3 == 0 {
            tags.insert(
                "TITLE".to_owned(),
                vec![format!(
                    "Symphony No. {} Movement {}",
                    album_idx,
                    (i % 12) + 1
                )],
            );
            tags.insert(
                "ARTIST".to_owned(),
                vec![format!("Ensemble {artist_idx:03}")],
            );
        }
        out.push(NewTrack {
            path: format!(
                "/library/artist_{artist_idx:03}/album_{album_idx:04}/track_{i:05}.{}",
                containers[fmt_idx]
            ),
            track_key: format!(
                "file:/library/artist_{artist_idx:03}/album_{album_idx:04}/track_{i:05}.{}",
                containers[fmt_idx]
            ),
            cue_path: None,
            cue_track_no: None,
            cue_start_ms: None,
            cue_end_ms: None,
            size: 25_000_000 + (i as i64 * 137),
            mtime: 1_700_000_000 + (i as i64),
            container: containers[fmt_idx].to_owned(),
            codec: codecs[fmt_idx].to_owned(),
            duration_ms: 180_000 + ((i % 240) as i64 * 1000),
            bitrate: Some(if fmt_idx == 0 { 950 } else { 320 }),
            sample_rate: Some(44_100),
            channels: Some(2),
            bit_depth: if fmt_idx == 0 { Some(24) } else { None },
            title: Some(if i % 5 == 0 {
                format!("Symphony No. {} Adagio {}", album_idx, i)
            } else {
                format!("Track Number {i:05}")
            }),
            artist: Some(format!("Ensemble {artist_idx:03}")),
            album: Some(format!("Collection {album_idx:04}")),
            album_artist: Some(format!("Ensemble {artist_idx:03}")),
            genre: Some(genres[genre_idx].to_owned()),
            year: Some(1980 + (i % 45) as i64),
            track_no: Some(((i % 20) + 1) as i64),
            track_total: Some(20),
            disc_no: Some(1),
            disc_total: Some(1),
            comment: if i % 4 == 0 {
                Some("Remastered studio edition".to_owned())
            } else {
                None
            },
            has_cover: i % 2 == 0,
            cover_hash: if i % 2 == 0 {
                Some("deadbeefcafebabe0011223344556677".to_owned())
            } else {
                None
            },
            tags,
            writable: true,
            scan_error: None,
        });
    }
    out
}
