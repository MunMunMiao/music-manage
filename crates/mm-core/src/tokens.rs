//! Monochrome Pro semantic colors for the native desktop workspace.

use serde::{Deserialize, Serialize};

use crate::ids::ThemePreference;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RgbaColor {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: f32,
}

impl RgbaColor {
    pub const fn rgb(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b, a: 1.0 }
    }

    pub const fn rgba(r: u8, g: u8, b: u8, a: f32) -> Self {
        Self { r, g, b, a }
    }

    pub fn to_hex(&self) -> String {
        format!("#{:02x}{:02x}{:02x}", self.r, self.g, self.b)
    }

    pub fn to_rgba_f32(&self) -> (f32, f32, f32, f32) {
        (
            f32::from(self.r) / 255.0,
            f32::from(self.g) / 255.0,
            f32::from(self.b) / 255.0,
            self.a,
        )
    }

    /// Multiply alpha by `factor` (clamped to `0.0..=1.0`), exactly like GPUI's
    /// `Hsla::opacity`, so a derivation gives the same colour before or after projection.
    pub fn opacity(self, factor: f32) -> Self {
        Self {
            a: self.a * factor.clamp(0.0, 1.0),
            ..self
        }
    }

    /// Hover state of a solid fill: [`HOVER_SHADE_OPACITY`] of its alpha.
    pub fn hover_shade(self) -> Self {
        self.opacity(HOVER_SHADE_OPACITY)
    }

    /// Pressed state of a solid fill: [`ACTIVE_SHADE_OPACITY`] of its alpha.
    pub fn active_shade(self) -> Self {
        self.opacity(ACTIVE_SHADE_OPACITY)
    }
}

/// Alpha factor of a solid fill (primary, danger, status buttons) while hovered.
pub const HOVER_SHADE_OPACITY: f32 = 0.9;
/// Alpha factor of a solid fill while pressed.
pub const ACTIVE_SHADE_OPACITY: f32 = 0.84;

const fn rgb(r: u8, g: u8, b: u8) -> RgbaColor {
    RgbaColor::rgb(r, g, b)
}

const fn rgba(r: u8, g: u8, b: u8, a: f32) -> RgbaColor {
    RgbaColor::rgba(r, g, b, a)
}

const WHITE: RgbaColor = rgb(0xff, 0xff, 0xff);
const BLACK: RgbaColor = rgb(0x00, 0x00, 0x00);
const SEND_ACCENT: RgbaColor = rgb(0xc6, 0x62, 0x3f);
const SEND_ACCENT_HOVER: RgbaColor = rgb(0xd4, 0x6d, 0x49);
const SCRIM_OVERLAY: RgbaColor = rgba(0, 0, 0, 0.45);
const VIEWER_BACKDROP: RgbaColor = rgb(0x08, 0x09, 0x0c);
const VIEWER_SURFACE: RgbaColor = rgb(0x12, 0x12, 0x16);
const VIEWER_CONTROL_HOVER: RgbaColor = rgb(0x26, 0x27, 0x30);
const VIEWER_CONTROL_ACTIVE: RgbaColor = rgb(0x34, 0x35, 0x42);

/// User-selectable color palette for real-time audio analysis plugins.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum MeterPaletteChoice {
    #[default]
    Monochrome,
    Classic,
    DarkScope,
}

/// Semantic color tokens for real-time audio meters, spectrum analyzers, and oscilloscopes.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MeterPaletteTokens {
    pub bg: RgbaColor,
    pub track: RgbaColor,
    pub grid: RgbaColor,
    pub axis: RgbaColor,
    pub label: RgbaColor,
    pub level_low: RgbaColor,
    pub level_mid: RgbaColor,
    pub level_warn: RgbaColor,
    pub level_clip: RgbaColor,
    pub rms_marker: RgbaColor,
    pub peak_cap: RgbaColor,
    pub series: [RgbaColor; 6],
}

