//! Workbench breakpoints and dock sizing.
//! Arithmetic matches `src/components/layout/layout-metrics.ts`, including
//! `Math.round` half-up (ties toward +∞) and `Math.floor`.

use crate::js_round;

pub const RIGHT_DRAWER_MAX_WIDTH: i32 = 999;
pub const CENTER_WIDTH_MIN: i32 = 420;
pub const LEFT_DOCK_WIDTH_DEFAULT: i32 = 300;
pub const LEFT_DOCK_WIDTH_MIN: i32 = 220;
pub const LEFT_DOCK_WIDTH_MAX: i32 = 560;
pub const RIGHT_DOCK_WIDTH_DEFAULT: i32 = 360;
pub const RIGHT_DOCK_WIDTH_MIN: i32 = 240;
pub const RIGHT_DOCK_WIDTH_MAX: i32 = 680;
pub const NARROW_CENTER_WIDTH_MIN: i32 = 300;
pub const NARROW_DOCK_WIDTH_MIN: i32 = 180;
pub const BOTTOM_DOCK_HEIGHT_DEFAULT: i32 = 240;
pub const BOTTOM_DOCK_HEIGHT_MIN: i32 = 148;
pub const BOTTOM_DOCK_HEIGHT_MAX: i32 = 460;
pub const TABLE_HEIGHT_MIN: i32 = 150;
pub const TRACK_ROW_HEIGHT: i32 = 27;
pub const TRACK_HEADER_HEIGHT: i32 = 25;
pub const TOP_BAR_HEIGHT: i32 = 40;
pub const TABS_BAR_HEIGHT: i32 = 34;
pub const FOOTER_HEIGHT: i32 = 72;
pub const MAC_TRAFFIC_LIGHTS_INSET_PX: i32 = 76;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ResolvedDockTrackWidths {
    pub left: i32,
    pub right: i32,
}

fn js_floor(value: f64) -> i32 {
    value.floor() as i32
}

pub fn clamp_range(value: f64, min: i32, max: i32, fallback: i32) -> i32 {
    if !value.is_finite() {
        return fallback;
    }
    (js_round(value) as i32).max(min).min(max)
}

pub fn clamp_left_dock_width(width: f64, viewport_width: Option<f64>) -> i32 {
    let dynamic_max = match viewport_width {
        Some(viewport) if viewport.is_finite() && viewport > 0.0 => LEFT_DOCK_WIDTH_MIN
            .max(LEFT_DOCK_WIDTH_MAX.min(js_floor(viewport - f64::from(CENTER_WIDTH_MIN)))),
        _ => LEFT_DOCK_WIDTH_MAX,
    };
    clamp_range(
        width,
        LEFT_DOCK_WIDTH_MIN,
        dynamic_max,
        LEFT_DOCK_WIDTH_DEFAULT,
    )
}

pub fn clamp_right_dock_width(width: f64, viewport_width: Option<f64>) -> i32 {
    let dynamic_max = match viewport_width {
        Some(viewport) if viewport.is_finite() && viewport > 0.0 => RIGHT_DOCK_WIDTH_MIN
            .max(RIGHT_DOCK_WIDTH_MAX.min(js_floor(viewport - f64::from(CENTER_WIDTH_MIN)))),
        _ => RIGHT_DOCK_WIDTH_MAX,
    };
    clamp_range(
        width,
        RIGHT_DOCK_WIDTH_MIN,
        dynamic_max,
        RIGHT_DOCK_WIDTH_DEFAULT,
    )
}

pub fn clamp_bottom_dock_height(height: f64, viewport_height: Option<f64>) -> i32 {
    let dynamic_max = match viewport_height {
        Some(viewport) if viewport.is_finite() && viewport > 0.0 => {
            let reserved = TOP_BAR_HEIGHT + TABS_BAR_HEIGHT + FOOTER_HEIGHT + TABLE_HEIGHT_MIN;
            BOTTOM_DOCK_HEIGHT_MIN
                .max(BOTTOM_DOCK_HEIGHT_MAX.min(js_floor(viewport - f64::from(reserved))))
        }
        _ => BOTTOM_DOCK_HEIGHT_MAX,
    };
    clamp_range(
        height,
        BOTTOM_DOCK_HEIGHT_MIN,
        dynamic_max,
        BOTTOM_DOCK_HEIGHT_DEFAULT,
    )
}

