//! Display text and table math shared by the track table.
//!
//! Duration, size, codec, and sample-spec strings follow `src/lib/api/client.ts`.

use std::cmp::Ordering;
use std::collections::{HashMap, HashSet, VecDeque};
use std::fmt::Write as _;
use std::sync::{Arc, LazyLock};

use gpui_kit::SharedString;
use rv_core::{
    ColumnAlign, ColumnId, LibraryFilters, LibraryQuery, LibraryView, SortDir, SortField, SortSpec,
    TrackRow,
};
use rv_db::MAX_SECONDARY_SORTS;
use rv_i18n::Locale;

use rv_ui_kit::format::{format_bytes, format_codec_label, format_duration, static_codec_label};

const EM_DASH: &str = "—";
pub(super) const MAX_ROW_DISPLAY_CACHE: usize = 1024;

/// Compact spec such as `FLAC 24/96 · 900k` or `FLAC 44.1kHz`. Empty input is `None`.
pub(super) fn format_compact_audio_spec(row: &TrackRow) -> Option<String> {
    let mut out = String::new();
    write_compact_audio_spec(&mut out, row).then_some(out)
}

/// [`rv_ui_kit::format::write_compact_audio_spec`] for a table row, reusing the cached badge.
fn write_compact_audio_spec(out: &mut String, row: &TrackRow) -> bool {
    let label = format_codec_label_shared(&row.container, &row.codec, row.cue_path.is_some());
    rv_ui_kit::format::write_compact_audio_spec(
        out,
        label.as_ref(),
        row.bit_depth,
        row.sample_rate,
        row.bitrate,
    )
}

fn added_at_slice(added_at: &str) -> &str {
    let trimmed = added_at.trim();
    if trimmed.is_empty() {
        return EM_DASH;
    }
    if let Some((idx, _)) = trimmed.char_indices().nth(10) {
        &trimmed[..idx]
    } else {
        trimmed
    }
}

/// `YYYY-MM-DD` when the timestamp has a 10-character date prefix.
pub(super) fn format_added_at(added_at: &str) -> String {
    added_at_slice(added_at).to_owned()
}

/// Health pill, in the same priority order as `track-table.tsx`.
pub(super) struct HealthSummary {
    pub label: String,
    pub issue: bool,
}

pub(super) fn summarize_health(row: &TrackRow, locale: Locale) -> HealthSummary {
    let (key, issue) = summarize_health_key(row);
    HealthSummary {
        label: rv_i18n::t(locale, key).to_owned(),
        issue,
    }
}

fn summarize_health_key(row: &TrackRow) -> (&'static str, bool) {
    if row.missing {
        ("library.table.health.missingFile", true)
    } else if row.scan_error {
        ("library.table.health.unreadable", true)
    } else if blank(row.title.as_deref()) {
        ("library.table.health.noTitle", true)
    } else if blank(row.artist.as_deref()) {
        ("library.table.health.noArtist", true)
    } else if blank(row.album.as_deref()) {
        ("library.table.health.noAlbum", true)
    } else if !row.has_cover {
        ("library.table.health.noCover", true)
    } else {
        ("library.table.health.ok", false)
    }
}

fn blank(value: Option<&str>) -> bool {
    value.unwrap_or("").trim().is_empty()
}

fn text_or_dash(value: Option<&str>) -> String {
    match value {
        Some(text) if !text.is_empty() => text.to_owned(),
        _ => EM_DASH.to_owned(),
    }
}

/// Visible text for one column. Cover is empty because the cell paints artwork.
pub(super) fn cell_text(row: &TrackRow, column: ColumnId, locale: Locale) -> String {
    match column {
        ColumnId::Cover => String::new(),
        ColumnId::Title => row
            .title
            .clone()
            .filter(|title| !title.trim().is_empty())
            .unwrap_or_else(|| rv_i18n::t(locale, "library.table.untitled").to_owned()),
        ColumnId::Artist => {
            if blank(row.artist.as_deref()) {
                rv_i18n::t(locale, "library.table.unknownArtist").to_owned()
            } else {
                row.artist.clone().unwrap_or_default()
            }
        }
        ColumnId::Album => {
            if blank(row.album.as_deref()) {
                rv_i18n::t(locale, "library.table.unknownAlbum").to_owned()
            } else {
                row.album.clone().unwrap_or_default()
            }
        }
        ColumnId::Format => format_codec_label(&row.container, &row.codec, row.cue_path.is_some()),
        ColumnId::Health => summarize_health(row, locale).label,
        ColumnId::Duration => format_duration(row.duration_ms),
        ColumnId::Genre => text_or_dash(row.genre.as_deref()),
        ColumnId::Year => row
            .year
            .map(|year| year.to_string())
            .unwrap_or_else(|| EM_DASH.to_owned()),
        ColumnId::TrackNo => row
            .track_no
            .map(|value| value.to_string())
            .unwrap_or_else(|| EM_DASH.to_owned()),
        ColumnId::DiscNo => row
            .disc_no
            .map(|value| value.to_string())
            .unwrap_or_else(|| EM_DASH.to_owned()),
        ColumnId::AlbumArtist => text_or_dash(row.album_artist.as_deref()),
        ColumnId::SampleSpec => {
            format_compact_audio_spec(row).unwrap_or_else(|| EM_DASH.to_owned())
        }
        ColumnId::Bitrate => row
            .bitrate
            .filter(|bitrate| *bitrate > 0)
            .map(|bitrate| format!("{bitrate}k"))
            .unwrap_or_else(|| EM_DASH.to_owned()),
        ColumnId::Size => format_bytes(row.size_bytes),
        ColumnId::Path => row.path.clone(),
        ColumnId::AddedAt => format_added_at(&row.added_at),
    }
}