const METER_DARK_SCOPE: MeterPaletteTokens = MeterPaletteTokens {
    bg: VIEWER_BACKDROP,
    track: rgba(255, 255, 255, 0.08),
    grid: rgba(255, 255, 255, 0.09),
    axis: rgba(255, 255, 255, 0.18),
    label: rgb(0x8a, 0x8f, 0x98),
    level_low: rgb(0x22, 0xc5, 0x5e),
    level_mid: rgb(0x38, 0xbd, 0xf8),
    level_warn: rgb(0xf5, 0x9e, 0x0b),
    level_clip: rgb(0xef, 0x44, 0x44),
    rms_marker: rgba(255, 255, 255, 0.90),
    peak_cap: WHITE,
    series: [
        rgb(0x38, 0xbd, 0xf8),
        rgb(0x22, 0xc5, 0x5e),
        rgb(0xf5, 0x9e, 0x0b),
        rgb(0xa7, 0x8b, 0xfa),
        rgb(0xf4, 0x72, 0xb6),
        rgb(0x2d, 0xd4, 0xbf),
    ],
};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ThemeTokens {
    pub bg: RgbaColor,
    pub bg_chrome: RgbaColor,
    pub bg_panel: RgbaColor,
    pub bg_elev: RgbaColor,
    pub bg_subtle: RgbaColor,
    pub bg_hover: RgbaColor,
    pub bg_row_alt: RgbaColor,
    pub bg_sel: RgbaColor,
    pub bg_play: RgbaColor,
    pub border: RgbaColor,
    pub border_strong: RgbaColor,
    pub fg: RgbaColor,
    pub fg_2: RgbaColor,
    pub fg_3: RgbaColor,
    pub accent: RgbaColor,
    pub accent_soft: RgbaColor,
    pub accent_fg: RgbaColor,
    pub ok: RgbaColor,
    pub ok_bg: RgbaColor,
    pub warn: RgbaColor,
    pub warn_bg: RgbaColor,
    pub err: RgbaColor,
    pub err_bg: RgbaColor,
    pub err_fg: RgbaColor,
    pub cue: RgbaColor,
    pub cue_bg: RgbaColor,
    pub focus: RgbaColor,
    pub sb_thumb: RgbaColor,
    pub sb_thumb_hover: RgbaColor,
    pub sb_thumb_active: RgbaColor,
    pub sb_track: RgbaColor,
    /// AI composer send button (brand accent, identical in both themes).
    pub send_accent: RgbaColor,
    pub send_accent_hover: RgbaColor,
    pub send_accent_fg: RgbaColor,
    pub send_disabled_bg: RgbaColor,
    pub send_disabled_fg: RgbaColor,
    /// User chat bubble fill.
    pub surface_bubble: RgbaColor,
    /// Code block and skill-body fill.
    pub surface_code: RgbaColor,
    /// Secondary button fill and its hover state.
    pub surface_button: RgbaColor,
    pub surface_button_hover: RgbaColor,
    /// Hover fill of rows inside floating menus.
    pub surface_menu_hover: RgbaColor,
    /// Inline error callout fill.
    pub surface_error_box: RgbaColor,
    /// Modal dialog backdrop (also GPUI's `overlay`).
    pub scrim: RgbaColor,
    /// Non-modal backdrop for the right dock drawer.
    pub scrim_overlay: RgbaColor,
    /// Shadow colours for the three elevations: composer lift, floating popovers, modals.
    pub shadow_soft: RgbaColor,
    pub shadow_float: RgbaColor,
    pub shadow_deep: RgbaColor,
    /// Image viewer chrome. The viewer is always dark so artwork is judged against a
    /// neutral surround, so these are identical in both themes.
    pub viewer_backdrop: RgbaColor,
    pub viewer_surface: RgbaColor,
    pub viewer_control_hover: RgbaColor,
    pub viewer_control_active: RgbaColor,
    pub viewer_fg: RgbaColor,
    pub viewer_shadow: RgbaColor,
    /// Real-time audio analysis palettes: Monochrome, Classic green/amber/red, and Dark Scope.
    pub meter_mono: MeterPaletteTokens,
    pub meter_classic: MeterPaletteTokens,
    pub meter_dark_scope: MeterPaletteTokens,
}

impl ThemeTokens {
    pub const fn light() -> Self {
        Self {
            bg: rgb(0xff, 0xff, 0xff),
            bg_chrome: rgb(0xf8, 0xf8, 0xf8),
            bg_panel: rgb(0xf5, 0xf5, 0xf5),
            bg_elev: rgb(0xff, 0xff, 0xff),
            bg_subtle: rgb(0xf0, 0xf0, 0xf0),
            bg_hover: rgba(0, 0, 0, 0.045),
            bg_row_alt: rgb(0xfa, 0xfa, 0xfa),
            bg_sel: rgba(0, 0, 0, 0.095),
            bg_play: rgba(0, 0, 0, 0.045),
            border: rgba(0, 0, 0, 0.075),
            border_strong: rgba(0, 0, 0, 0.13),
            fg: rgb(0x10, 0x10, 0x10),
            fg_2: rgb(0x5c, 0x5c, 0x5c),
            fg_3: rgb(0x76, 0x76, 0x76),
            accent: rgb(0x19, 0x19, 0x19),
            accent_soft: rgba(0, 0, 0, 0.085),
            accent_fg: rgb(0xff, 0xff, 0xff),
            ok: rgb(0x16, 0x65, 0x34),
            ok_bg: rgba(21, 128, 61, 0.1),
            warn: rgb(0xb8, 0x74, 0x00),
            warn_bg: rgba(184, 116, 0, 0.11),
            err: rgb(0xc9, 0x3b, 0x3b),
            err_bg: rgba(201, 59, 59, 0.10),
            err_fg: rgb(0xff, 0xff, 0xff),
            cue: rgb(0x6d, 0x28, 0xd9),
            cue_bg: rgba(109, 40, 217, 0.1),
            focus: rgb(0x19, 0x19, 0x19),
            sb_thumb: rgba(0, 0, 0, 0.28),
            sb_thumb_hover: rgba(0, 0, 0, 0.44),
            sb_thumb_active: rgba(0, 0, 0, 0.60),
            sb_track: rgba(0, 0, 0, 0.0),
            send_accent: SEND_ACCENT,
            send_accent_hover: SEND_ACCENT_HOVER,
            send_accent_fg: WHITE,
            send_disabled_bg: rgb(0xef, 0xef, 0xef),
            send_disabled_fg: rgb(0x88, 0x88, 0x88),
            surface_bubble: rgb(0xf3, 0xf3, 0xf3),
            surface_code: rgb(0xfa, 0xfa, 0xfa),
            surface_button: rgb(0xf0, 0xf0, 0xf0),
            surface_button_hover: rgb(0xe6, 0xe6, 0xe6),
            surface_menu_hover: rgb(0xe5, 0xe5, 0xe5),
            surface_error_box: rgba(201, 59, 59, 0.08),
            scrim: rgba(0, 0, 0, 0.28),
            scrim_overlay: SCRIM_OVERLAY,
            shadow_soft: rgba(0, 0, 0, 0.06),
            shadow_float: rgba(0, 0, 0, 0.12),
            shadow_deep: rgba(0, 0, 0, 0.18),
            viewer_backdrop: VIEWER_BACKDROP,
            viewer_surface: VIEWER_SURFACE,
            viewer_control_hover: VIEWER_CONTROL_HOVER,
            viewer_control_active: VIEWER_CONTROL_ACTIVE,
            viewer_fg: WHITE,
            viewer_shadow: BLACK,
            meter_mono: MeterPaletteTokens {
                bg: rgb(0xff, 0xff, 0xff),
                track: rgba(0, 0, 0, 0.07),
                grid: rgba(0, 0, 0, 0.08),
                axis: rgba(0, 0, 0, 0.16),
                label: rgb(0x5c, 0x5c, 0x5c),
                level_low: rgb(0x76, 0x76, 0x76),
                level_mid: rgb(0x19, 0x19, 0x19),
                level_warn: rgb(0xb8, 0x74, 0x00),
                level_clip: rgb(0xc9, 0x3b, 0x3b),
                rms_marker: rgba(255, 255, 255, 0.85),
                peak_cap: rgb(0x10, 0x10, 0x10),
                series: [
                    rgb(0x10, 0x10, 0x10),
                    rgb(0x6b, 0x6b, 0x6b),
                    rgb(0x3a, 0x3a, 0x3a),
                    rgb(0x88, 0x88, 0x88),
                    rgb(0x52, 0x52, 0x52),
                    rgb(0xa3, 0xa3, 0xa3),
                ],
            },
            meter_classic: MeterPaletteTokens {
                bg: rgb(0xff, 0xff, 0xff),
                track: rgba(0, 0, 0, 0.07),
                grid: rgba(0, 0, 0, 0.08),
                axis: rgba(0, 0, 0, 0.16),
                label: rgb(0x5c, 0x5c, 0x5c),
                level_low: rgb(0x16, 0x65, 0x34),
                level_mid: rgb(0x15, 0x80, 0x3d),
                level_warn: rgb(0xb8, 0x74, 0x00),
                level_clip: rgb(0xc9, 0x3b, 0x3b),
                rms_marker: rgba(255, 255, 255, 0.85),
                peak_cap: rgb(0x10, 0x10, 0x10),
                series: [
                    rgb(0x16, 0x65, 0x34),
                    rgb(0x6d, 0x28, 0xd9),
                    rgb(0x25, 0x63, 0xeb),
                    rgb(0xb8, 0x74, 0x00),
                    rgb(0x0f, 0x76, 0x6e),
                    rgb(0xbe, 0x18, 0x5d),
                ],
            },
            meter_dark_scope: METER_DARK_SCOPE,
        }
    }

