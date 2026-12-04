//! Byte sizes, durations, codec badges and compact audio specs as every pane displays them,
//! matching the Electron client (`src/lib/api/client.ts`).

use std::fmt::Write as _;

use mm_core::js_trim;

const EM_DASH: &str = "—";

/// `m:ss`, or `h:mm:ss` once the duration reaches an hour. Non-positive values are `0:00`.
pub fn format_duration(duration_ms: i64) -> String {
    if duration_ms <= 0 {
        return "0:00".to_owned();
    }
    let total_seconds = duration_ms / 1000;
    let hours = total_seconds / 3600;
    let minutes = (total_seconds % 3600) / 60;
    let seconds = total_seconds % 60;
    if hours > 0 {
        format!("{hours}:{minutes:02}:{seconds:02}")
    } else {
        format!("{minutes}:{seconds:02}")
    }
}

/// Binary-ish byte labels: `B`, one-decimal `KB`/`MB`, two-decimal `GB`. `<= 0` is `0 B`.
///
/// Decimals round half up like `Number.prototype.toFixed` (`1280` is `1.3 KB`), which
/// `format!("{:.1}")` on an `f64` does not: it rounds the tie `1.25` to even.
pub fn format_bytes(bytes: i64) -> String {
    if bytes <= 0 {
        return "0 B".to_owned();
    }
    let (unit, divisor, precision) = match bytes {
        1..1024 => return format!("{bytes} B"),
        1024..1_048_576 => ("KB", 1024, 1),
        1_048_576..1_073_741_824 => ("MB", 1_048_576, 1),
        _ => ("GB", 1_073_741_824, 2),
    };
    let scale = 10_i128.pow(precision as u32);
    let scaled = (i128::from(bytes) * scale + divisor / 2) / divisor;
    format!("{}.{:0precision$} {unit}", scaled / scale, scaled % scale)
}

/// [`format_bytes`] for unsigned counters; values past `i64::MAX` saturate.
pub fn format_bytes_u64(bytes: u64) -> String {
    format_bytes(i64::try_from(bytes).unwrap_or(i64::MAX))
}

/// Upper-case name of a well-known container or codec, without allocating.
fn static_codec_upper(value: &str) -> Option<&'static str> {
    const KNOWN: [&str; 12] = [
        "FLAC", "MP3", "AAC", "ALAC", "WAV", "OGG", "OPUS", "M4A", "AIFF", "DSD", "APE", "WV",
    ];
    KNOWN
        .into_iter()
        .find(|known| value.eq_ignore_ascii_case(known))
}

/// [`format_codec_label`] for a non-CUE track whose badge is a well-known static string
/// (`FLAC`, `AAC`, `—`, ...), so per-row table caches can skip the allocation.
pub fn static_codec_label(container: &str, codec: &str) -> Option<&'static str> {
    let container = js_trim(container);
    let codec = js_trim(codec);
    let starts_wma = codec
        .get(..3)
        .is_some_and(|prefix| prefix.eq_ignore_ascii_case("wma"));
    if codec.eq_ignore_ascii_case("alac") {
        Some("ALAC")
    } else if starts_wma {
        Some("WMA")
    } else if container.eq_ignore_ascii_case("m4a") && codec.eq_ignore_ascii_case("aac") {
        Some("AAC")
    } else if !container.is_empty() {
        static_codec_upper(container)
    } else if !codec.is_empty() {
        static_codec_upper(codec)
    } else {
        Some(EM_DASH)
    }
}

/// Short codec badge such as `FLAC`, `AAC` or `CUE·ALAC`; `—` (or `CUE·—`) when unknown.
///
/// `alac` and `wma*` codecs name the badge, `m4a`+`aac` is `AAC`, otherwise the container
/// wins over the codec. Fields are trimmed like `String.prototype.trim`.
pub fn format_codec_label(container: &str, codec: &str, is_cue: bool) -> String {
    let base = match static_codec_label(container, codec) {
        Some(base) => base.to_owned(),
        None => {
            let container = js_trim(container);
            if container.is_empty() {
                js_trim(codec).to_uppercase()
            } else {
                container.to_uppercase()
            }
        }
    };
    if is_cue { format!("CUE·{base}") } else { base }
}

/// Append the sample rate in kHz: whole rates as integers (`96`), others with one decimal
/// and no trailing zero (`44.1`, `11.025` → `11`).
fn write_khz(out: &mut String, sample_rate: i64) {
    let khz = sample_rate as f64 / 1000.0;
    if (khz - khz.round()).abs() < 1e-6 {
        let _ = write!(out, "{}", khz.round() as i64);
    } else {
        let start = out.len();
        let _ = write!(out, "{khz:.1}");
        while out.len() > start && out.ends_with('0') {
            out.pop();
        }
        if out.len() > start && out.ends_with('.') {
            out.pop();
        }
    }
}

