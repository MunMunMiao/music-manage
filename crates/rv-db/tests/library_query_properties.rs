use proptest::prelude::*;
use proptest::{collection, option, sample};
use rv_core::{
    AttentionReason, LibraryFilters, LibraryQuery, LibraryView, MissingField, SearchColumn,
    SortDir, SortField, SortSpec,
};
use rv_db::{LibraryDatabase, LibraryRepository, NewTrack};
use std::cmp::Ordering;
use std::collections::BTreeMap;

#[derive(Clone, Debug)]
struct FixtureTrack {
    track: NewTrack,
    missing: bool,
    in_worklist: bool,
    recent: bool,
    id: i64,
    position: usize,
}

fn tag_text() -> impl Strategy<Value = Option<String>> {
    option::of(
        sample::select(vec!["", "Alpha", "alpha", "Beta", "Mix%_\\", "夜曲"])
            .prop_map(str::to_owned),
    )
}

fn tracks() -> impl Strategy<Value = Vec<FixtureTrack>> {
    let track = (
        (tag_text(), tag_text(), tag_text(), tag_text(), tag_text()),
        (
            sample::select(vec!["flac", "FLAC", "mp3", "m4a"]),
            sample::select(vec!["flac", "mp3", "aac"]),
            sample::select(vec!["Alpha", "Mix%_", "beta"]),
        ),
        (
            option::of(1990i64..2025),
            option::of(1i64..4),
            option::of(1i64..3),
        ),
        (option::of(64i64..321), 1i64..5, any::<bool>(), tag_text()),
        (
            option::of(collection::vec("[ab ]{0,2}", 0..3)),
            any::<bool>(),
            any::<bool>(),
            any::<bool>(),
        ),
    )
        .prop_map(|(text, format, numbers, audio, state)| {
            let (title, artist, album, album_artist, genre) = text;
            let (container, codec, directory) = format;
            let (year, track_no, disc_no) = numbers;
            let (bitrate, duration_ms, has_cover, scan_error) = audio;
            let (custom_tag, missing, in_worklist, recent) = state;
            FixtureTrack {
                track: NewTrack {
                    path: format!("/music/{directory}"),
                    track_key: String::new(),
                    cue_path: None,
                    cue_track_no: None,
                    cue_start_ms: None,
                    cue_end_ms: None,
                    size: 1000,
                    mtime: 1,
                    container: container.into(),
                    codec: codec.into(),
                    duration_ms,
                    bitrate,
                    sample_rate: Some(44100),
                    channels: Some(2),
                    bit_depth: Some(16),
                    title,
                    artist,
                    album,
                    album_artist,
                    genre,
                    year,
                    track_no,
                    track_total: None,
                    disc_no,
                    disc_total: None,
                    comment: None,
                    has_cover,
                    cover_hash: has_cover.then(|| "cover".into()),
                    tags: custom_tag
                        .map(|values| BTreeMap::from([("CUSTOM_TAG".into(), values)]))
                        .unwrap_or_default(),
                    writable: true,
                    scan_error,
                },
                missing,
                in_worklist,
                recent,
                id: 0,
                position: 0,
            }
        });
    collection::vec(track, 0..24).prop_map(|mut tracks| {
        for (index, row) in tracks.iter_mut().enumerate() {
            row.track
                .path
                .push_str(&format!("/track-{index}.{}", row.track.container));
            row.track.track_key = format!("file:{}", row.track.path);
        }
        tracks
    })
}

fn sort_spec() -> impl Strategy<Value = SortSpec> {
    (
        sample::select(vec![
            SortField::Title,
            SortField::Artist,
            SortField::Album,
            SortField::AlbumArtist,
            SortField::Duration,
            SortField::Format,
            SortField::AddedAt,
            SortField::Path,
            SortField::Year,
            SortField::DiscNo,
            SortField::TrackNo,
            SortField::WorklistPosition,
        ]),
        any::<bool>(),
    )
        .prop_map(|(field, descending)| SortSpec {
            field,
            dir: if descending {
                SortDir::Desc
            } else {
                SortDir::Asc
            },
        })
}