    pub const fn dark() -> Self {
        Self {
            bg: rgb(0x19, 0x19, 0x19),
            bg_chrome: rgb(0x1f, 0x1f, 0x1f),
            bg_panel: rgb(0x23, 0x23, 0x23),
            bg_elev: rgb(0x2e, 0x2e, 0x2e),
            bg_subtle: rgb(0x2a, 0x2a, 0x2a),
            bg_hover: rgba(255, 255, 255, 0.065),
            bg_row_alt: rgba(255, 255, 255, 0.018),
            bg_sel: rgba(255, 255, 255, 0.125),
            bg_play: rgba(255, 255, 255, 0.06),
            border: rgba(255, 255, 255, 0.075),
            border_strong: rgba(255, 255, 255, 0.135),
            fg: rgb(0xf2, 0xf2, 0xf2),
            fg_2: rgb(0xa3, 0xa3, 0xa3),
            fg_3: rgb(0x88, 0x88, 0x88),
            accent: rgb(0xec, 0xec, 0xec),
            accent_soft: rgba(255, 255, 255, 0.12),
            accent_fg: rgb(0x14, 0x14, 0x14),
            ok: rgb(0x4a, 0xde, 0x80),
            ok_bg: rgba(74, 222, 128, 0.12),
            warn: rgb(0xed, 0xa2, 0x09),
            warn_bg: rgba(237, 162, 9, 0.14),
            err: rgb(0xeb, 0x7a, 0x7a),
            err_bg: rgba(235, 122, 122, 0.14),
            err_fg: rgb(0x14, 0x14, 0x14),
            cue: rgb(0xc0, 0x84, 0xfc),
            cue_bg: rgba(192, 132, 252, 0.14),
            focus: rgb(0xf2, 0xf2, 0xf2),
            sb_thumb: rgba(255, 255, 255, 0.24),
            sb_thumb_hover: rgba(255, 255, 255, 0.38),
            sb_thumb_active: rgba(255, 255, 255, 0.52),
            sb_track: rgba(0, 0, 0, 0.0),
            send_accent: SEND_ACCENT,
            send_accent_hover: SEND_ACCENT_HOVER,
            send_accent_fg: WHITE,
            send_disabled_bg: rgb(0x3b, 0x3b, 0x3b),
            send_disabled_fg: rgb(0x8d, 0x8d, 0x8d),
            surface_bubble: rgb(0x25, 0x24, 0x24),
            surface_code: rgb(0x1c, 0x1c, 0x1c),
            surface_button: rgb(0x38, 0x38, 0x38),
            surface_button_hover: rgb(0x45, 0x45, 0x45),
            surface_menu_hover: rgb(0x48, 0x48, 0x48),
            surface_error_box: rgb(0x41, 0x22, 0x21),
            scrim: rgba(0, 0, 0, 0.55),
            scrim_overlay: SCRIM_OVERLAY,
            shadow_soft: rgba(0, 0, 0, 0.20),
            shadow_float: rgba(0, 0, 0, 0.42),
            shadow_deep: rgba(0, 0, 0, 0.55),
            viewer_backdrop: VIEWER_BACKDROP,
            viewer_surface: VIEWER_SURFACE,
            viewer_control_hover: VIEWER_CONTROL_HOVER,
            viewer_control_active: VIEWER_CONTROL_ACTIVE,
            viewer_fg: WHITE,
            viewer_shadow: BLACK,
            meter_mono: MeterPaletteTokens {
                bg: rgb(0x19, 0x19, 0x19),
                track: rgba(255, 255, 255, 0.075),
                grid: rgba(255, 255, 255, 0.08),
                axis: rgba(255, 255, 255, 0.16),
                label: rgb(0xa3, 0xa3, 0xa3),
                level_low: rgb(0x88, 0x88, 0x88),
                level_mid: rgb(0xf2, 0xf2, 0xf2),
                level_warn: rgb(0xed, 0xa2, 0x09),
                level_clip: rgb(0xeb, 0x7a, 0x7a),
                rms_marker: rgba(255, 255, 255, 0.88),
                peak_cap: rgb(0xf2, 0xf2, 0xf2),
                series: [
                    rgb(0xf2, 0xf2, 0xf2),
                    rgb(0x94, 0x94, 0x94),
                    rgb(0xc8, 0xc8, 0xc8),
                    rgb(0x70, 0x70, 0x70),
                    rgb(0xae, 0xae, 0xae),
                    rgb(0x5c, 0x5c, 0x5c),
                ],
            },
            meter_classic: MeterPaletteTokens {
                bg: rgb(0x19, 0x19, 0x19),
                track: rgba(255, 255, 255, 0.075),
                grid: rgba(255, 255, 255, 0.08),
                axis: rgba(255, 255, 255, 0.16),
                label: rgb(0xa3, 0xa3, 0xa3),
                level_low: rgb(0x22, 0xc5, 0x5e),
                level_mid: rgb(0x4a, 0xde, 0x80),
                level_warn: rgb(0xed, 0xa2, 0x09),
                level_clip: rgb(0xeb, 0x7a, 0x7a),
                rms_marker: rgba(255, 255, 255, 0.88),
                peak_cap: rgb(0xf2, 0xf2, 0xf2),
                series: [
                    rgb(0x4a, 0xde, 0x80),
                    rgb(0xc0, 0x84, 0xfc),
                    rgb(0x60, 0xa5, 0xfa),
                    rgb(0xed, 0xa2, 0x09),
                    rgb(0x2d, 0xd4, 0xbf),
                    rgb(0xf4, 0x72, 0xb6),
                ],
            },
            meter_dark_scope: METER_DARK_SCOPE,
        }
    }

