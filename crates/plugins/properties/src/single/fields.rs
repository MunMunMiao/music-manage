use std::collections::BTreeMap;
use std::path::Path;

use rv_core::{FieldAction, TrackDetail};

use super::{CUE_KEYS, STANDARD_KEYS};
use rv_core::js_trim;

pub(super) fn fields_from_detail(track: &TrackDetail) -> BTreeMap<String, String> {
    let mut fields = BTreeMap::new();
    fields.insert(
        "TITLE".to_owned(),
        track.row.title.clone().unwrap_or_default(),
    );
    fields.insert(
        "ARTIST".to_owned(),
        track.row.artist.clone().unwrap_or_default(),
    );
    fields.insert(
        "ALBUM".to_owned(),
        track.row.album.clone().unwrap_or_default(),
    );
    fields.insert(
        "ALBUMARTIST".to_owned(),
        track.row.album_artist.clone().unwrap_or_default(),
    );
    fields.insert(
        "GENRE".to_owned(),
        track.row.genre.clone().unwrap_or_default(),
    );
    fields.insert(
        "DATE".to_owned(),
        track
            .row
            .year
            .map(|year| year.to_string())
            .unwrap_or_default(),
    );
    fields.insert(
        "TRACKNUMBER".to_owned(),
        track
            .row
            .track_no
            .map(|value| value.to_string())
            .unwrap_or_default(),
    );
    fields.insert(
        "TRACKTOTAL".to_owned(),
        track
            .row
            .track_total
            .map(|value| value.to_string())
            .or_else(|| first_tag(&track.tags, "TRACKTOTAL"))
            .unwrap_or_default(),
    );
    fields.insert(
        "DISCNUMBER".to_owned(),
        track
            .row
            .disc_no
            .map(|value| value.to_string())
            .unwrap_or_default(),
    );
    fields.insert(
        "DISCTOTAL".to_owned(),
        track
            .row
            .disc_total
            .map(|value| value.to_string())
            .or_else(|| first_tag(&track.tags, "DISCTOTAL"))
            .unwrap_or_default(),
    );
    fields.insert(
        "COMMENT".to_owned(),
        track.comment.clone().unwrap_or_default(),
    );
    fields.insert(
        "COMPOSER".to_owned(),
        first_tag(&track.tags, "COMPOSER").unwrap_or_default(),
    );
    fields.insert(
        "LYRICIST".to_owned(),
        first_tag(&track.tags, "LYRICIST").unwrap_or_default(),
    );
    fields.insert(
        "BPM".to_owned(),
        first_tag(&track.tags, "BPM").unwrap_or_default(),
    );
    fields
}

fn first_tag(tags: &BTreeMap<String, Vec<String>>, key: &str) -> Option<String> {
    tags.get(key)
        .and_then(|values| values.first())
        .cloned()
        .filter(|value| !value.is_empty())
}

#[cfg_attr(
    not(feature = "test-support"),
    expect(unreachable_pub, reason = "Used by plugin integration tests")
)]
pub fn write_exported_cover(source: &Path, destination: &Path) -> std::io::Result<()> {
    use std::io::Write as _;
    let bytes = std::fs::read(source)?;
    let parent = destination
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let staging = parent.join(format!(".mm-cover-{}", uuid::Uuid::new_v4()));
    let mut output = std::fs::File::create_new(&staging)?;
    let result = (|| {
        output.write_all(&bytes)?;
        output.sync_all()?;
        drop(output);
        std::fs::rename(&staging, destination)
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&staging);
    }
    result
}

/// Changed tag map for one track. CUE sheets only emit the six writable keys.
#[cfg_attr(
    not(feature = "test-support"),
    expect(unreachable_pub, reason = "Used by plugin integration tests")
)]
pub fn compute_fields_delta(
    baseline_fields: &BTreeMap<String, String>,
    fields: &BTreeMap<String, String>,
    baseline_tags: &BTreeMap<String, Vec<String>>,
    raw_tags: &BTreeMap<String, Vec<String>>,
    is_cue: bool,
) -> BTreeMap<String, FieldAction> {
    let mut delta = BTreeMap::new();
    for &key in STANDARD_KEYS {
        if is_cue && !CUE_KEYS.contains(&key) {
            continue;
        }
        let current = fields.get(key).map_or("", |value| js_trim(value));
        let original = baseline_fields.get(key).map_or("", |value| js_trim(value));
        if current != original {
            delta.insert(
                key.to_owned(),
                if current.is_empty() {
                    FieldAction::Clear
                } else {
                    FieldAction::Set {
                        values: vec![current.to_owned()],
                    }
                },
            );
        }
    }
    if is_cue {
        return delta;
    }
    for (key, values) in raw_tags {
        if values.join("\0")
            != baseline_tags
                .get(key)
                .map_or(String::new(), |v| v.join("\0"))
        {
            delta.insert(key.clone(), tag_action(tag_values(raw_tags, key)));
        }
    }
    for key in baseline_tags
        .keys()
        .filter(|key| !raw_tags.contains_key(*key))
    {
        delta.insert(key.clone(), FieldAction::Clear);
    }
    delta
}

fn tag_action(values: Vec<String>) -> FieldAction {
    if values.is_empty() {
        FieldAction::Clear
    } else {
        FieldAction::Set { values }
    }
}

fn tag_values(tags: &BTreeMap<String, Vec<String>>, key: &str) -> Vec<String> {
    tags.get(key)
        .into_iter()
        .flatten()
        .map(|value| js_trim(value))
        .filter(|value| !value.is_empty())
        .map(str::to_owned)
        .collect()
}

pub(super) fn raw_texts_from_tags(
    tags: &BTreeMap<String, Vec<String>>,
) -> BTreeMap<String, String> {
    tags.iter()
        .map(|(key, values)| (key.clone(), values.join("; ")))
        .collect()
}

pub(super) fn split_raw_values(text: &str) -> Vec<String> {
    text.split(';').map(js_trim).map(str::to_owned).collect()
}