fn filters() -> impl Strategy<Value = LibraryFilters> {
    (
        (
            option::weighted(0.2, sample::select(vec!["flac", "FLAC", "mp3"])),
            option::weighted(
                0.2,
                collection::vec(sample::select(vec!["FLAC", "m4a"]), 0..3),
            ),
            option::weighted(0.2, sample::select(vec!["flac", "aac"])),
            option::weighted(
                0.2,
                sample::select(vec!["/MUSIC/alpha", "/music/Mix%_", "/missing"]),
            ),
            option::weighted(0.2, any::<bool>()),
        ),
        (
            option::weighted(0.2, 64u16..321),
            option::weighted(0.2, 64u16..321),
            option::weighted(0.2, 1990i64..2025),
            option::weighted(0.2, 1990i64..2025),
        ),
        (
            option::weighted(
                0.2,
                collection::vec(
                    sample::select(vec![
                        MissingField::Title,
                        MissingField::Artist,
                        MissingField::Album,
                        MissingField::AlbumArtist,
                        MissingField::Genre,
                        MissingField::Year,
                        MissingField::TrackNo,
                        MissingField::Cover,
                    ]),
                    0..3,
                ),
            ),
            option::weighted(
                0.2,
                collection::vec(sample::select(vec![" custom_tag ", "UNSET"]), 0..3),
            ),
            option::weighted(
                0.2,
                collection::vec(
                    sample::select(vec![
                        AttentionReason::MissingFile,
                        AttentionReason::Unreadable,
                        AttentionReason::NoCover,
                        AttentionReason::NoTitle,
                        AttentionReason::NoArtist,
                        AttentionReason::NoAlbum,
                    ]),
                    0..3,
                ),
            ),
        ),
    )
        .prop_map(|(strings, ranges, lists)| LibraryFilters {
            format: strings.0.map(str::to_owned),
            formats: strings
                .1
                .map(|values| values.into_iter().map(str::to_owned).collect()),
            codec: strings.2.map(str::to_owned),
            path_prefix: strings.3.map(str::to_owned),
            has_cover: strings.4,
            min_bitrate: ranges.0.map(f64::from),
            max_bitrate: ranges.1.map(f64::from),
            min_year: ranges.2,
            max_year: ranges.3,
            missing_fields: lists.0,
            missing_tags: lists
                .1
                .map(|values| values.into_iter().map(str::to_owned).collect()),
            attention: lists.2,
        })
}

fn queries() -> impl Strategy<Value = LibraryQuery> {
    (
        any::<bool>(),
        option::of(sample::select(vec![
            "", " a ", "ALP", "mix", "%", "_", "\\", "夜", "\0b\0",
        ])),
        option::of(sample::subsequence(
            vec![
                SearchColumn::Title,
                SearchColumn::Artist,
                SearchColumn::Album,
                SearchColumn::AlbumArtist,
                SearchColumn::Genre,
                SearchColumn::Path,
            ],
            0..=6,
        )),
        option::of(sample::select(vec![
            LibraryView::All,
            LibraryView::Missing,
            LibraryView::NeedsAttention,
            LibraryView::RecentlyAdded,
        ])),
        option::of(sort_spec()),
        option::of(collection::vec(sort_spec(), 0..=3)),
        option::of(filters()),
        option::of(-2i64..28),
        option::of(prop_oneof![-2i64..26, Just(501)]),
    )
        .prop_map(
            |(scoped, text, search_fields, view, sort, then_by, filters, offset, limit)| {
                let position_sort = sort
                    .iter()
                    .chain(then_by.iter().flatten())
                    .any(|sort| sort.field == SortField::WorklistPosition);
                LibraryQuery {
                    worklist_id: (scoped || position_sort).then_some(1),
                    text: text.map(str::to_owned),
                    search_fields,
                    view,
                    sort,
                    then_by,
                    filters,
                    offset,
                    limit,
                }
            },
        )
}

fn empty(value: &Option<String>) -> bool {
    value.as_deref().is_none_or(str::is_empty)
}

fn attention(row: &FixtureTrack, reason: AttentionReason) -> bool {
    match reason {
        AttentionReason::MissingFile => row.missing,
        AttentionReason::Unreadable => row.track.scan_error.is_some(),
        AttentionReason::NoCover => !row.track.has_cover,
        AttentionReason::NoTitle => empty(&row.track.title),
        AttentionReason::NoArtist => empty(&row.track.artist),
        AttentionReason::NoAlbum => empty(&row.track.album),
    }
}