    pub const fn for_theme(preference: ThemePreference, system_dark: bool) -> Self {
        match preference {
            ThemePreference::Light => Self::light(),
            ThemePreference::Dark => Self::dark(),
            ThemePreference::System => {
                if system_dark {
                    Self::dark()
                } else {
                    Self::light()
                }
            }
        }
    }

    /// Real-time audio analysis palette for `choice`.
    pub const fn meter_palette(&self, choice: MeterPaletteChoice) -> MeterPaletteTokens {
        match choice {
            MeterPaletteChoice::Monochrome => self.meter_mono,
            MeterPaletteChoice::Classic => self.meter_classic,
            MeterPaletteChoice::DarkScope => self.meter_dark_scope,
        }
    }

    /// Hover fill of the primary (accent) button.
    pub fn primary_hover(&self) -> RgbaColor {
        self.accent.hover_shade()
    }

    /// Pressed fill of the primary (accent) button.
    pub fn primary_active(&self) -> RgbaColor {
        self.accent.active_shade()
    }

    /// Hover fill of the danger (`err`) button.
    pub fn danger_hover(&self) -> RgbaColor {
        self.err.hover_shade()
    }

    /// Pressed fill of the danger (`err`) button.
    pub fn danger_active(&self) -> RgbaColor {
        self.err.active_shade()
    }

    /// Hover fill of the success (`ok`) button.
    pub fn success_hover(&self) -> RgbaColor {
        self.ok.hover_shade()
    }

    /// Pressed fill of the success (`ok`) button.
    pub fn success_active(&self) -> RgbaColor {
        self.ok.active_shade()
    }

    /// Hover fill of the warning (`warn`) button.
    pub fn warning_hover(&self) -> RgbaColor {
        self.warn.hover_shade()
    }

    /// Pressed fill of the warning (`warn`) button.
    pub fn warning_active(&self) -> RgbaColor {
        self.warn.active_shade()
    }

    /// Hover fill of the info (`cue`) button.
    pub fn info_hover(&self) -> RgbaColor {
        self.cue.hover_shade()
    }

    /// Pressed fill of the info (`cue`) button.
    pub fn info_active(&self) -> RgbaColor {
        self.cue.active_shade()
    }
}

/// UI font stack from `src/styles/tokens.css`.
pub const FONT_UI_STACK: &[&str] = &[
    "-apple-system",
    "BlinkMacSystemFont",
    "SF Pro Text",
    "Inter",
    "Segoe UI Variable Text",
    "PingFang SC",
    "Microsoft YaHei UI",
    "system-ui",
    "sans-serif",
];