pub(super) const fn column_index(column: ColumnId) -> usize {
    match column {
        ColumnId::Cover => 0,
        ColumnId::Title => 1,
        ColumnId::Artist => 2,
        ColumnId::Album => 3,
        ColumnId::Format => 4,
        ColumnId::Health => 5,
        ColumnId::Duration => 6,
        ColumnId::Genre => 7,
        ColumnId::Year => 8,
        ColumnId::TrackNo => 9,
        ColumnId::DiscNo => 10,
        ColumnId::AlbumArtist => 11,
        ColumnId::SampleSpec => 12,
        ColumnId::Bitrate => 13,
        ColumnId::Size => 14,
        ColumnId::Path => 15,
        ColumnId::AddedAt => 16,
    }
}

/// Codec badge that stays a static string for the common non-CUE codecs.
fn format_codec_label_shared(container: &str, codec: &str, cue: bool) -> SharedString {
    match static_codec_label(container, codec) {
        Some(base) if !cue => SharedString::new_static(base),
        _ => SharedString::from(format_codec_label(container, codec, cue)),
    }
}

fn text_or_dash_shared(value: Option<&str>) -> SharedString {
    match value {
        Some(text) if !text.is_empty() => SharedString::from(text.to_owned()),
        _ => SharedString::new_static(EM_DASH),
    }
}

/// Cached display strings and stable element IDs for a rendered table row.
pub(super) struct CachedRowDisplay {
    pub track_id: i64,
    pub row_id: SharedString,
    pub row_group: SharedString,
    pub play_id: SharedString,
    pub index_id: SharedString,
    pub index_label: SharedString,
    pub health_id: SharedString,
    pub health_pill_id: SharedString,
    pub format_id: SharedString,
    pub cover_open_id: SharedString,
    pub cue_badge_ids: Option<(SharedString, SharedString)>,
    pub readonly_badge_ids: Option<(SharedString, SharedString)>,
    pub single_drag_id: Arc<[i64]>,
    pub play_label: SharedString,
    pub pause_label: SharedString,
    pub cover_subtitle: Option<SharedString>,
    pub cover_hash: Option<SharedString>,
    pub health_issue: bool,
    pub cells: [SharedString; 17],
    pub cell_ids: [SharedString; 17],
}

fn scratch_shared(scratch: &mut String, f: impl FnOnce(&mut String)) -> SharedString {
    scratch.clear();
    f(scratch);
    SharedString::from(scratch.as_str())
}

impl CachedRowDisplay {
    pub(super) fn cell(&self, column: ColumnId) -> &SharedString {
        &self.cells[column_index(column)]
    }

    pub(super) fn cell_id(&self, column: ColumnId) -> &SharedString {
        &self.cell_ids[column_index(column)]
    }