pub fn resolve_dock_track_widths(
    viewport_width: f64,
    left_open: bool,
    left_size: f64,
    right_open: bool,
    right_size: f64,
) -> ResolvedDockTrackWidths {
    if !left_open && !right_open {
        return ResolvedDockTrackWidths { left: 0, right: 0 };
    }
    if !viewport_width.is_finite() || viewport_width <= 0.0 {
        return ResolvedDockTrackWidths {
            left: if left_open {
                clamp_left_dock_width(left_size, None)
            } else {
                0
            },
            right: if right_open {
                clamp_right_dock_width(right_size, None)
            } else {
                0
            },
        };
    }

    let is_narrow = viewport_width <= f64::from(RIGHT_DRAWER_MAX_WIDTH);
    let center_min = if is_narrow {
        NARROW_CENTER_WIDTH_MIN
    } else {
        360
    };
    let min_left = if is_narrow {
        NARROW_DOCK_WIDTH_MIN
    } else {
        LEFT_DOCK_WIDTH_MIN
    };
    let min_right = if is_narrow {
        NARROW_DOCK_WIDTH_MIN
    } else {
        RIGHT_DOCK_WIDTH_MIN
    };
    let available = 0.max(js_floor(viewport_width - f64::from(center_min)));

    if left_open && !right_open {
        let max_left = LEFT_DOCK_WIDTH_MAX.min(available);
        let eff_min = min_left.min(max_left);
        return ResolvedDockTrackWidths {
            left: clamp_range(
                left_size,
                eff_min,
                max_left,
                LEFT_DOCK_WIDTH_DEFAULT.min(max_left),
            ),
            right: 0,
        };
    }

    if !left_open && right_open {
        let max_right = RIGHT_DOCK_WIDTH_MAX.min(available);
        let eff_min = min_right.min(max_right);
        return ResolvedDockTrackWidths {
            left: 0,
            right: clamp_range(
                right_size,
                eff_min,
                max_right,
                RIGHT_DOCK_WIDTH_DEFAULT.min(max_right),
            ),
        };
    }

    let desired_left = clamp_range(
        left_size,
        min_left,
        LEFT_DOCK_WIDTH_MAX,
        LEFT_DOCK_WIDTH_DEFAULT,
    );
    let desired_right = clamp_range(
        right_size,
        min_right,
        RIGHT_DOCK_WIDTH_MAX,
        RIGHT_DOCK_WIDTH_DEFAULT,
    );
    if desired_left + desired_right <= available {
        return ResolvedDockTrackWidths {
            left: desired_left,
            right: desired_right,
        };
    }

    if available >= min_left + min_right {
        let ratio = f64::from(available) / f64::from(desired_left + desired_right);
        let mut left = min_left.max(js_round(f64::from(desired_left) * ratio) as i32);
        let right = min_right.max(available - left);
        if left + right > available {
            left = min_left.max(available - right);
        }
        return ResolvedDockTrackWidths { left, right };
    }

    let left = js_floor(f64::from(available) / 2.0);
    ResolvedDockTrackWidths {
        left,
        right: 0.max(available - left),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn phase0_layout_cases() {
        assert_eq!(clamp_range(f64::NAN, 10, 20, 15), 15);
        assert_eq!(clamp_range(25.4, 10, 20, 15), 20);
        assert_eq!(TOP_BAR_HEIGHT, 40);
        assert_eq!(TABS_BAR_HEIGHT, 34);
        assert_eq!(FOOTER_HEIGHT, 72);
        assert_eq!(TRACK_HEADER_HEIGHT, 25);
        assert_eq!(TRACK_ROW_HEIGHT, 27);

        assert_eq!(
            resolve_dock_track_widths(1280.0, false, 300.0, false, 360.0),
            ResolvedDockTrackWidths { left: 0, right: 0 }
        );
        assert_eq!(
            resolve_dock_track_widths(0.0, true, 300.0, true, 360.0),
            ResolvedDockTrackWidths {
                left: 300,
                right: 360
            }
        );
        assert_eq!(
            resolve_dock_track_widths(f64::NAN, true, 300.0, true, 360.0),
            ResolvedDockTrackWidths {
                left: 300,
                right: 360
            }
        );
        assert_eq!(
            resolve_dock_track_widths(1280.0, true, 300.0, true, 360.0),
            ResolvedDockTrackWidths {
                left: 300,
                right: 360
            }
        );
        assert_eq!(
            resolve_dock_track_widths(880.0, false, 300.0, true, 360.0),
            ResolvedDockTrackWidths {
                left: 0,
                right: 360
            }
        );
        assert_eq!(
            resolve_dock_track_widths(880.0, true, 300.0, false, 360.0),
            ResolvedDockTrackWidths {
                left: 300,
                right: 0
            }
        );

        let narrow880 = resolve_dock_track_widths(880.0, true, 300.0, true, 360.0);
        assert!(narrow880.left >= NARROW_DOCK_WIDTH_MIN);
        assert!(narrow880.right >= NARROW_DOCK_WIDTH_MIN);
        assert!(narrow880.left + narrow880.right <= 880 - NARROW_CENTER_WIDTH_MIN);

        let narrow720 = resolve_dock_track_widths(720.0, true, 300.0, true, 360.0);
        assert!(narrow720.left >= NARROW_DOCK_WIDTH_MIN);
        assert!(narrow720.right >= NARROW_DOCK_WIDTH_MIN);
        assert!(narrow720.left + narrow720.right <= 720 - NARROW_CENTER_WIDTH_MIN);

        assert_eq!(
            resolve_dock_track_widths(620.0, true, 300.0, true, 360.0),
            ResolvedDockTrackWidths {
                left: 160,
                right: 160
            }
        );
    }

    #[test]
    fn clamps_with_javascript_rounding_and_bound_order() {
        assert_eq!(
            clamp_range(f64::from_bits(0.5f64.to_bits() - 1), 0, 1, 0),
            0
        );
        assert_eq!(clamp_range(-1.5, -10, 10, 0), -1);
        assert_eq!(clamp_range(12.0, 20, 10, 15), 10);
    }
}
