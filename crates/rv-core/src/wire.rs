use serde::{Deserialize, Deserializer, de::Error};

/// An optional wire property with a non-null value when present.
pub(crate) fn present<'de, T, D>(deserializer: D) -> Result<Option<T>, D::Error>
where
    T: Deserialize<'de>,
    D: Deserializer<'de>,
{
    T::deserialize(deserializer).map(Some)
}

pub(crate) fn literal_true<'de, D: Deserializer<'de>>(deserializer: D) -> Result<bool, D::Error> {
    if bool::deserialize(deserializer)? {
        Ok(true)
    } else {
        Err(D::Error::custom("expected true"))
    }
}

pub(crate) fn bounded_string<'de, const MIN: usize, const MAX: usize, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<String, D::Error> {
    let value = String::deserialize(deserializer)?;
    check_string_length::<MIN, MAX, D::Error>(&value)?;
    Ok(value)
}

pub(crate) fn nullable_log_detail<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<String>, D::Error> {
    let value = Option::<String>::deserialize(deserializer)?;
    if let Some(detail) = &value {
        check_string_length::<0, 16384, D::Error>(detail)?;
    }
    Ok(value)
}

fn check_string_length<const MIN: usize, const MAX: usize, E: Error>(value: &str) -> Result<(), E> {
    if (MIN..=MAX).contains(&value.encode_utf16().count()) {
        Ok(())
    } else {
        Err(E::custom(format!("expected {MIN}–{MAX} UTF-16 code units")))
    }
}

/// Whitespace recognized by JavaScript's String.trim and regular expression \s.
pub fn is_ecmascript_whitespace(ch: char) -> bool {
    (ch.is_whitespace() && ch != '\u{0085}') || ch == '\u{feff}'
}