    fn build(index: usize, row: &TrackRow, locale: Locale, scratch: &mut String) -> Self {
        let track_id = row.id;
        let title = row
            .title
            .as_deref()
            .filter(|title| !title.trim().is_empty())
            .map_or_else(
                || SharedString::new_static(rv_i18n::t(locale, "library.table.untitled")),
                SharedString::from,
            );
        let artist_blank = blank(row.artist.as_deref());
        let artist = if artist_blank {
            SharedString::new_static(rv_i18n::t(locale, "library.table.unknownArtist"))
        } else {
            SharedString::from(row.artist.as_deref().unwrap_or_default())
        };
        let album = if blank(row.album.as_deref()) {
            SharedString::new_static(rv_i18n::t(locale, "library.table.unknownAlbum"))
        } else {
            SharedString::from(row.album.as_deref().unwrap_or_default())
        };
        let format = format_codec_label_shared(&row.container, &row.codec, row.cue_path.is_some());
        let (health_key, health_issue) = summarize_health_key(row);
        let health = SharedString::new_static(rv_i18n::t(locale, health_key));
        let duration = if row.duration_ms <= 0 {
            SharedString::new_static("0:00")
        } else {
            SharedString::from(format_duration(row.duration_ms))
        };
        let genre = text_or_dash_shared(row.genre.as_deref());
        let year = row.year.map_or_else(
            || SharedString::new_static(EM_DASH),
            |value| {
                scratch_shared(scratch, |s| {
                    let _ = write!(s, "{value}");
                })
            },
        );
        let track_no = row.track_no.map_or_else(
            || SharedString::new_static(EM_DASH),
            |value| {
                scratch_shared(scratch, |s| {
                    let _ = write!(s, "{value}");
                })
            },
        );
        let disc_no = row.disc_no.map_or_else(
            || SharedString::new_static(EM_DASH),
            |value| {
                scratch_shared(scratch, |s| {
                    let _ = write!(s, "{value}");
                })
            },
        );
        let album_artist = text_or_dash_shared(row.album_artist.as_deref());
        let sample_spec = {
            scratch.clear();
            if write_compact_audio_spec(scratch, row) {
                SharedString::from(scratch.as_str())
            } else {
                SharedString::new_static(EM_DASH)
            }
        };
        let bitrate = row.bitrate.filter(|b| *b > 0).map_or_else(
            || SharedString::new_static(EM_DASH),
            |b| {
                scratch_shared(scratch, |s| {
                    let _ = write!(s, "{b}k");
                })
            },
        );
        let size = if row.size_bytes <= 0 {
            SharedString::new_static("0 B")
        } else {
            SharedString::from(format_bytes(row.size_bytes))
        };
        let path = SharedString::from(row.path.as_str());
        let added_at = {
            let slice = added_at_slice(&row.added_at);
            if slice == EM_DASH {
                SharedString::new_static(EM_DASH)
            } else {
                SharedString::from(slice)
            }
        };

        let play_label = SharedString::from(rv_i18n::t_args(
            locale,
            "library.table.playTrack",
            &[("title", title.as_ref())],
        ));
        let pause_label = SharedString::from(rv_i18n::t_args(
            locale,
            "library.table.pauseTrack",
            &[("title", title.as_ref())],
        ));
        let cover_subtitle = (!artist_blank).then(|| artist.clone());
        let cover_hash = row.cover_hash.as_deref().map(SharedString::from);
        let cells = [
            SharedString::new_static(""),
            title,
            artist,
            album,
            format,
            health,
            duration,
            genre,
            year,
            track_no,
            disc_no,
            album_artist,
            sample_spec,
            bitrate,
            size,
            path,
            added_at,
        ];
        let cell_ids = std::array::from_fn(|col_idx| {
            scratch_shared(scratch, |s| {
                let _ = write!(s, "cell-{}-{track_id}", ColumnId::ALL[col_idx].as_str());
            })
        });
        let cue_badge_ids = row.cue_path.is_some().then(|| {
            (
                scratch_shared(scratch, |s| {
                    let _ = write!(s, "cue-badge-{track_id}");
                }),
                scratch_shared(scratch, |s| {
                    let _ = write!(s, "cue-badge-{track_id}-pill");
                }),
            )
        });
        let readonly_badge_ids = (!row.writable).then(|| {
            (
                scratch_shared(scratch, |s| {
                    let _ = write!(s, "readonly-badge-{track_id}");
                }),
                scratch_shared(scratch, |s| {
                    let _ = write!(s, "readonly-badge-{track_id}-pill");
                }),
            )
        });

        Self {
            track_id,
            row_id: scratch_shared(scratch, |s| {
                let _ = write!(s, "track-row-{track_id}");
            }),
            row_group: scratch_shared(scratch, |s| {
                let _ = write!(s, "track-row-group-{track_id}");
            }),
            play_id: scratch_shared(scratch, |s| {
                let _ = write!(s, "track-play-{track_id}");
            }),
            index_id: scratch_shared(scratch, |s| {
                let _ = write!(s, "track-index-{track_id}");
            }),
            index_label: scratch_shared(scratch, |s| {
                let _ = write!(s, "{:02}", index + 1);
            }),
            health_id: scratch_shared(scratch, |s| {
                let _ = write!(s, "health-{track_id}");
            }),
            health_pill_id: scratch_shared(scratch, |s| {
                let _ = write!(s, "health-{track_id}-pill");
            }),
            format_id: scratch_shared(scratch, |s| {
                let _ = write!(s, "format-{track_id}");
            }),
            cover_open_id: scratch_shared(scratch, |s| {
                let _ = write!(s, "cover-open-{track_id}");
            }),
            cue_badge_ids,
            readonly_badge_ids,
            single_drag_id: Arc::from([track_id]),
            play_label,
            pause_label,
            cover_subtitle,
            cover_hash,
            health_issue,
            cells,
            cell_ids,
        }
    }
}