/// Append the compact spec for a codec badge produced by [`format_codec_label`]:
/// `FLAC 24/96 · 900k`, `AAC 44.1kHz` or just `MP3`. Returns `false`, writing nothing,
/// when the badge is unknown (`—`).
pub fn write_compact_audio_spec(
    out: &mut String,
    codec_label: &str,
    bit_depth: Option<i64>,
    sample_rate: Option<i64>,
    bitrate: Option<i64>,
) -> bool {
    if codec_label == EM_DASH {
        return false;
    }
    out.push_str(codec_label);
    if let Some(sample_rate) = sample_rate.filter(|rate| *rate > 0) {
        out.push(' ');
        if let Some(depth) = bit_depth.filter(|depth| *depth > 0) {
            let _ = write!(out, "{depth}/");
            write_khz(out, sample_rate);
        } else {
            write_khz(out, sample_rate);
            out.push_str("kHz");
        }
    }
    if let Some(bitrate) = bitrate.filter(|bitrate| *bitrate > 0) {
        let _ = write!(out, " · {bitrate}k");
    }
    true
}

/// Compact spec such as `FLAC 24/96 · 900k` or `CUE·AAC 44.1kHz`; `None` when the codec
/// is unknown.
pub fn format_compact_audio_spec(
    container: &str,
    codec: &str,
    bit_depth: Option<i64>,
    sample_rate: Option<i64>,
    bitrate: Option<i64>,
    is_cue: bool,
) -> Option<String> {
    let label = format_codec_label(container, codec, is_cue);
    let mut out = String::new();
    write_compact_audio_spec(&mut out, &label, bit_depth, sample_rate, bitrate).then_some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formatting_helpers_match_the_electron_client() {
        assert_eq!(format_duration(0), "0:00");
        assert_eq!(format_duration(-5), "0:00");
        assert_eq!(format_duration(61_000), "1:01");
        assert_eq!(format_duration(3_661_000), "1:01:01");
        assert_eq!(format_bytes(0), "0 B");
        assert_eq!(format_bytes(512), "512 B");
        assert_eq!(format_bytes(1536), "1.5 KB");
        assert_eq!(format_bytes(1024 * 1024), "1.0 MB");
        assert_eq!(
            format_compact_audio_spec("", "", None, None, None, false),
            None
        );
        assert_eq!(
            format_compact_audio_spec("flac", "flac", Some(24), Some(96_000), Some(900), false),
            Some("FLAC 24/96 · 900k".to_owned())
        );
        assert_eq!(
            format_compact_audio_spec("m4a", "aac", None, Some(44_100), None, true),
            Some("CUE·AAC 44.1kHz".to_owned())
        );
    }

    #[test]
    fn durations_match_the_electron_client() {
        assert_eq!(format_duration(999), "0:00");
        assert_eq!(format_duration(125_000), "2:05");
        assert_eq!(format_duration(3_599_999), "59:59");
    }

    #[test]
    fn codec_labels_and_compact_specs_have_one_definition() {
        assert_eq!(format_codec_label("", "", false), "—");
        assert_eq!(format_codec_label("", "", true), "CUE·—");
        assert_eq!(format_codec_label("m4a", "aac", false), "AAC");
        assert_eq!(format_codec_label("M4A", " alac ", false), "ALAC");
        assert_eq!(format_codec_label("asf", "wmav2", false), "WMA");
        assert_eq!(format_codec_label("flac", "flac", true), "CUE·FLAC");
        assert_eq!(format_codec_label("", "dts", false), "DTS");
        assert_eq!(format_codec_label("matroska", "opus", false), "MATROSKA");
        // `String.prototype.trim` strips U+FEFF; `str::trim` would keep it.
        assert_eq!(
            format_codec_label("\u{feff}flac\u{2028}", "", false),
            "FLAC"
        );
        assert_eq!(static_codec_label("\u{feff}flac", "flac"), Some("FLAC"));
        assert_eq!(static_codec_label("matroska", "opus"), None);

        assert_eq!(
            format_compact_audio_spec("wav", "pcm", Some(16), Some(11_025), Some(0), false),
            Some("WAV 16/11".to_owned()),
            "one decimal without a trailing zero"
        );
        assert_eq!(
            format_compact_audio_spec("mp3", "mp3", None, None, Some(320), false),
            Some("MP3 · 320k".to_owned())
        );
    }

    #[test]
    fn bytes_match_the_electron_client() {
        assert_eq!(format_bytes(-4), "0 B");
        assert_eq!(format_bytes(1023), "1023 B");
        assert_eq!(format_bytes(1024), "1.0 KB");
        assert_eq!(format_bytes(1280), "1.3 KB");
        assert_eq!(format_bytes(512 * 1024 * 1024), "512.0 MB");
        assert_eq!(format_bytes(1024 * 1024 * 1024), "1.00 GB");
        assert_eq!(format_bytes(i64::MAX), "8589934592.00 GB");
        assert_eq!(format_bytes_u64(1536), "1.5 KB");
        assert_eq!(format_bytes_u64(u64::MAX), format_bytes(i64::MAX));
    }
}