fn missing(track: &NewTrack, field: MissingField) -> bool {
    match field {
        MissingField::Title => empty(&track.title),
        MissingField::Artist => empty(&track.artist),
        MissingField::Album => empty(&track.album),
        MissingField::AlbumArtist => empty(&track.album_artist),
        MissingField::Genre => empty(&track.genre),
        MissingField::Year => track.year.is_none(),
        MissingField::TrackNo => track.track_no.is_none(),
        MissingField::Cover => !track.has_cover,
    }
}

fn matches(row: &FixtureTrack, query: &LibraryQuery) -> bool {
    let track = &row.track;
    if query.worklist_id.is_some() && !row.in_worklist {
        return false;
    }
    let reasons = [
        AttentionReason::MissingFile,
        AttentionReason::Unreadable,
        AttentionReason::NoCover,
        AttentionReason::NoTitle,
        AttentionReason::NoArtist,
        AttentionReason::NoAlbum,
    ];
    let view_matches = match query.view.unwrap_or(LibraryView::All) {
        LibraryView::All => true,
        LibraryView::Missing => row.missing,
        LibraryView::RecentlyAdded => row.recent,
        LibraryView::NeedsAttention => reasons.iter().any(|reason| attention(row, *reason)),
    };
    if !view_matches {
        return false;
    }
    let needle = query
        .text
        .as_deref()
        .unwrap_or("")
        .replace('\0', "")
        .trim()
        .to_ascii_lowercase();
    let searchable = [
        (SearchColumn::Title, track.title.as_deref()),
        (SearchColumn::Artist, track.artist.as_deref()),
        (SearchColumn::Album, track.album.as_deref()),
        (SearchColumn::AlbumArtist, track.album_artist.as_deref()),
        (SearchColumn::Genre, track.genre.as_deref()),
        (SearchColumn::Path, Some(track.path.as_str())),
    ];
    if !needle.is_empty()
        && !searchable.iter().any(|(column, text)| {
            query
                .search_fields
                .as_ref()
                .is_none_or(|fields| fields.is_empty() || fields.contains(column))
                && text.is_some_and(|text| text.to_ascii_lowercase().contains(&needle))
        })
    {
        return false;
    }
    let Some(filter) = &query.filters else {
        return true;
    };
    filter
        .format
        .as_ref()
        .is_none_or(|format| track.container == *format)
        && filter.formats.as_ref().is_none_or(|formats| {
            formats.is_empty()
                || formats
                    .iter()
                    .any(|format| track.container.eq_ignore_ascii_case(format))
        })
        && filter
            .codec
            .as_ref()
            .is_none_or(|codec| track.codec == *codec)
        && filter.path_prefix.as_ref().is_none_or(|prefix| {
            track
                .path
                .to_ascii_lowercase()
                .starts_with(&prefix.to_ascii_lowercase())
        })
        && filter
            .has_cover
            .is_none_or(|cover| track.has_cover == cover)
        && filter
            .min_bitrate
            .is_none_or(|min| track.bitrate.is_some_and(|value| value as f64 >= min))
        && filter
            .max_bitrate
            .is_none_or(|max| track.bitrate.is_some_and(|value| value as f64 <= max))
        && filter
            .min_year
            .is_none_or(|min| track.year.is_some_and(|value| value >= min))
        && filter
            .max_year
            .is_none_or(|max| track.year.is_some_and(|value| value <= max))
        && filter
            .missing_fields
            .iter()
            .flatten()
            .all(|field| missing(track, *field))
        && filter.missing_tags.iter().flatten().all(|key| {
            track
                .tags
                .get(&key.trim().to_ascii_uppercase())
                .is_none_or(|values| values.iter().all(String::is_empty))
        })
        && filter.attention.as_ref().is_none_or(|reasons| {
            reasons.is_empty() || reasons.iter().any(|reason| attention(row, *reason))
        })
}