/// Bounded per-row display cache invalidated only when `tracks_revision` or `locale` changes.
pub(super) struct RowDisplayCache {
    revision: u64,
    locale: Locale,
    slots: Vec<Option<Arc<CachedRowDisplay>>>,
    resident: VecDeque<usize>,
    scratch: String,
}

impl Default for RowDisplayCache {
    fn default() -> Self {
        Self {
            revision: u64::MAX,
            locale: Locale::EnUs,
            slots: Vec::new(),
            resident: VecDeque::new(),
            scratch: String::with_capacity(64),
        }
    }
}

impl RowDisplayCache {
    pub(super) fn prepare(&mut self, revision: u64, locale: Locale, len: usize) {
        if self.revision == revision && self.locale == locale && self.slots.len() == len {
            return;
        }
        self.revision = revision;
        self.locale = locale;
        for idx in self.resident.drain(..) {
            if let Some(slot) = self.slots.get_mut(idx) {
                *slot = None;
            }
        }
        if self.slots.len() != len {
            self.slots.resize(len, None);
        }
    }

    pub(super) fn get_or_insert(
        &mut self,
        index: usize,
        row: &TrackRow,
        locale: Locale,
    ) -> Arc<CachedRowDisplay> {
        if let Some(Some(cached)) = self.slots.get(index)
            && cached.track_id == row.id
        {
            return Arc::clone(cached);
        }
        let built = Arc::new(CachedRowDisplay::build(
            index,
            row,
            locale,
            &mut self.scratch,
        ));
        if index < self.slots.len() {
            if self.slots[index].is_none() {
                while self.resident.len() >= MAX_ROW_DISPLAY_CACHE {
                    let Some(evict) = self.resident.pop_front() else {
                        break;
                    };
                    if let Some(slot) = self.slots.get_mut(evict) {
                        *slot = None;
                    }
                }
                self.resident.push_back(index);
            }
            self.slots[index] = Some(Arc::clone(&built));
        }
        built
    }

    #[cfg(test)]
    pub(super) fn resident_len(&self) -> usize {
        self.resident.len()
    }
}

/// Two-digit row number. Values past 99 keep their full decimal width.
pub(super) fn row_index_label(index: usize) -> String {
    format!("{:02}", index + 1)
}

pub(super) fn index_column_width(total: i64) -> f32 {
    if total >= 1000 { 48.0 } else { 38.0 }
}

/// `ColumnAlign::Left` paints on the right in RTL. Center stays centered.
pub(super) fn visual_align_name(align: ColumnAlign, rtl: bool) -> &'static str {
    match align {
        ColumnAlign::Center => "center",
        ColumnAlign::Left if rtl => "right",
        ColumnAlign::Left => "left",
        ColumnAlign::Right if rtl => "left",
        ColumnAlign::Right => "right",
    }
}

/// Compares two keys produced by [`collation_key`]: numeric runs by value, other characters
/// by their en-US collator band.
pub(super) fn compare_collated(left: &str, right: &str) -> Ordering {
    let mut left = left;
    let mut right = right;
    while let (Some(a), Some(b)) = (left.chars().next(), right.chars().next()) {
        if a.is_ascii_digit() && b.is_ascii_digit() {
            let (a, rest_left) = left.split_at(left.bytes().take_while(u8::is_ascii_digit).count());
            let (b, rest_right) =
                right.split_at(right.bytes().take_while(u8::is_ascii_digit).count());
            let a = a.trim_start_matches('0');
            let b = b.trim_start_matches('0');
            let order = a.len().cmp(&b.len()).then_with(|| a.cmp(b));
            if order != Ordering::Equal {
                return order;
            }
            left = rest_left;
            right = rest_right;
        } else if a == b {
            left = &left[a.len_utf8()..];
            right = &right[b.len_utf8()..];
        } else {
            return collation_weight(a).cmp(&collation_weight(b));
        }
    }
    left.len().cmp(&right.len())
}

