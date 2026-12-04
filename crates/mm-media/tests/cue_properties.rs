use mm_media::{CueSheet, parse_cue_sheet};
use proptest::prelude::*;
use std::fmt::Write as _;
use std::fs;
use std::path::Path;

#[derive(Clone, Debug, PartialEq, Eq)]
struct CueValue {
    album: Option<String>,
    performer: Option<String>,
    genre: Option<String>,
    date: Option<String>,
    comment: Option<String>,
    tracks: Vec<CueTrackValue>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct CueTrackValue {
    frame: i64,
    title: Option<String>,
    performer: Option<String>,
    isrc: Option<String>,
}

fn cue_values() -> impl Strategy<Value = CueValue> {
    let text = || proptest::option::of("[a-zA-Z0-9 _夜曲éمرحبا]{0,12}");
    (
        (
            text(),
            text(),
            text(),
            proptest::option::of(1970..2030),
            text(),
        ),
        proptest::collection::btree_map(
            0i64..4800,
            (text(), text(), proptest::option::of("[A-Z]{2}[0-9]{10}")),
            1..5,
        ),
    )
        .prop_map(
            |((album, performer, genre, year, comment), tracks)| CueValue {
                album,
                performer,
                genre,
                date: year.map(|year| format!("{year}-06-15")),
                comment,
                tracks: tracks
                    .into_iter()
                    .map(|(frame, (title, performer, isrc))| CueTrackValue {
                        frame,
                        title,
                        performer,
                        isrc,
                    })
                    .collect(),
            },
        )
}

// Independent CUE writer: production only parses documents and patches existing text.
fn format_cue(value: &CueValue) -> String {
    let mut text = String::new();
    for (key, value) in [
        ("TITLE", &value.album),
        ("PERFORMER", &value.performer),
        ("REM GENRE", &value.genre),
        ("REM DATE", &value.date),
        ("REM COMMENT", &value.comment),
    ] {
        if let Some(value) = value {
            writeln!(text, "{key} \"{value}\"").expect("write string");
        }
    }
    text.push_str("FILE \"backing.wav\" WAVE\n");
    for (index, track) in value.tracks.iter().enumerate() {
        writeln!(text, "  TRACK {:02} AUDIO", index + 1).expect("write string");
        for (key, value) in [
            ("TITLE", &track.title),
            ("PERFORMER", &track.performer),
            ("ISRC", &track.isrc),
        ] {
            if let Some(value) = value {
                writeln!(text, "    {key} \"{value}\"").expect("write string");
            }
        }
        writeln!(
            text,
            "    INDEX 01 {:02}:{:02}:{:02}",
            track.frame / 4500,
            track.frame / 75 % 60,
            track.frame % 75
        )
        .expect("write string");
    }
    text
}

fn cue_value(sheet: &CueSheet) -> CueValue {
    CueValue {
        album: sheet.album.clone(),
        performer: sheet.album_artist.clone(),
        genre: sheet.genre.clone(),
        date: sheet.date.clone(),
        comment: sheet.comment.clone(),
        tracks: sheet
            .tracks
            .iter()
            .map(|track| CueTrackValue {
                frame: (track.start_ms * 75 + 500) / 1000,
                title: track.title.clone(),
                performer: track.track_performer.clone(),
                isrc: track.isrc.clone(),
            })
            .collect(),
    }
}

fn write_backing_wav(path: &Path) {
    // 65 seconds of 8 kHz mono PCM covers minute boundaries without a sidecar process.
    let data_size = 65 * 8000u32;
    let mut bytes = Vec::new();
    bytes.extend_from_slice(b"RIFF");
    bytes.extend_from_slice(&(36 + data_size).to_le_bytes());
    bytes.extend_from_slice(b"WAVEfmt ");
    bytes.extend_from_slice(&16u32.to_le_bytes());
    bytes.extend_from_slice(&1u16.to_le_bytes());
    bytes.extend_from_slice(&1u16.to_le_bytes());
    bytes.extend_from_slice(&8000u32.to_le_bytes());
    bytes.extend_from_slice(&8000u32.to_le_bytes());
    bytes.extend_from_slice(&1u16.to_le_bytes());
    bytes.extend_from_slice(&8u16.to_le_bytes());
    bytes.extend_from_slice(b"data");
    bytes.extend_from_slice(&data_size.to_le_bytes());
    bytes.resize(bytes.len() + data_size as usize, 128);
    fs::write(path, bytes).expect("backing WAV");
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 64, ..Default::default() })]

    #[test]
    fn cue_parser_matches_structured_formatter(
        expected in cue_values(),
        crlf in any::<bool>(),
        bom in any::<bool>(),
    ) {
        let temp = tempfile::tempdir().expect("CUE fixture directory");
        write_backing_wav(&temp.path().join("backing.wav"));
        let path = temp.path().join("album.cue");
        let mut text = format_cue(&expected);
        if crlf {
            text = text.replace('\n', "\r\n");
        }
        if bom {
            text.insert(0, '\u{feff}');
        }
        fs::write(&path, text).expect("CUE fixture");
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("CUE parser runtime");
        let parsed = runtime.block_on(parse_cue_sheet(&path)).expect("valid generated CUE");
        prop_assert_eq!(cue_value(&parsed), expected.clone());
        let expected_year = expected.date.as_ref().map(|date| {
            date[..4].parse::<i64>().expect("generated year")
        });
        prop_assert_eq!(parsed.year, expected_year);
        for (index, (actual, track)) in parsed.tracks.iter().zip(&expected.tracks).enumerate() {
            // Integer rounding is independent of the production floating-point timestamp parser.
            let start_ms = (track.frame * 1000 + 37) / 75;
            let end_ms = expected.tracks.get(index + 1)
                .map_or(65_000, |next| (next.frame * 1000 + 37) / 75);
            prop_assert_eq!(actual.track_no, index as i64 + 1);
            prop_assert_eq!(actual.start_ms, start_ms);
            prop_assert_eq!(actual.end_ms, end_ms);
            prop_assert_eq!(actual.duration_ms, end_ms - start_ms);
            prop_assert_eq!(&actual.artist, &track.performer.clone().or(expected.performer.clone()));
        }
        fs::write(&path, format_cue(&cue_value(&parsed))).expect("roundtrip CUE");
        let reparsed = runtime.block_on(parse_cue_sheet(&path)).expect("roundtrip parse");
        prop_assert_eq!(reparsed, parsed);
    }
}