/// Monospace font stack from `src/styles/tokens.css`.
pub const FONT_MONO_STACK: &[&str] = &[
    "SF Mono",
    "ui-monospace",
    "SFMono-Regular",
    "Menlo",
    "Consolas",
    "monospace",
];

/// Monospace family registered with the platform text system.
///
/// GPUI lays out with CoreText on macOS, which panics on an unregistered
/// family, so this is always a concrete face from [`FONT_MONO_STACK`].
pub const fn platform_mono_font_family() -> &'static str {
    #[cfg(target_os = "macos")]
    {
        "Menlo"
    }
    #[cfg(target_os = "windows")]
    {
        "Consolas"
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        "monospace"
    }
}

// ---------------------------------------------------------------------------
// Radius scale (px). `MonoTheme` mirrors SM–XL as `radius_*` fields.
// ---------------------------------------------------------------------------

/// 2 px — progress tracks, drag carets and other hairline bars.
pub const RADIUS_2XS: f32 = 2.0;
/// 4 px — keycaps and tiny window-control glyph boxes.
pub const RADIUS_XS: f32 = 4.0;
/// 6 px — buttons, inputs, menu rows.
pub const RADIUS_SM: f32 = 6.0;
/// 8 px — inset cards, callouts, tool cards, chips.
pub const RADIUS_MD: f32 = 8.0;
/// 12 px — floating surfaces: popovers, chat bubbles, viewer frame.
pub const RADIUS_LG: f32 = 12.0;
/// 16 px — the AI composer card.
pub const RADIUS_XL: f32 = 16.0;
pub const RADIUS_2XL: f32 = 16.8;
pub const RADIUS_3XL: f32 = 21.6;
pub const RADIUS_4XL: f32 = 26.4;
/// Pill / circle: larger than any control so corners always fully round.
pub const RADIUS_FULL: f32 = 9999.0;

// ---------------------------------------------------------------------------
// Type scale (px). Every `mm-ui` text size is one of these steps.
// ---------------------------------------------------------------------------

/// 10 px — micro text: badges, keycaps, counters, context-usage chip.
pub const FONT_SIZE_2XS: f32 = 10.0;
/// 11 px — captions: metadata, helper text, section eyebrows, timestamps.
pub const FONT_SIZE_XS: f32 = 11.0;
/// 12 px — dense UI: table cells, buttons, menu rows, form labels, trace summaries.
pub const FONT_SIZE_SM: f32 = 12.0;
/// 13 px — default body text; GPUI's `Theme::font_size`.
pub const FONT_SIZE_MD: f32 = 13.0;
/// 13.5 px — AI transcript prose (assistant markdown and the user bubble).
///
/// Deliberate optical adjustment, not a missed snap: long-form reading text sits half a
/// step above dense UI body text, paired with [`LINE_HEIGHT_READING`], so a transcript
/// reads as prose next to 13 px chrome without jumping to the 14 px heading step.
pub const FONT_SIZE_READING: f32 = 13.5;
/// 14 px — emphasized body: composer input, card titles, markdown body base.
pub const FONT_SIZE_LG: f32 = 14.0;
/// 16 px — section headings, markdown `h2`.
pub const FONT_SIZE_XL: f32 = 16.0;
/// 18 px — page and dialog titles, markdown `h1`.
pub const FONT_SIZE_2XL: f32 = 18.0;
/// 24 px — display text: the about-page wordmark and empty-state hero.
pub const FONT_SIZE_3XL: f32 = 24.0;

/// Line height for [`FONT_SIZE_2XS`] micro text.
pub const LINE_HEIGHT_2XS: f32 = 12.0;
/// Line height for [`FONT_SIZE_XS`] captions.
pub const LINE_HEIGHT_XS: f32 = 16.0;
/// Line height for [`FONT_SIZE_SM`] dense UI text.
pub const LINE_HEIGHT_SM: f32 = 18.0;
/// Line height for [`FONT_SIZE_MD`] / [`FONT_SIZE_LG`] body text and the user bubble.
pub const LINE_HEIGHT_MD: f32 = 20.0;
/// Line height for [`FONT_SIZE_READING`] transcript prose.
pub const LINE_HEIGHT_READING: f32 = 21.0;

// ---------------------------------------------------------------------------
// Spacing scale (px) on a 2 px grid; the suffix is the pixel value.
// ---------------------------------------------------------------------------

/// No space.
pub const SPACE_0: f32 = 0.0;
/// 1 px — hairline nudges that align a border with its neighbour.
pub const SPACE_1: f32 = 1.0;
/// 2 px — icon-to-label micro gaps, compact vertical padding.
pub const SPACE_2: f32 = 2.0;
/// 4 px — tight gaps inside chips and stacked labels.
pub const SPACE_4: f32 = 4.0;
/// 6 px — gaps between inline controls, small card offsets.
pub const SPACE_6: f32 = 6.0;
/// 8 px — default gap between related controls; menu and popover margins.
pub const SPACE_8: f32 = 8.0;
/// 10 px — horizontal padding of compact cards, buttons and pills.
pub const SPACE_10: f32 = 10.0;
/// 12 px — default panel and card padding.
pub const SPACE_12: f32 = 12.0;
/// 14 px — padding of roomier cards and settings rows.
pub const SPACE_14: f32 = 14.0;
/// 16 px — section padding, gaps between groups.
pub const SPACE_16: f32 = 16.0;
/// 20 px — floating-overlay offsets from window edges.
pub const SPACE_20: f32 = 20.0;
/// 24 px — page gutters (settings, AI transcript).
pub const SPACE_24: f32 = 24.0;
/// 28 px — large empty-state offsets.
pub const SPACE_28: f32 = 28.0;
/// 32 px — roomy empty-state padding.
pub const SPACE_32: f32 = 32.0;

