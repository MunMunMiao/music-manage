//! Which values a tag field accepts.
//!
//! [`TagValuePolicy::Raw`] is what every write path enforces (`mm-media` checks it again
//! before writing, so RPC and agent callers cannot bypass it). [`TagValuePolicy::Structured`]
//! is the stricter reading the track table's typed cells (year, track and disc numbers) use
//! before they parse the text into a number. The UI only displays these errors.

use chrono::NaiveDate;

use crate::is_ecmascript_whitespace;

/// How strictly [`validate_tag_value`] reads a value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TagValuePolicy {
    /// Anything a tag can store; only NUL is rejected. The full tag editor saves free text
    /// such as a vinyl side `A1` or a timestamped `DATE`, so writes enforce only this.
    Raw,
    /// Well-formed `DATE`/`YEAR`, track and disc positions, totals and `BPM`; any other
    /// field is read as [`TagValuePolicy::Raw`].
    Structured,
}

/// Why [`validate_tag_value`] rejected a value.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum TagValueError {
    /// `DATE`: not `YYYY`, `YYYY-MM` or `YYYY-MM-DD` with a year from 1000.
    #[error("expected YYYY, YYYY-MM or YYYY-MM-DD with a year from 1000")]
    Date,
    /// `YEAR`: not a four-digit year from 1000.
    #[error("expected a four-digit year from 1000")]
    Year,
    /// `TRACKNUMBER` / `DISCNUMBER`: not `n` or `n/total` with positive integers.
    #[error("expected a positive number, optionally followed by /total")]
    Position,
    /// `TRACKTOTAL` / `DISCTOTAL`: not a positive integer.
    #[error("expected a positive whole number")]
    Count,
    /// `BPM`: not a positive finite number.
    #[error("expected a positive number")]
    Bpm,
    /// Any field: contains a NUL character.
    #[error("must not contain NUL characters")]
    Nul,
}

/// Check `value` for the canonical tag `key` (`DATE`, `TRACKNUMBER`, …; callers normalize
/// aliases first) under `policy`. Surrounding ECMAScript whitespace is ignored and an empty
/// value is always accepted, because it clears the field.
pub fn validate_tag_value(
    key: &str,
    value: &str,
    policy: TagValuePolicy,
) -> Result<(), TagValueError> {
    let value = value.trim_matches(is_ecmascript_whitespace);
    if value.is_empty() {
        return Ok(());
    }
    if policy == TagValuePolicy::Raw {
        return if value.contains('\0') {
            Err(TagValueError::Nul)
        } else {
            Ok(())
        };
    }
    let (valid, error) = match key {
        "DATE" => (is_date(value, true), TagValueError::Date),
        "YEAR" => (is_date(value, false), TagValueError::Year),
        "TRACKNUMBER" | "DISCNUMBER" => {
            let valid = match value.split_once('/') {
                Some((number, total)) => is_positive_integer(number) && is_positive_integer(total),
                None => is_positive_integer(value),
            };
            (valid, TagValueError::Position)
        }
        "TRACKTOTAL" | "DISCTOTAL" => (is_positive_integer(value), TagValueError::Count),
        "BPM" => (
            value
                .parse::<f64>()
                .is_ok_and(|bpm| bpm.is_finite() && bpm > 0.),
            TagValueError::Bpm,
        ),
        _ => (!value.contains('\0'), TagValueError::Nul),
    };
    if valid { Ok(()) } else { Err(error) }
}

fn is_positive_integer(text: &str) -> bool {
    text.trim_matches(is_ecmascript_whitespace)
        .parse::<u32>()
        .is_ok_and(|number| number > 0)
}

/// `YYYY` from 1000, and with `month_and_day` also `YYYY-MM` and `YYYY-MM-DD` that name a
/// real calendar month or day.
fn is_date(value: &str, month_and_day: bool) -> bool {
    let year = value.get(..4).and_then(|year| year.parse::<u16>().ok());
    if !year.is_some_and(|year| year >= 1000) {
        return false;
    }
    match value.len() {
        4 => true,
        7 if month_and_day => is_calendar_date(&format!("{value}-01")),
        10 if month_and_day => is_calendar_date(value),
        _ => false,
    }
}

fn is_calendar_date(text: &str) -> bool {
    NaiveDate::parse_from_str(text, "%Y-%m-%d").is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn structured(key: &str, value: &str) -> Result<(), TagValueError> {
        validate_tag_value(key, value, TagValuePolicy::Structured)
    }

    fn raw(key: &str, value: &str) -> Result<(), TagValueError> {
        validate_tag_value(key, value, TagValuePolicy::Raw)
    }

    #[test]
    fn structured_fields_accept_their_formats_and_clearing() {
        for (key, valid, invalid, error) in [
            ("DATE", "2024-02-29", "2023-02-29", TagValueError::Date),
            ("DATE", "1998-06", "1998-13", TagValueError::Date),
            ("DATE", "1998", "998", TagValueError::Date),
            ("YEAR", "1998", "1998-06", TagValueError::Year),
            ("TRACKNUMBER", "02/12", "0/12", TagValueError::Position),
            ("DISCNUMBER", "1/2", "1/0", TagValueError::Position),
            ("TRACKTOTAL", "12", "1/12", TagValueError::Count),
            ("DISCTOTAL", "2", "0", TagValueError::Count),
            ("BPM", "120.5", "NaN", TagValueError::Bpm),
            ("BPM", "1e2", "inf", TagValueError::Bpm),
            ("TITLE", "Any text", "a\0b", TagValueError::Nul),
        ] {
            assert_eq!(structured(key, valid), Ok(()), "{key} {valid}");
            assert_eq!(structured(key, ""), Ok(()), "clearing {key}");
            assert_eq!(structured(key, invalid), Err(error), "{key} {invalid}");
            // The raw policy keeps free text and rejects only NUL.
            assert_eq!(
                raw(key, invalid),
                if error == TagValueError::Nul {
                    Err(TagValueError::Nul)
                } else {
                    Ok(())
                },
                "raw {key} {invalid}"
            );
        }
    }

    #[test]
    fn raw_values_keep_free_text_and_reject_nul_in_every_field() {
        for (key, value) in [
            ("TRACKNUMBER", "A1"),
            ("TRACKTOTAL", "all"),
            ("DATE", "2024-03-09T12:00:00Z"),
            ("BPM", "fast"),
        ] {
            assert_eq!(raw(key, value), Ok(()), "{key} {value}");
            assert_eq!(raw(key, &format!("{value}\0")), Err(TagValueError::Nul));
        }
    }

    #[test]
    fn surrounding_whitespace_follows_ecmascript_trim() {
        assert_eq!(structured("BPM", "\u{feff}120\u{feff}"), Ok(()));
        assert_eq!(
            structured("BPM", "\u{85}120\u{85}"),
            Err(TagValueError::Bpm)
        );
        assert_eq!(structured("TRACKNUMBER", " 3 / 12 "), Ok(()));
        assert_eq!(structured("GENRE", " \u{3000} "), Ok(()));
    }
}
