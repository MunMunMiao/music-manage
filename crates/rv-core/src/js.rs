//! ECMAScript semantics the wire contract inherited from the TypeScript client.

/// `String.prototype.trim`, including the byte order mark and Unicode line separators.
pub fn js_trim(s: &str) -> &str {
    s.trim_matches(crate::is_ecmascript_whitespace)
}

/// `Math.round`: ties go toward +∞ and the sign of zero is kept (`-0.4` becomes `-0`).
///
/// `value + 0.5` then `floor` is not equivalent: `0.5 - ε + 0.5` rounds up to `1.0` in
/// binary floating point, while `Math.round(0.49999999999999994)` is `0`.
pub fn js_round(value: f64) -> f64 {
    let floor = value.floor();
    let rounded = if value - floor >= 0.5 {
        floor + 1.0
    } else {
        floor
    };
    rounded.copysign(value)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn js_trim_matches_ecmascript_whitespace() {
        assert_eq!(js_trim("\u{feff} a \u{3000}"), "a");
        assert_eq!(js_trim("\u{0085}a\u{0085}"), "\u{0085}a\u{0085}");
    }

    #[test]
    fn rounds_like_math_round_at_half_boundaries() {
        let just_below_half = 0.5_f64.next_down();
        assert_eq!(js_round(just_below_half), 0.0);
        assert_eq!(js_round(0.5), 1.0);
        assert_eq!(js_round(2.5), 3.0);
        assert_eq!(js_round(-0.5).to_bits(), (-0.0_f64).to_bits());
        assert_eq!(js_round((-0.5_f64).next_down()), -1.0);
        assert_eq!(js_round(-1.5), -1.0);
        assert_eq!(js_round(-2.7), -3.0);
        assert_eq!(js_round(1e300), 1e300);
    }
}