// ---------------------------------------------------------------------------
// Control heights (px).
// ---------------------------------------------------------------------------

/// 20 px — inline badges, cell buttons, titlebar glyph buttons.
pub const CONTROL_H_XS: f32 = 20.0;
/// 24 px — compact buttons, menu rows, inline editors.
pub const CONTROL_H_SM: f32 = 24.0;
/// 26 px — tabs in the 34 px dock and worklist tab strips (4 px inset each side).
pub const CONTROL_H_TAB: f32 = 26.0;
/// 28 px — default buttons, inputs, selects and toolbar rows.
pub const CONTROL_H_MD: f32 = 28.0;
/// 32 px — large buttons and settings navigation rows.
pub const CONTROL_H_LG: f32 = 32.0;
/// 36 px — prominent bars: the image viewer toolbar.
pub const CONTROL_H_XL: f32 = 36.0;

// ---------------------------------------------------------------------------
// Icon and indicator sizes (px).
// ---------------------------------------------------------------------------

/// 6 px — status dots in badges, tool cards and trace rows.
pub const ICON_SIZE_3XS: f32 = 6.0;
/// 8 px — notification dots in toasts and the command center.
pub const ICON_SIZE_2XS: f32 = 8.0;
/// 10 px — inline glyphs inside table cells and column headers.
pub const ICON_SIZE_XS: f32 = 10.0;
/// 12 px — default glyph inside compact buttons and menu rows.
pub const ICON_SIZE_SM: f32 = 12.0;
/// 14 px — glyphs in default buttons and list rows.
pub const ICON_SIZE_MD: f32 = 14.0;
/// 16 px — navigation and tab icons.
pub const ICON_SIZE_LG: f32 = 16.0;

#[cfg(test)]
mod tests {
    use super::*;

    fn assert_rgb(color: RgbaColor, hex: &str) {
        assert_eq!(color.to_hex(), hex);
        assert_eq!(color.a, 1.0);
    }

    fn assert_rgba(color: RgbaColor, r: u8, g: u8, b: u8, a: f32) {
        assert_eq!((color.r, color.g, color.b), (r, g, b));
        assert_eq!(color.a, a);
    }

    #[test]
    fn light_and_dark_match_tokens_css() {
        let light = ThemeTokens::light();
        assert_rgb(light.bg, "#ffffff");
        assert_rgb(light.bg_chrome, "#f8f8f8");
        assert_rgb(light.bg_panel, "#f5f5f5");
        assert_rgb(light.bg_elev, "#ffffff");
        assert_rgb(light.bg_subtle, "#f0f0f0");
        assert_rgba(light.bg_hover, 0, 0, 0, 0.045);
        assert_rgb(light.bg_row_alt, "#fafafa");
        assert_rgba(light.bg_sel, 0, 0, 0, 0.095);
        assert_rgba(light.bg_play, 0, 0, 0, 0.045);
        assert_rgba(light.border, 0, 0, 0, 0.075);
        assert_rgba(light.border_strong, 0, 0, 0, 0.13);
        assert_rgb(light.fg, "#101010");
        assert_rgb(light.fg_2, "#5c5c5c");
        assert_rgb(light.fg_3, "#767676");
        assert_rgb(light.accent, "#191919");
        assert_rgba(light.accent_soft, 0, 0, 0, 0.085);
        assert_rgb(light.accent_fg, "#ffffff");
        assert_rgb(light.ok, "#166534");
        assert_rgba(light.ok_bg, 21, 128, 61, 0.1);
        assert_rgb(light.warn, "#b87400");
        assert_rgba(light.warn_bg, 184, 116, 0, 0.11);
        assert_rgb(light.err, "#c93b3b");
        assert_rgba(light.err_bg, 201, 59, 59, 0.10);
        assert_rgb(light.err_fg, "#ffffff");
        assert_rgb(light.cue, "#6d28d9");
        assert_rgba(light.cue_bg, 109, 40, 217, 0.1);
        assert_rgb(light.focus, "#191919");
        assert_rgba(light.sb_thumb, 0, 0, 0, 0.28);
        assert_rgba(light.sb_thumb_hover, 0, 0, 0, 0.44);
        assert_rgba(light.sb_thumb_active, 0, 0, 0, 0.60);
        assert_eq!(light.sb_track.a, 0.0);

        let dark = ThemeTokens::dark();
        assert_rgb(dark.bg, "#191919");
        assert_rgb(dark.bg_chrome, "#1f1f1f");
        assert_rgb(dark.bg_panel, "#232323");
        assert_rgb(dark.bg_elev, "#2e2e2e");
        assert_rgb(dark.bg_subtle, "#2a2a2a");
        assert_rgba(dark.bg_hover, 255, 255, 255, 0.065);
        assert_rgba(dark.bg_row_alt, 255, 255, 255, 0.018);
        assert_rgba(dark.bg_sel, 255, 255, 255, 0.125);
        assert_rgba(dark.bg_play, 255, 255, 255, 0.06);
        assert_rgba(dark.border, 255, 255, 255, 0.075);
        assert_rgba(dark.border_strong, 255, 255, 255, 0.135);
        assert_rgb(dark.fg, "#f2f2f2");
        assert_rgb(dark.fg_2, "#a3a3a3");
        assert_rgb(dark.fg_3, "#888888");
        assert_rgb(dark.accent, "#ececec");
        assert_rgba(dark.accent_soft, 255, 255, 255, 0.12);
        assert_rgb(dark.accent_fg, "#141414");
        assert_rgb(dark.ok, "#4ade80");
        assert_rgba(dark.ok_bg, 74, 222, 128, 0.12);
        assert_rgb(dark.warn, "#eda209");
        assert_rgba(dark.warn_bg, 237, 162, 9, 0.14);
        assert_rgb(dark.err, "#eb7a7a");
        assert_rgba(dark.err_bg, 235, 122, 122, 0.14);
        assert_rgb(dark.err_fg, "#141414");
        assert_rgb(dark.cue, "#c084fc");
        assert_rgba(dark.cue_bg, 192, 132, 252, 0.14);
        assert_rgb(dark.focus, "#f2f2f2");
        assert_rgba(dark.sb_thumb, 255, 255, 255, 0.24);
        assert_rgba(dark.sb_thumb_hover, 255, 255, 255, 0.38);
        assert_rgba(dark.sb_thumb_active, 255, 255, 255, 0.52);
        assert_eq!(dark.sb_track.a, 0.0);

        assert_eq!(
            ThemeTokens::for_theme(ThemePreference::Light, true)
                .bg
                .to_hex(),
            "#ffffff"
        );
        assert_eq!(
            ThemeTokens::for_theme(ThemePreference::Dark, false)
                .bg
                .to_hex(),
            "#191919"
        );
        assert_eq!(
            ThemeTokens::for_theme(ThemePreference::System, true)
                .bg
                .to_hex(),
            "#191919"
        );
        assert_eq!(
            ThemeTokens::for_theme(ThemePreference::System, false)
                .bg
                .to_hex(),
            "#ffffff"
        );
        assert_eq!(RADIUS_SM, 6.0);
        assert_eq!(
            FONT_UI_STACK,
            &[
                "-apple-system",
                "BlinkMacSystemFont",
                "SF Pro Text",
                "Inter",
                "Segoe UI Variable Text",
                "PingFang SC",
                "Microsoft YaHei UI",
                "system-ui",
                "sans-serif",
            ]
        );
        assert_eq!(
            FONT_MONO_STACK,
            &[
                "SF Mono",
                "ui-monospace",
                "SFMono-Regular",
                "Menlo",
                "Consolas",
                "monospace",
            ]
        );
        assert!(FONT_MONO_STACK.contains(&platform_mono_font_family()));
        assert_eq!(RADIUS_MD, 8.0);
        assert_eq!(RADIUS_LG, 12.0);
        assert_eq!(RADIUS_XL, 16.0);
    }