fn collation_weight(ch: char) -> (usize, u32) {
    // Common punctuation and symbols in en-US Intl.Collator order.
    const KNOWN: [&str; 3] = [
        "\t\n\x0b\x0c\r _-‐‑‒–—―〜・,،、;；:：!¡?¿.。··'‘’‚‛‹›\"“”„«»()[]{}⟨⟩【】§¶@*/\\&#%†‡•‣",
        "`^°©®↑↓+±÷×<=>|~−∞◦☀☃★☆♡♥♦♪♬⚡✓✔♭♯🎵🏷💰💿😀🚀",
        "¤¢$£¥₩€₹₿",
    ];
    static CLASSES: LazyLock<regex::RegexSet> = LazyLock::new(|| {
        regex::RegexSet::new([r"\p{P}", r"[\p{S}--\p{Sc}]", r"\p{Sc}"])
            .expect("valid Unicode classes")
    });
    if ch.is_ascii_alphanumeric() {
        return (KNOWN.len(), ch as u32);
    }
    for (band, known) in KNOWN.iter().enumerate() {
        if let Some(index) = known.find(ch) {
            return (band, index as u32);
        }
    }
    // shortcut: unlisted symbols use code point order within their band until ICU is available.
    CLASSES
        .matches(ch.encode_utf8(&mut [0; 4]))
        .iter()
        .next()
        .map_or((KNOWN.len(), ch as u32), |band| {
            (band, KNOWN[band].len() as u32 + ch as u32)
        })
}

pub(super) fn collation_key(text: &str) -> String {
    // shortcut: primary weights use Unicode base letters, use an ICU collator when available.
    static ACCENTS: LazyLock<HashMap<char, char>> = LazyLock::new(|| {
        [
            ('a', "àáâãäåāăąǎǟǡǻȁȃȧḁạảấầẩẫậắằẳẵặ"),
            ('b', "ḃḅḇ"),
            ('c', "çćĉċčḉ"),
            ('d', "ďḋḍḏḑḓđð"),
            ('e', "èéêëēĕėęěȅȇȩḕḗḙḛḝẹẻẽếềểễệ"),
            ('f', "ḟ"),
            ('g', "ĝğġģǧǵḡ"),
            ('h', "ĥȟḣḥḧḩḫẖħ"),
            ('i', "ìíîïĩīĭįǐȉȋḭḯỉị"),
            ('j', "ĵǰ"),
            ('k', "ķǩḱḳḵ"),
            ('l', "ĺļľḷḹḻḽł"),
            ('m', "ḿṁṃ"),
            ('n', "ñńņňǹṅṇṉṋ"),
            ('o', "òóôõöōŏőơǒǫǭȍȏȫȭȯȱṍṏṑṓọỏốồổỗộớờởỡợøǿ"),
            ('p', "ṕṗ"),
            ('r', "ŕŗřȑȓṙṛṝṟ"),
            ('s', "śŝşšșṡṣṥṧṩ"),
            ('t', "ţťțṫṭṯṱẗ"),
            ('u', "ùúûüũūŭůűųưǔǖǘǚǜȕȗṳṵṷṹṻụủứừửữự"),
            ('v', "ṽṿ"),
            ('w', "ŵẁẃẅẇẉẘ"),
            ('x', "ẋẍ"),
            ('y', "ýÿŷȳẏẙỳỵỷỹ"),
            ('z', "źżžẑẓẕ"),
            ('æ', "ǣǽ"),
            ('ſ', "ẛ"),
            ('ʒ', "ǯ"),
            ('α', "άἀἁἂἃἄἅἆἇὰάᾀᾁᾂᾃᾄᾅᾆᾇᾰᾱᾲᾳᾴᾶᾷ"),
            ('ε', "έἐἑἒἓἔἕὲέ"),
            ('η', "ήἠἡἢἣἤἥἦἧὴήᾐᾑᾒᾓᾔᾕᾖᾗῂῃῄῆῇ"),
            ('ι', "ΐίϊἰἱἲἳἴἵἶἷὶίῐῑῒΐῖῗ"),
            ('ο', "όὀὁὂὃὄὅὸό"),
            ('ρ', "ῤῥ"),
            ('υ', "ΰϋύὐὑὒὓὔὕὖὗὺύῠῡῢΰῦῧ"),
            ('ω', "ώὠὡὢὣὤὥὦὧὼώᾠᾡᾢᾣᾤᾥᾦᾧῲῳῴῶῷ"),
            ('а', "ӑӓ"),
            ('г', "ѓ"),
            ('е', "ѐёӗ"),
            ('ж', "ӂӝ"),
            ('з', "ӟ"),
            ('и', "ѝӣӥ"),
            ('к', "ќ"),
            ('о', "ӧ"),
            ('у', "ўӯӱӳ"),
            ('ч', "ӵ"),
            ('ы', "ӹ"),
            ('э', "ӭ"),
            ('і', "ї"),
            ('ѵ', "ѷ"),
            ('ә', "ӛ"),
            ('ө', "ӫ"),
            ('ہ', "ۂ"),
            ('ے', "ۓ"),
            ('ە', "ۀ"),
            ('᾿', "῍῎῏"),
            ('῾', "῝῞῟"),
        ]
        .into_iter()
        .flat_map(|(base, variants)| variants.chars().map(move |variant| (variant, base)))
        .collect()
    });
    static MARKS: LazyLock<regex::Regex> = LazyLock::new(|| {
        regex::Regex::new(r"[\p{M}&&\p{Diacritic}]").expect("valid Unicode class")
    });
    const DECIMAL_ZEROS: &[u32] = &[
        0x30, 0x660, 0x6f0, 0x7c0, 0x966, 0x9e6, 0xa66, 0xae6, 0xb66, 0xbe6, 0xc66, 0xce6, 0xd66,
        0xde6, 0xe50, 0xed0, 0xf20, 0x1040, 0x1090, 0x17e0, 0x1810, 0x1946, 0x19d0, 0x1a80, 0x1a90,
        0x1b50, 0x1bb0, 0x1c40, 0x1c50, 0xa620, 0xa8d0, 0xa900, 0xa9d0, 0xa9f0, 0xaa50, 0xabf0,
        0xff10, 0x104a0, 0x10d30, 0x10d40, 0x11066, 0x110f0, 0x11136, 0x111d0, 0x112f0, 0x11450,
        0x114d0, 0x11650, 0x116c0, 0x116d0, 0x116da, 0x11730, 0x118e0, 0x11950, 0x11bf0, 0x11c50,
        0x11d50, 0x11da0, 0x11de0, 0x11f50, 0x16130, 0x16a60, 0x16ac0, 0x16b50, 0x16d70, 0x1ccf0,
        0x1d7ce, 0x1d7d8, 0x1d7e2, 0x1d7ec, 0x1d7f6, 0x1e140, 0x1e2f0, 0x1e4f0, 0x1e5f1, 0x1e950,
        0x1fbf0,
    ];

    let lower = text.to_lowercase();
    let mut key = String::with_capacity(lower.len());
    for ch in MARKS.replace_all(&lower, "").chars() {
        match ACCENTS.get(&ch).copied().unwrap_or(ch) {
            'æ' => key.push_str("ae"),
            'œ' => key.push_str("oe"),
            'ß' => key.push_str("ss"),
            'ς' => key.push('σ'),
            '…' => key.push_str("..."),
            '‑' => key.push('‐'),
            '；' => key.push(';'),
            '：' => key.push(':'),
            '·' => key.push('·'),
            '‘' | '’' | '‚' | '‛' => key.push('\''),
            '“' | '”' | '„' => key.push('"'),
            ch if ch.is_ascii() => key.push(ch),
            ch => {
                let code = ch as u32;
                let index = DECIMAL_ZEROS.partition_point(|base| *base <= code);
                let digit = code - DECIMAL_ZEROS[index - 1];
                key.push(if digit < 10 {
                    (b'0' + digit as u8) as char
                } else {
                    ch
                });
            }
        }
    }
    key
}

