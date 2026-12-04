//! Wall-clock timestamps in the wire format.

use chrono::{SecondsFormat, Utc};

/// Current UTC time as RFC 3339 with milliseconds and a `Z` suffix
/// (`2026-12-02T08:15:30.123Z`), matching JavaScript `Date.prototype.toISOString`.
pub fn now_iso() -> String {
    Utc::now().to_rfc3339_opts(SecondsFormat::Millis, true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn now_iso_is_millisecond_utc() {
        let now = now_iso();
        assert_eq!(now.len(), 24, "{now}");
        assert!(now.ends_with('Z'), "{now}");
        assert_eq!(&now[19..20], ".", "{now}");
        assert!(chrono::DateTime::parse_from_rfc3339(&now).is_ok(), "{now}");
    }
}