    #[test]
    fn extended_colour_tokens_keep_the_former_ui_literals() {
        for (tokens, dark) in [(ThemeTokens::light(), false), (ThemeTokens::dark(), true)] {
            assert_rgb(tokens.send_accent, "#c6623f");
            assert_rgb(tokens.send_accent_hover, "#d46d49");
            assert_rgb(tokens.send_accent_fg, "#ffffff");
            let pick = |dark_hex, light_hex| if dark { dark_hex } else { light_hex };
            assert_rgb(tokens.send_disabled_bg, pick("#3b3b3b", "#efefef"));
            assert_rgb(tokens.send_disabled_fg, pick("#8d8d8d", "#888888"));
            assert_rgb(tokens.surface_bubble, pick("#252424", "#f3f3f3"));
            assert_rgb(tokens.surface_code, pick("#1c1c1c", "#fafafa"));
            assert_rgb(tokens.surface_button, pick("#383838", "#f0f0f0"));
            assert_rgb(tokens.surface_button_hover, pick("#454545", "#e6e6e6"));
            assert_rgb(tokens.surface_menu_hover, pick("#484848", "#e5e5e5"));
            if dark {
                assert_rgb(tokens.surface_error_box, "#412221");
            } else {
                assert_rgba(tokens.surface_error_box, 201, 59, 59, 0.08);
            }
            let alpha = |dark_alpha, light_alpha| if dark { dark_alpha } else { light_alpha };
            assert_rgba(tokens.scrim, 0, 0, 0, alpha(0.55, 0.28));
            assert_rgba(tokens.scrim_overlay, 0, 0, 0, 0.45);
            assert_rgba(tokens.shadow_soft, 0, 0, 0, alpha(0.20, 0.06));
            assert_rgba(tokens.shadow_float, 0, 0, 0, alpha(0.42, 0.12));
            assert_rgba(tokens.shadow_deep, 0, 0, 0, alpha(0.55, 0.18));
            assert_rgb(tokens.viewer_backdrop, "#08090c");
            assert_rgb(tokens.viewer_surface, "#121216");
            assert_rgb(tokens.viewer_control_hover, "#262730");
            assert_rgb(tokens.viewer_control_active, "#343542");
            assert_rgb(tokens.viewer_fg, "#ffffff");
            assert_rgb(tokens.viewer_shadow, "#000000");
        }
    }