/// Plain header click once secondary keys exist: clear `then_by` and cycle
/// `Asc -> Desc -> WorklistPosition`, or start at `Asc` for a new field.
pub(super) fn plain_sort_replacing_secondary(
    query: &LibraryQuery,
    field: SortField,
) -> LibraryQuery {
    let mut next = query.clone();
    next.then_by = None;
    next.sort = match query.sort {
        Some(spec) if spec.field == field && spec.dir == SortDir::Asc => Some(SortSpec {
            field,
            dir: SortDir::Desc,
        }),
        Some(spec) if spec.field == field && spec.dir == SortDir::Desc => Some(SortSpec {
            field: SortField::WorklistPosition,
            dir: SortDir::Asc,
        }),
        _ => Some(SortSpec {
            field,
            dir: SortDir::Asc,
        }),
    };
    next
}

/// Shift+click multi-sort. Secondary keys stay at or below [`MAX_SECONDARY_SORTS`].
pub(super) fn shift_sort(query: &LibraryQuery, field: SortField) -> LibraryQuery {
    let mut next = query.clone();
    let manual = matches!(
        next.sort,
        None | Some(SortSpec {
            field: SortField::WorklistPosition,
            ..
        })
    );
    if manual {
        next.sort = Some(SortSpec {
            field,
            dir: SortDir::Asc,
        });
        drop_then_field(&mut next, field);
        return next;
    }
    if next.sort.map(|spec| spec.field) == Some(field) {
        if let Some(spec) = next.sort.as_mut() {
            spec.dir = flip_dir(spec.dir);
        }
        return next;
    }
    let mut then_by = next.then_by.take().unwrap_or_default();
    if let Some(existing) = then_by.iter_mut().find(|spec| spec.field == field) {
        if existing.dir == SortDir::Asc {
            existing.dir = SortDir::Desc;
        } else {
            then_by.retain(|spec| spec.field != field);
        }
    } else if then_by.len() < MAX_SECONDARY_SORTS {
        then_by.push(SortSpec {
            field,
            dir: SortDir::Asc,
        });
    } else {
        then_by.remove(0);
        then_by.push(SortSpec {
            field,
            dir: SortDir::Asc,
        });
    }
    next.then_by = if then_by.is_empty() {
        None
    } else {
        Some(then_by)
    };
    next
}