fn compare(left: &FixtureTrack, right: &FixtureTrack, field: SortField) -> Ordering {
    let (a, b) = (&left.track, &right.track);
    match field {
        SortField::Title => a.title.cmp(&b.title),
        SortField::Artist => a.artist.cmp(&b.artist),
        SortField::Album => a.album.cmp(&b.album),
        SortField::AlbumArtist => a.album_artist.cmp(&b.album_artist),
        SortField::Duration => a.duration_ms.cmp(&b.duration_ms),
        SortField::Format => a.container.cmp(&b.container),
        SortField::AddedAt => left.recent.cmp(&right.recent),
        SortField::Path => a.path.cmp(&b.path),
        SortField::Year => a.year.cmp(&b.year),
        SortField::DiscNo => a.disc_no.cmp(&b.disc_no),
        SortField::TrackNo => a.track_no.cmp(&b.track_no),
        SortField::WorklistPosition => left.position.cmp(&right.position),
    }
}

// No repository SQL, result rows, or filtering helpers participate in this oracle.
fn reference_query(tracks: &[FixtureTrack], query: &LibraryQuery) -> (Vec<i64>, i64) {
    let mut rows: Vec<_> = tracks.iter().filter(|row| matches(row, query)).collect();
    let mut sorts: Vec<_> = query
        .sort
        .iter()
        .chain(query.then_by.iter().flatten())
        .copied()
        .collect();
    if sorts.is_empty() {
        sorts = [
            SortField::Artist,
            SortField::Album,
            SortField::DiscNo,
            SortField::TrackNo,
        ]
        .map(|field| SortSpec {
            field,
            dir: SortDir::Asc,
        })
        .to_vec();
    }
    rows.sort_by(|a, b| {
        sorts
            .iter()
            .map(|sort| {
                let order = compare(a, b, sort.field);
                if sort.dir == SortDir::Desc {
                    order.reverse()
                } else {
                    order
                }
            })
            .find(|order| !order.is_eq())
            .unwrap_or_else(|| a.id.cmp(&b.id))
    });
    let total = rows.len() as i64;
    let limit = query.limit.unwrap_or(100);
    let ids = if limit == 0 {
        Vec::new()
    } else {
        rows.into_iter()
            .skip(query.offset.unwrap_or(0).max(0) as usize)
            .take(limit.clamp(1, 500) as usize)
            .map(|row| row.id)
            .collect()
    };
    (ids, total)
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 64, ..Default::default() })]

    #[test]
    fn library_query_sql_matches_independent_filter(mut tracks in tracks(), mut query in queries()) {
        let db = LibraryDatabase::open_in_memory().expect("fixture database");
        let repo = LibraryRepository::new(db.clone());
        let inserted = repo.upsert_tracks(&tracks.iter().map(|row| row.track.clone()).collect::<Vec<_>>())
            .expect("insert generated tracks");
        for row in &mut tracks {
            row.id = inserted.track_ids_by_key[&row.track.track_key];
            // Dates far from the seven-day boundary keep the oracle independent of the clock.
            let added_at = if row.recent { "9999-01-01T00:00:00.000Z" } else { "2000-01-01T00:00:00.000Z" };
            db.with_conn(|conn| {
                conn.execute("UPDATE tracks SET added_at = ?1 WHERE id = ?2", (added_at, row.id))?;
                Ok(())
            }).expect("set fixture date");
        }
        repo.mark_missing_paths(&tracks.iter().filter(|row| row.missing).map(|row| row.track.path.clone()).collect::<Vec<_>>())
            .expect("mark fixture missing files");
        let ids: Vec<_> = tracks.iter_mut().rev().filter(|row| row.in_worklist)
            .enumerate().map(|(position, row)| { row.position = position; row.id }).collect();
        repo.add_tracks_to_worklist(db.default_worklist_id(), &ids).expect("fixture worklist");
        if query.worklist_id.is_some() {
            query.worklist_id = Some(db.default_worklist_id());
        }
        // Also exercise ordering on every available row when combined filters match nothing.
        let ordering_query = LibraryQuery {
            worklist_id: query.worklist_id,
            sort: query.sort,
            then_by: query.then_by.clone(),
            ..LibraryQuery::default()
        };
        for query in [&query, &ordering_query] {
            let expected = reference_query(&tracks, query);
            let actual = repo.query_tracks(query).expect("generated query is valid");
            prop_assert_eq!(actual.rows.iter().map(|row| row.id).collect::<Vec<_>>(), expected.0, "query: {:?}", query);
            prop_assert_eq!(actual.total, expected.1, "query: {:?}", query);
        }
    }
}
