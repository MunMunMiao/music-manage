//! Per-tab oscilloscope configuration stored in the tab record.

use mm_audio::TapPoint;
use mm_audio::analysis::{ChannelMode, TrailLevel, TriggerMode};
use mm_core::MeterPaletteChoice;
use serde::{Deserialize, Serialize};

/// Time windows offered by the configuration popover, in milliseconds.
pub const TIME_WINDOWS_MS: [u32; 5] = [5, 10, 20, 50, 100];
/// Vertical gain multipliers offered by the configuration popover.
pub const VERTICAL_GAINS: [u8; 3] = [1, 2, 4];
/// The time window a fresh tab starts with.
pub const DEFAULT_TIME_WINDOW_MS: u32 = 20;
/// The vertical gain a fresh tab starts with.
pub const DEFAULT_VERTICAL_GAIN: u8 = 1;

/// How the selected channels share the plot.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ScopeViewMode {
    /// Every channel on one shared time axis.
    #[default]
    Overlay,
    /// One lane per channel, splitting the plot height.
    Split,
    /// 45°-rotated Mid/Side Lissajous plot with a stereo correlation bar.
    XyVector,
}

/// Trace stroke width.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ScopeLineWidth {
    Thin,
    #[default]
    Medium,
    Thick,
}

impl ScopeLineWidth {
    /// Stroke width in logical pixels.
    pub fn pixels(self) -> f32 {
        match self {
            Self::Thin => 1.0,
            Self::Medium => 1.5,
            Self::Thick => 2.0,
        }
    }
}

/// Everything one oscilloscope tab can tune about itself.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct OscilloscopeState {
    pub palette: MeterPaletteChoice,
    pub tap_point: TapPoint,
    pub view_mode: ScopeViewMode,
    pub channel_mode: ChannelMode,
    pub trigger: TriggerMode,
    pub time_window_ms: u32,
    pub vertical_gain: u8,
    pub line_width: ScopeLineWidth,
    pub trail: TrailLevel,
    pub show_grid: bool,
}

impl Default for OscilloscopeState {
    fn default() -> Self {
        Self {
            palette: MeterPaletteChoice::Monochrome,
            tap_point: TapPoint::PreFader,
            view_mode: ScopeViewMode::Overlay,
            channel_mode: ChannelMode::All,
            trigger: TriggerMode::Rising,
            time_window_ms: DEFAULT_TIME_WINDOW_MS,
            vertical_gain: DEFAULT_VERTICAL_GAIN,
            line_width: ScopeLineWidth::Medium,
            trail: TrailLevel::Light,
            show_grid: true,
        }
    }
}

impl OscilloscopeState {
    /// Clamp values a corrupted or hand-edited tab record may hold.
    pub fn sanitized(mut self) -> Self {
        if !TIME_WINDOWS_MS.contains(&self.time_window_ms) {
            self.time_window_ms = DEFAULT_TIME_WINDOW_MS;
        }
        if !VERTICAL_GAINS.contains(&self.vertical_gain) {
            self.vertical_gain = DEFAULT_VERTICAL_GAIN;
        }
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mm_plugin_api::decode_state;
    use serde_json::json;

    #[test]
    fn corrupted_state_json_falls_back_to_defaults() {
        for invalid in [
            json!("not an object"),
            json!({"viewMode": "bogus"}),
            json!({"timeWindowMs": "twenty"}),
        ] {
            assert_eq!(
                decode_state::<OscilloscopeState>(&invalid),
                OscilloscopeState::default(),
                "{invalid}"
            );
        }
        // A partial object keeps the fields it names and defaults the rest.
        let partial: OscilloscopeState = decode_state(&json!({"viewMode": "xyVector"}));
        assert_eq!(partial.view_mode, ScopeViewMode::XyVector);
        assert_eq!(partial.time_window_ms, DEFAULT_TIME_WINDOW_MS);
    }

    #[test]
    fn time_window_and_gain_clamping() {
        let state = OscilloscopeState {
            time_window_ms: 999,
            vertical_gain: 3,
            ..OscilloscopeState::default()
        }
        .sanitized();
        assert_eq!(state.time_window_ms, DEFAULT_TIME_WINDOW_MS);
        assert_eq!(state.vertical_gain, DEFAULT_VERTICAL_GAIN);

        let kept = OscilloscopeState {
            time_window_ms: 100,
            vertical_gain: 4,
            ..OscilloscopeState::default()
        }
        .sanitized();
        assert_eq!(kept.time_window_ms, 100);
        assert_eq!(kept.vertical_gain, 4);
    }
}