fn drop_then_field(query: &mut LibraryQuery, field: SortField) {
    let mut then_by = query.then_by.take().unwrap_or_default();
    then_by.retain(|spec| spec.field != field);
    query.then_by = if then_by.is_empty() {
        None
    } else {
        Some(then_by)
    };
}

pub(super) fn flip_dir(dir: SortDir) -> SortDir {
    match dir {
        SortDir::Asc => SortDir::Desc,
        SortDir::Desc => SortDir::Asc,
    }
}

/// Primary rank is 1 and each secondary key follows, but only while `then_by` is used.
pub(super) fn sort_mark_parts(
    sort: Option<SortSpec>,
    then_by: Option<&[SortSpec]>,
    field: SortField,
) -> Option<(Option<u8>, SortDir)> {
    let secondary = then_by.is_some_and(|specs| !specs.is_empty());
    if let Some(spec) = sort.filter(|spec| spec.field == field) {
        let rank = if secondary { Some(1) } else { None };
        return Some((rank, spec.dir));
    }
    let then_by = then_by?;
    let index = then_by.iter().position(|spec| spec.field == field)?;
    let rank = u8::try_from(index + 2).unwrap_or(u8::MAX);
    Some((Some(rank), then_by[index].dir))
}

pub(super) fn filters_active(filters: &LibraryFilters) -> bool {
    filters.format.is_some()
        || filters
            .formats
            .as_ref()
            .is_some_and(|items| !items.is_empty())
        || filters.codec.is_some()
        || filters
            .path_prefix
            .as_ref()
            .is_some_and(|path| !path.is_empty())
        || filters.has_cover.is_some()
        || filters.min_bitrate.is_some()
        || filters.max_bitrate.is_some()
        || filters.min_year.is_some()
        || filters.max_year.is_some()
        || filters
            .missing_fields
            .as_ref()
            .is_some_and(|items| !items.is_empty())
        || filters
            .missing_tags
            .as_ref()
            .is_some_and(|items| !items.is_empty())
        || filters
            .attention
            .as_ref()
            .is_some_and(|items| !items.is_empty())
}

pub(super) fn search_active(query: &LibraryQuery) -> bool {
    query
        .text
        .as_ref()
        .is_some_and(|text| !text.trim().is_empty())
}

pub(super) fn view_filtered(query: &LibraryQuery) -> bool {
    matches!(
        query.view,
        Some(LibraryView::NeedsAttention | LibraryView::RecentlyAdded | LibraryView::Missing)
    )
}

/// Drag every selected row when the origin is inside a multi-selection.
#[cfg(test)]
pub(super) fn drag_track_ids(
    ordered_selection: &Arc<[i64]>,
    selected: bool,
    origin: i64,
) -> Arc<[i64]> {
    if selected && ordered_selection.len() > 1 {
        Arc::clone(ordered_selection)
    } else {
        Arc::from([origin])
    }
}

pub(super) fn drag_track_ids_cached(
    ordered_selection: &Arc<[i64]>,
    selected: bool,
    single_drag_id: &Arc<[i64]>,
) -> Arc<[i64]> {
    if selected && ordered_selection.len() > 1 {
        Arc::clone(ordered_selection)
    } else {
        Arc::clone(single_drag_id)
    }
}

/// Return whether `insertion_reorder(order, dragged, slot)` would alter `order`, without allocating.
#[cfg(test)]
pub(super) fn insertion_would_change(order: &[i64], dragged: &[i64], slot: usize) -> bool {
    if dragged.is_empty() || order.is_empty() {
        return false;
    }
    let clamped = slot.min(order.len());
    let set = (dragged.len() > 8).then(|| dragged.iter().copied().collect::<HashSet<_>>());
    let is_dragged = |id: i64| match &set {
        Some(set) => set.contains(&id),
        None => dragged.contains(&id),
    };
    let mut moving_total = 0_usize;
    let mut unselected_before = 0_usize;
    let mut first_moving = None;
    let mut last_moving = 0_usize;
    for (idx, &id) in order.iter().enumerate() {
        if is_dragged(id) {
            if first_moving.is_none() {
                first_moving = Some(idx);
            }
            last_moving = idx;
            moving_total += 1;
        } else if idx < clamped {
            unselected_before += 1;
        }
    }
    let Some(first) = first_moving else {
        return false;
    };
    let contiguous = last_moving - first + 1 == moving_total;
    !contiguous || first != unselected_before
}

