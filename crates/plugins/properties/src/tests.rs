use std::collections::BTreeMap;

use rv_core::FieldAction;

use crate::single::{compute_fields_delta, write_exported_cover};

fn write_png(path: &std::path::Path) {
    image::RgbaImage::from_pixel(1, 1, image::Rgba([255, 0, 0, 255]))
        .save(path)
        .expect("png");
}

#[test]
fn write_exported_cover_overwrites_existing_file() {
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("embedded.png");
    let destination = dir.path().join("cover.png");
    write_png(&source);
    write_exported_cover(&source, &destination).unwrap();
    assert_eq!(
        std::fs::read(&source).unwrap(),
        std::fs::read(&destination).unwrap()
    );
    std::fs::write(&destination, b"existing bytes").unwrap();
    write_exported_cover(&source, &destination).unwrap();
    assert_eq!(
        std::fs::read(&destination).unwrap(),
        std::fs::read(&source).unwrap()
    );
    assert!(write_exported_cover(&dir.path().join("missing"), &destination).is_err());
    assert_eq!(
        std::fs::read(&destination).unwrap(),
        std::fs::read(&source).unwrap()
    );
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 2);
    let blocked = dir.path().join("directory");
    std::fs::create_dir(&blocked).unwrap();
    assert!(write_exported_cover(&source, &blocked).is_err());
    assert!(blocked.is_dir());
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 3);
}

#[test]
fn track_delta_keeps_cue_fields_limited() {
    let mut baseline_fields = BTreeMap::new();
    baseline_fields.insert("TITLE".into(), "Old".into());
    baseline_fields.insert("ARTIST".into(), "A".into());
    baseline_fields.insert("COMPOSER".into(), "C".into());
    let mut fields = baseline_fields.clone();
    fields.insert("TITLE".into(), "New".into());
    fields.insert("COMPOSER".into(), "Changed".into());
    fields.insert("COMMENT".into(), "".into());
    let delta = compute_fields_delta(
        &baseline_fields,
        &fields,
        &BTreeMap::new(),
        &BTreeMap::new(),
        true,
    );
    assert_eq!(
        delta.get("TITLE"),
        Some(&FieldAction::Set {
            values: vec!["New".into()]
        })
    );
    assert!(!delta.contains_key("COMPOSER"));
    assert!(!delta.contains_key("COMMENT"));

    let mut raw = BTreeMap::new();
    raw.insert("MOOD".into(), vec!["Bright".into()]);
    let delta = compute_fields_delta(
        &baseline_fields,
        &baseline_fields,
        &BTreeMap::new(),
        &raw,
        false,
    );
    assert_eq!(
        delta.get("MOOD"),
        Some(&FieldAction::Set {
            values: vec!["Bright".into()]
        })
    );
    let cleared = compute_fields_delta(
        &baseline_fields,
        &baseline_fields,
        &raw,
        &BTreeMap::new(),
        false,
    );
    assert_eq!(cleared.get("MOOD"), Some(&FieldAction::Clear));

    let artist = BTreeMap::from([("ARTIST".into(), vec!["Alice".into(), "Bob".into()])]);
    let changed = compute_fields_delta(
        &baseline_fields,
        &baseline_fields,
        &BTreeMap::new(),
        &artist,
        false,
    );
    assert_eq!(
        changed["ARTIST"],
        FieldAction::Set {
            values: artist["ARTIST"].clone()
        }
    );
    let cleared = compute_fields_delta(
        &baseline_fields,
        &baseline_fields,
        &artist,
        &BTreeMap::new(),
        false,
    );
    assert_eq!(cleared["ARTIST"], FieldAction::Clear);

    fields.insert("ARTIST".into(), "Alice; Bob".into());
    let common = compute_fields_delta(
        &baseline_fields,
        &fields,
        &BTreeMap::new(),
        &BTreeMap::new(),
        false,
    );
    assert_eq!(
        common["ARTIST"],
        FieldAction::Set {
            values: vec!["Alice; Bob".into()]
        }
    );
}