    #[test]
    fn shade_derivations_scale_alpha_like_gpui_opacity() {
        let tokens = ThemeTokens::light();
        assert_eq!(tokens.primary_hover(), rgba(0x19, 0x19, 0x19, 0.9));
        assert_eq!(tokens.primary_active(), rgba(0x19, 0x19, 0x19, 0.84));
        assert_eq!(tokens.danger_hover(), rgba(0xc9, 0x3b, 0x3b, 0.9));
        assert_eq!(tokens.danger_active(), rgba(0xc9, 0x3b, 0x3b, 0.84));
        assert_eq!(tokens.success_hover().a, 0.9);
        assert_eq!(tokens.warning_active().a, 0.84);
        assert_eq!(tokens.info_hover(), tokens.cue.opacity(HOVER_SHADE_OPACITY));
        assert_eq!(
            tokens.info_active(),
            tokens.cue.opacity(ACTIVE_SHADE_OPACITY)
        );
        // Translucent inputs keep their own alpha, and factors clamp to 0..=1.
        assert_eq!(tokens.err_bg.opacity(0.5).a, 0.10 * 0.5);
        assert_eq!(tokens.fg.opacity(2.0), tokens.fg);
        assert_eq!(tokens.fg.opacity(-1.0).a, 0.0);
    }

    #[test]
    fn size_scales_are_strictly_increasing_and_on_their_grids() {
        let scales: [(&str, &[f32]); 7] = [
            (
                "type",
                &[
                    FONT_SIZE_2XS,
                    FONT_SIZE_XS,
                    FONT_SIZE_SM,
                    FONT_SIZE_MD,
                    FONT_SIZE_READING,
                    FONT_SIZE_LG,
                    FONT_SIZE_XL,
                    FONT_SIZE_2XL,
                    FONT_SIZE_3XL,
                ],
            ),
            (
                "line height",
                &[
                    LINE_HEIGHT_2XS,
                    LINE_HEIGHT_XS,
                    LINE_HEIGHT_SM,
                    LINE_HEIGHT_MD,
                    LINE_HEIGHT_READING,
                ],
            ),
            (
                "spacing",
                &[
                    SPACE_0, SPACE_1, SPACE_2, SPACE_4, SPACE_6, SPACE_8, SPACE_10, SPACE_12,
                    SPACE_14, SPACE_16, SPACE_20, SPACE_24, SPACE_28, SPACE_32,
                ],
            ),
            (
                "control height",
                &[
                    CONTROL_H_XS,
                    CONTROL_H_SM,
                    CONTROL_H_TAB,
                    CONTROL_H_MD,
                    CONTROL_H_LG,
                    CONTROL_H_XL,
                ],
            ),
            (
                "icon",
                &[
                    ICON_SIZE_3XS,
                    ICON_SIZE_2XS,
                    ICON_SIZE_XS,
                    ICON_SIZE_SM,
                    ICON_SIZE_MD,
                    ICON_SIZE_LG,
                ],
            ),
            (
                "radius",
                &[
                    RADIUS_2XS,
                    RADIUS_XS,
                    RADIUS_SM,
                    RADIUS_MD,
                    RADIUS_LG,
                    RADIUS_XL,
                    RADIUS_FULL,
                ],
            ),
            ("tab inset", &[CONTROL_H_TAB, crate::TABS_BAR_HEIGHT as f32]),
        ];
        for (name, scale) in scales {
            assert!(
                scale.windows(2).all(|pair| pair[0] < pair[1]),
                "{name} scale must increase: {scale:?}"
            );
        }
        // Only the reading step and the 1 px hairline sit off the whole-pixel / 2 px grids.
        for size in [
            FONT_SIZE_2XS,
            FONT_SIZE_XS,
            FONT_SIZE_SM,
            FONT_SIZE_MD,
            FONT_SIZE_LG,
            FONT_SIZE_XL,
            FONT_SIZE_2XL,
            FONT_SIZE_3XL,
        ] {
            assert_eq!(size.fract(), 0.0, "{size}");
        }
        assert_eq!(FONT_SIZE_READING, 13.5);
        for space in [
            SPACE_0, SPACE_2, SPACE_4, SPACE_6, SPACE_8, SPACE_10, SPACE_12, SPACE_14, SPACE_16,
            SPACE_20, SPACE_24, SPACE_28, SPACE_32,
        ] {
            assert_eq!(space % 2.0, 0.0, "{space}");
        }
        assert_eq!(SPACE_1, 1.0);
        assert_eq!(
            (crate::TABS_BAR_HEIGHT as f32 - CONTROL_H_TAB) / 2.0,
            SPACE_4
        );
    }

    #[test]
    fn meter_palette_tokens_match_theme_and_keep_dark_scope_constant() {
        let light = ThemeTokens::light();
        let dark = ThemeTokens::dark();
        assert_ne!(
            light.meter_palette(MeterPaletteChoice::Monochrome).bg,
            dark.meter_palette(MeterPaletteChoice::Monochrome).bg
        );
        assert_ne!(
            light.meter_palette(MeterPaletteChoice::Classic).bg,
            dark.meter_palette(MeterPaletteChoice::Classic).bg
        );
        assert_eq!(
            light.meter_palette(MeterPaletteChoice::DarkScope),
            dark.meter_palette(MeterPaletteChoice::DarkScope)
        );
        assert_eq!(
            light.meter_palette(MeterPaletteChoice::DarkScope).bg,
            light.viewer_backdrop
        );
        assert_eq!(
            serde_json::to_string(&MeterPaletteChoice::DarkScope).unwrap(),
            "\"darkScope\""
        );
        let parsed: MeterPaletteChoice = serde_json::from_str("\"classic\"").unwrap();
        assert_eq!(parsed, MeterPaletteChoice::Classic);
    }
}