/// Move the dragged ids, preserving their relative order, into a row-boundary slot.
pub(super) fn insertion_reorder(order: &[i64], dragged: &[i64], slot: usize) -> Vec<i64> {
    let dragged_set = dragged.iter().copied().collect::<HashSet<_>>();
    let moving = order
        .iter()
        .copied()
        .filter(|id| dragged_set.contains(id))
        .collect::<Vec<_>>();
    if moving.is_empty() {
        return order.to_vec();
    }
    let clamped = slot.min(order.len());
    let remaining = order
        .iter()
        .copied()
        .filter(|id| !dragged_set.contains(id))
        .collect::<Vec<_>>();
    let unselected_before = order
        .iter()
        .take(clamped)
        .filter(|id| !dragged_set.contains(id))
        .count();
    let mut next = Vec::with_capacity(order.len());
    next.extend(remaining.iter().copied().take(unselected_before));
    next.extend(moving);
    next.extend(remaining.iter().copied().skip(unselected_before));
    next
}

/// Slide every selected id one slot. A contiguous selection moves as one block.
pub(super) fn move_selection(order: &[i64], selected: &[i64], delta: i32) -> Vec<i64> {
    if delta == 0 || selected.is_empty() {
        return order.to_vec();
    }
    let selected_set = selected.iter().copied().collect::<HashSet<_>>();
    let mut next = order.to_vec();
    if delta < 0 {
        for index in 1..next.len() {
            if selected_set.contains(&next[index]) && !selected_set.contains(&next[index - 1]) {
                next.swap(index, index - 1);
            }
        }
    } else {
        for index in (1..next.len()).rev() {
            if selected_set.contains(&next[index - 1]) && !selected_set.contains(&next[index]) {
                next.swap(index - 1, index);
            }
        }
    }
    next
}

pub(super) fn reorder_columns(order: &[ColumnId], from: ColumnId, to: ColumnId) -> Vec<ColumnId> {
    if from == to {
        return order.to_vec();
    }
    let Some(from_index) = order.iter().position(|column| *column == from) else {
        return order.to_vec();
    };
    let Some(to_index) = order.iter().position(|column| *column == to) else {
        return order.to_vec();
    };
    let mut next = order.to_vec();
    next.remove(from_index);
    next.insert(to_index, from);
    next
}

pub(super) fn resolved_widths(
    columns: &[ColumnId],
    auto: bool,
    available_width: f32,
    weights: &HashMap<ColumnId, f64>,
    manual: &std::collections::BTreeMap<String, i64>,
) -> Vec<(ColumnId, f32)> {
    if auto {
        let mut effective_weights = weights.clone();
        effective_weights.entry(ColumnId::Health).or_insert(7.0);
        let sized = rv_core::compute_auto_sized_column_widths(
            columns,
            f64::from(available_width.max(320.0)),
            &effective_weights,
        );
        return columns
            .iter()
            .copied()
            .map(|column| {
                let fallback = if column == ColumnId::Health {
                    84
                } else {
                    rv_core::column_meta(column).default_width
                };
                let width = sized.get(&column).copied().unwrap_or(fallback);
                (column, width as f32)
            })
            .collect();
    }
    columns
        .iter()
        .copied()
        .map(|column| {
            let fallback = if column == ColumnId::Health {
                84
            } else {
                i64::from(rv_core::column_meta(column).default_width)
            };
            let width = manual.get(column.as_str()).copied().unwrap_or(fallback);
            (column, clamp_column_width(column, width as f32))
        })
        .collect()
}

pub(super) fn clamp_column_width(column: ColumnId, width: f32) -> f32 {
    width
        .round()
        .clamp(rv_core::column_meta(column).min_width as f32, 2000.)
}

/// Manual order is "no sort" or worklist position ascending.
pub(crate) fn manual_order(query: &LibraryQuery) -> bool {
    matches!(
        query.sort,
        None | Some(SortSpec {
            field: SortField::WorklistPosition,
            dir: SortDir::Asc,
        })
    )
}

pub(crate) fn worklist_position_query(query: &LibraryQuery) -> LibraryQuery {
    let mut next = query.clone();
    next.sort = Some(SortSpec {
        field: SortField::WorklistPosition,
        dir: SortDir::Asc,
    });
    next.then_by = None;
    next
}