#[test]
fn track_delta_compares_raw_nul_joins_before_cleaning_and_preserves_common() {
    // Expected actions from the TS computeFieldsDelta, including omitted baseline keys.
    for (baseline, raw, expected) in [
        (None, None, None),
        (None, Some(vec![]), None),
        (None, Some(vec![""]), None),
        (Some(vec![]), Some(vec![""]), None),
        (Some(vec![""]), Some(vec![]), None),
        (Some(vec![]), None, Some(FieldAction::Clear)),
        (Some(vec![""]), None, Some(FieldAction::Clear)),
        (None, Some(vec!["", ""]), Some(FieldAction::Clear)),
        (None, Some(vec![" "]), Some(FieldAction::Clear)),
        (Some(vec!["Old"]), Some(vec![""]), Some(FieldAction::Clear)),
        (Some(vec!["Old"]), None, Some(FieldAction::Clear)),
        (Some(vec!["Old"]), Some(vec!["Old"]), None),
        (
            None,
            Some(vec![" Jazz ", ""]),
            Some(FieldAction::Set {
                values: vec!["Jazz".into()],
            }),
        ),
        (Some(vec!["a", "b"]), Some(vec!["a\0b"]), None),
    ] {
        for key in ["GENRE", "MOOD"] {
            let tags = |values: &Option<Vec<&str>>| -> BTreeMap<String, Vec<String>> {
                values
                    .as_ref()
                    .map(|values| {
                        BTreeMap::from([(key.into(), values.iter().map(|v| (*v).into()).collect())])
                    })
                    .unwrap_or_default()
            };
            for (common, common_action) in [
                ("", None),
                (
                    "Rock",
                    Some(FieldAction::Set {
                        values: vec!["Rock".into()],
                    }),
                ),
            ] {
                let baseline_fields = BTreeMap::new();
                let fields = BTreeMap::from([("GENRE".into(), common.into())]);
                let delta = compute_fields_delta(
                    &baseline_fields,
                    &fields,
                    &tags(&baseline),
                    &tags(&raw),
                    false,
                );
                if key == "GENRE" {
                    assert_eq!(
                        delta.get(key),
                        expected.as_ref().or(common_action.as_ref()),
                        "{baseline:?} -> {raw:?}; Common {common:?}"
                    );
                } else {
                    assert_eq!(delta.get(key), expected.as_ref(), "{baseline:?} -> {raw:?}");
                    assert_eq!(delta.get("GENRE"), common_action.as_ref());
                }
                let cue = compute_fields_delta(
                    &baseline_fields,
                    &fields,
                    &tags(&baseline),
                    &tags(&raw),
                    true,
                );
                assert_eq!(cue.get("GENRE"), common_action.as_ref());
                assert!(!cue.contains_key("MOOD"));
            }
        }
    }
}

#[test]
fn track_delta_trims_ecmascript_whitespace_but_keeps_nel() {
    let whitespace = "\t\n\x0b\x0c\r \u{a0}\u{1680}\u{2000}\u{2001}\u{2002}\u{2003}\u{2004}\u{2005}\u{2006}\u{2007}\u{2008}\u{2009}\u{200a}\u{2028}\u{2029}\u{202f}\u{205f}\u{3000}\u{feff}";
    for ch in (0..=0x10ffff).filter_map(char::from_u32) {
        assert_eq!(
            rv_core::is_ecmascript_whitespace(ch),
            whitespace.contains(ch),
            "U+{:04X}",
            ch as u32
        );
    }
    for (value, expected) in [
        (format!("{whitespace}Rock{whitespace}"), "Rock"),
        ("\u{85}Rock\u{85}".into(), "\u{85}Rock\u{85}"),
    ] {
        for key in ["GENRE", "MOOD"] {
            let fields = BTreeMap::from([("GENRE".into(), value.clone())]);
            let raw = BTreeMap::from([(key.into(), vec![value.clone()])]);
            let delta =
                compute_fields_delta(&BTreeMap::new(), &fields, &BTreeMap::new(), &raw, false);
            assert_eq!(
                delta[key],
                FieldAction::Set {
                    values: vec![expected.into()]
                }
            );
        }
    }
}
