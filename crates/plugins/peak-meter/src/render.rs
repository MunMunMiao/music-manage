//! Responsive vector painting for the peak meter.
//!
//! Geometry is computed in canvas-local f32 pixels, so bars shrink continuously with the pane
//! instead of clipping: even eight channels inside a 128 px pane keep at least 6 px bars and
//! 2 px gaps while the total width stays inside the available space.

use gpui_kit::Hsla;
use rv_audio::analysis::{PeakChannelState, PeakHoldMode};
use rv_ui_kit::components::{PlotPainter, PlotPoint, PlotRect, PlotTextAlign};
use rv_ui_kit::theme::{MeterPalette, metrics};

use crate::state::{MeterBarStyle, MeterOrientation, PeakMeterState};

/// Smallest lane thickness (px).
pub(crate) const MIN_BAR_THICKNESS: f32 = 6.0;
/// Smallest gap between lanes (px).
pub(crate) const MIN_BAR_GAP: f32 = 2.0;
/// Outer canvas inset (px).
const EDGE_PAD: f32 = 4.0;
/// Clip lamp thickness (px).
const CLIP_LAMP: f32 = 4.0;
/// Space reserved for channel labels (px).
const LABEL_ROOM: f32 = 14.0;
/// Space reserved for dB scale labels in a vertical meter (px).
const TICK_ROOM: f32 = 30.0;
/// Space reserved for dB scale labels in a horizontal meter (px).
const HORIZONTAL_TICK_ROOM: f32 = 16.0;
/// Below this height the vertical tick labels are dropped to avoid overlap.
const MIN_TICK_HEIGHT: f32 = 150.0;
/// Below this width the horizontal tick labels are dropped to avoid overlap.
const MIN_TICK_WIDTH: f32 = 220.0;
/// Channel labels are only painted when a lane is at least this wide (px).
const MIN_CHANNEL_LABEL_BAR: f32 = 11.0;
/// Discrete LED blocks per lane.
const SEGMENT_COUNT: usize = 32;
/// Fraction of each LED block that is painted; the rest is the gap.
const SEGMENT_FILL_RATIO: f32 = 0.78;
/// Peak-hold cap thickness (px).
const HOLD_CAP_THICKNESS: f32 = 2.0;
/// RMS marker thickness (px).
const RMS_THICKNESS: f32 = 1.5;
/// `Auto` turns horizontal once width exceeds height by this ratio.
const AUTO_HORIZONTAL_RATIO: f32 = 1.15;

const TICKS_48: [f32; 6] = [0.0, -6.0, -12.0, -24.0, -36.0, -48.0];
const TICKS_60: [f32; 7] = [0.0, -6.0, -12.0, -24.0, -36.0, -48.0, -60.0];
const TICKS_72: [f32; 8] = [0.0, -6.0, -12.0, -24.0, -36.0, -48.0, -60.0, -72.0];
const TICKS_90: [f32; 9] = [0.0, -6.0, -12.0, -24.0, -36.0, -48.0, -60.0, -72.0, -90.0];

/// A snapshot of everything the paint callback needs, taken once per frame.
#[derive(Debug, Clone)]
pub(crate) struct MeterFrame {
    pub(crate) state: PeakMeterState,
    pub(crate) channels: Vec<PeakChannelState>,
    pub(crate) labels: Vec<&'static str>,
    pub(crate) palette: MeterPalette,
    pub(crate) active: bool,
    pub(crate) settled: bool,
    pub(crate) idle_text: String,
}

/// Distribute `count` lanes across `avail` logical pixels.
///
/// Returns `(start, bar_thickness, gap)`. When the space allows the minimums, bars and gaps
/// grow proportionally and `start + count * bar + (count - 1) * gap == avail`. When the pane is
/// smaller than the minimums the lanes shrink evenly rather than overflowing.
pub(crate) fn compute_bar_layout(avail: f32, count: usize) -> (f32, f32, f32) {
    let count = count.max(1);
    let avail = if avail.is_finite() {
        avail.max(0.0)
    } else {
        0.0
    };
    let gaps = count.saturating_sub(1) as f32;
    let min_total = count as f32 * MIN_BAR_THICKNESS + gaps * MIN_BAR_GAP;

    let (bar, gap) = if avail >= min_total {
        let extra = avail - min_total;
        let bar = MIN_BAR_THICKNESS + extra * 0.75 / count as f32;
        let gap = MIN_BAR_GAP + if gaps > 0.0 { extra * 0.25 / gaps } else { 0.0 };
        (bar, gap)
    } else if gaps > 0.0 && avail >= count as f32 * MIN_BAR_THICKNESS {
        // Keep full-height bars and squeeze only the gaps.
        let gap = ((avail - count as f32 * MIN_BAR_THICKNESS) / gaps).max(0.0);
        (MIN_BAR_THICKNESS, gap)
    } else {
        // Too small for the minimum bar width: shrink everything, no gaps.
        (avail / count as f32, 0.0)
    };

    let total = count as f32 * bar + gaps * gap;
    let start = ((avail - total) * 0.5).max(0.0);
    (start, bar, gap)
}

/// Paint a complete peak meter in the current canvas bounds.
pub(crate) fn paint_meter(painter: &mut PlotPainter<'_>, frame: &MeterFrame) {
    let (width, height) = painter.size();
    if !width.is_finite() || !height.is_finite() || width < 2.0 || height < 2.0 {
        return;
    }
    let horizontal = match frame.state.orientation {
        MeterOrientation::Horizontal => true,
        MeterOrientation::Vertical => false,
        MeterOrientation::Auto => width > height * AUTO_HORIZONTAL_RATIO,
    };
    if horizontal {
        paint_horizontal(painter, frame, width, height);
    } else {
        paint_vertical(painter, frame, width, height);
    }
}

fn paint_vertical(painter: &mut PlotPainter<'_>, frame: &MeterFrame, width: f32, height: f32) {
    let show_ticks = frame.state.show_ticks && height >= MIN_TICK_HEIGHT;
    let tick_room = if show_ticks { TICK_ROOM } else { 0.0 };
    let label_room = if show_ticks { LABEL_ROOM } else { 0.0 };
    let clip_room = CLIP_LAMP + 2.0;
    let plot = PlotRect {
        x: EDGE_PAD + tick_room,
        y: EDGE_PAD + clip_room,
        w: (width - EDGE_PAD * 2.0 - tick_room).max(1.0),
        h: (height - EDGE_PAD * 2.0 - clip_room - label_room).max(1.0),
    };
    let range = frame.state.range_db as f32;
    let floor_db = -range;
    let (start, bar, gap) = compute_bar_layout(plot.w, frame.channels.len());

    if show_ticks {
        draw_vertical_ticks(painter, frame, plot, floor_db, range);
    }

    for (index, channel) in frame.channels.iter().enumerate() {
        let x = plot.x + start + index as f32 * (bar + gap);
        let lane = PlotRect {
            x,
            y: plot.y,
            w: bar,
            h: plot.h,
        };
        painter.fill_rect(lane, frame.palette.track);
        draw_level(
            painter,
            lane,
            level_norm(channel.peak_db, floor_db, range),
            frame.state.bar_style,
            frame.palette,
            false,
        );
        draw_markers(painter, frame, channel, lane, floor_db, range, false);
        painter.fill_rect(
            PlotRect {
                x,
                y: EDGE_PAD,
                w: bar,
                h: CLIP_LAMP,
            },
            if channel.clipped {
                frame.palette.level_clip
            } else {
                frame.palette.track
            },
        );
        if show_ticks
            && bar >= MIN_CHANNEL_LABEL_BAR
            && let Some(label) = frame.labels.get(index)
        {
            painter.draw_text(
                PlotPoint {
                    x: x + bar * 0.5,
                    y: plot.bottom() + 1.0,
                },
                label,
                metrics::FONT_SIZE_2XS,
                frame.palette.label,
                PlotTextAlign::Center,
            );
        }
    }

    paint_idle_hint(painter, frame, plot);
}

fn paint_horizontal(painter: &mut PlotPainter<'_>, frame: &MeterFrame, width: f32, height: f32) {
    let show_ticks = frame.state.show_ticks && width >= MIN_TICK_WIDTH;
    let label_room = if show_ticks { LABEL_ROOM } else { 0.0 };
    let tick_room = if show_ticks {
        HORIZONTAL_TICK_ROOM
    } else {
        0.0
    };
    let clip_room = CLIP_LAMP + 2.0;
    let plot = PlotRect {
        x: EDGE_PAD + label_room,
        y: EDGE_PAD,
        w: (width - EDGE_PAD * 2.0 - label_room - clip_room).max(1.0),
        h: (height - EDGE_PAD * 2.0 - tick_room).max(1.0),
    };
    let range = frame.state.range_db as f32;
    let floor_db = -range;
    let (start, bar, gap) = compute_bar_layout(plot.h, frame.channels.len());

    if show_ticks {
        draw_horizontal_ticks(painter, frame, plot, floor_db, range);
    }

    for (index, channel) in frame.channels.iter().enumerate() {
        let y = plot.y + start + index as f32 * (bar + gap);
        let lane = PlotRect {
            x: plot.x,
            y,
            w: plot.w,
            h: bar,
        };
        painter.fill_rect(lane, frame.palette.track);
        draw_level(
            painter,
            lane,
            level_norm(channel.peak_db, floor_db, range),
            frame.state.bar_style,
            frame.palette,
            true,
        );
        draw_markers(painter, frame, channel, lane, floor_db, range, true);
        painter.fill_rect(
            PlotRect {
                x: plot.right() + 2.0,
                y,
                w: CLIP_LAMP,
                h: bar,
            },
            if channel.clipped {
                frame.palette.level_clip
            } else {
                frame.palette.track
            },
        );
        if show_ticks
            && bar >= MIN_CHANNEL_LABEL_BAR
            && let Some(label) = frame.labels.get(index)
        {
            painter.draw_text(
                PlotPoint {
                    x: plot.x - 2.0,
                    y: y + bar * 0.5 - metrics::FONT_SIZE_2XS.as_f32() * 0.5,
                },
                label,
                metrics::FONT_SIZE_2XS,
                frame.palette.label,
                PlotTextAlign::Right,
            );
        }
    }

    paint_idle_hint(painter, frame, plot);
}

fn draw_vertical_ticks(
    painter: &mut PlotPainter<'_>,
    frame: &MeterFrame,
    plot: PlotRect,
    floor_db: f32,
    range: f32,
) {
    for db in tick_values(frame.state.range_db) {
        let norm = level_norm(*db, floor_db, range);
        let y = plot.y + plot.h * (1.0 - norm);
        painter.stroke_line(
            PlotPoint { x: plot.x, y },
            PlotPoint { x: plot.right(), y },
            1.0,
            frame.palette.grid,
        );
        painter.draw_text(
            PlotPoint {
                x: plot.x - 3.0,
                y: y - metrics::FONT_SIZE_2XS.as_f32() * 0.5,
            },
            &format!("{db:.0}"),
            metrics::FONT_SIZE_2XS,
            frame.palette.label,
            PlotTextAlign::Right,
        );
    }
    painter.stroke_line(
        PlotPoint {
            x: plot.x,
            y: plot.y,
        },
        PlotPoint {
            x: plot.right(),
            y: plot.y,
        },
        1.0,
        frame.palette.axis,
    );
}

fn draw_horizontal_ticks(
    painter: &mut PlotPainter<'_>,
    frame: &MeterFrame,
    plot: PlotRect,
    floor_db: f32,
    range: f32,
) {
    for db in tick_values(frame.state.range_db) {
        let norm = level_norm(*db, floor_db, range);
        let x = plot.x + plot.w * norm;
        painter.stroke_line(
            PlotPoint { x, y: plot.y },
            PlotPoint {
                x,
                y: plot.bottom(),
            },
            1.0,
            frame.palette.grid,
        );
        painter.draw_text(
            PlotPoint {
                x,
                y: plot.bottom() + 1.0,
            },
            &format!("{db:.0}"),
            metrics::FONT_SIZE_2XS,
            frame.palette.label,
            PlotTextAlign::Center,
        );
    }
    painter.stroke_line(
        PlotPoint {
            x: plot.right(),
            y: plot.y,
        },
        PlotPoint {
            x: plot.right(),
            y: plot.bottom(),
        },
        1.0,
        frame.palette.axis,
    );
}

fn draw_markers(
    painter: &mut PlotPainter<'_>,
    frame: &MeterFrame,
    channel: &PeakChannelState,
    lane: PlotRect,
    floor_db: f32,
    range: f32,
    horizontal: bool,
) {
    if frame.state.show_rms {
        let norm = level_norm(channel.rms_db, floor_db, range);
        stroke_at_norm(
            painter,
            lane,
            norm,
            RMS_THICKNESS,
            frame.palette.rms_marker,
            horizontal,
        );
    }
    if frame.state.peak_hold != PeakHoldMode::Off {
        let norm = level_norm(channel.hold_db, floor_db, range);
        stroke_at_norm(
            painter,
            lane,
            norm,
            HOLD_CAP_THICKNESS,
            frame.palette.peak_cap,
            horizontal,
        );
    }
}

fn stroke_at_norm(
    painter: &mut PlotPainter<'_>,
    lane: PlotRect,
    norm: f32,
    thickness: f32,
    color: Hsla,
    horizontal: bool,
) {
    let norm = norm.clamp(0.0, 1.0);
    if horizontal {
        let x = lane.x + lane.w * norm;
        painter.stroke_line(
            PlotPoint { x, y: lane.y },
            PlotPoint {
                x,
                y: lane.bottom(),
            },
            thickness,
            color,
        );
    } else {
        let y = lane.y + lane.h * (1.0 - norm);
        painter.stroke_line(
            PlotPoint { x: lane.x, y },
            PlotPoint { x: lane.right(), y },
            thickness,
            color,
        );
    }
}

fn paint_idle_hint(painter: &mut PlotPainter<'_>, frame: &MeterFrame, plot: PlotRect) {
    if frame.active || !frame.settled || frame.idle_text.is_empty() {
        return;
    }
    painter.draw_text(
        PlotPoint {
            x: plot.x + plot.w * 0.5,
            y: plot.y + plot.h * 0.5 - metrics::FONT_SIZE_XS.as_f32() * 0.5,
        },
        &frame.idle_text,
        metrics::FONT_SIZE_XS,
        frame.palette.label,
        PlotTextAlign::Center,
    );
}

fn draw_level(
    painter: &mut PlotPainter<'_>,
    lane: PlotRect,
    norm: f32,
    style: MeterBarStyle,
    palette: MeterPalette,
    horizontal: bool,
) {
    let norm = norm.clamp(0.0, 1.0);
    match style {
        MeterBarStyle::Smooth => {
            let mut from = 0.0;
            for (limit, color) in [
                (0.60_f32, palette.level_low),
                (0.85, palette.level_mid),
                (0.995, palette.level_warn),
                (1.0, palette.level_clip),
            ] {
                if norm <= from {
                    break;
                }
                let to = norm.min(limit);
                if to > from {
                    painter.fill_rect(norm_rect(lane, from, to, horizontal), color);
                }
                from = limit;
            }
        }
        MeterBarStyle::SegmentedLed => {
            let span = 1.0 / SEGMENT_COUNT as f32;
            for segment in 0..SEGMENT_COUNT {
                let low = segment as f32 * span;
                let high = low + span;
                let active = norm >= high - span * 0.5;
                let color = if active {
                    zone_color(palette, high)
                } else {
                    palette.track
                };
                painter.fill_rect(segment_rect(lane, low, high, horizontal), color);
            }
        }
    }
}

fn zone_color(palette: MeterPalette, norm: f32) -> Hsla {
    if norm >= 0.995 {
        palette.level_clip
    } else if norm >= 0.85 {
        palette.level_warn
    } else if norm >= 0.60 {
        palette.level_mid
    } else {
        palette.level_low
    }
}

fn norm_rect(lane: PlotRect, from: f32, to: f32, horizontal: bool) -> PlotRect {
    let (from, to) = (from.min(to), from.max(to));
    if horizontal {
        PlotRect {
            x: lane.x + lane.w * from,
            y: lane.y,
            w: lane.w * (to - from),
            h: lane.h,
        }
    } else {
        PlotRect {
            x: lane.x,
            y: lane.y + lane.h * (1.0 - to),
            w: lane.w,
            h: lane.h * (to - from),
        }
    }
}

fn segment_rect(lane: PlotRect, from: f32, to: f32, horizontal: bool) -> PlotRect {
    let mut rect = norm_rect(lane, from, to, horizontal);
    let inset = if horizontal {
        rect.w * (1.0 - SEGMENT_FILL_RATIO) * 0.5
    } else {
        rect.h * (1.0 - SEGMENT_FILL_RATIO) * 0.5
    };
    if horizontal {
        rect.x += inset;
        rect.w = (rect.w - inset * 2.0).max(0.0);
    } else {
        rect.y += inset;
        rect.h = (rect.h - inset * 2.0).max(0.0);
    }
    rect
}

fn level_norm(db: f32, floor_db: f32, range: f32) -> f32 {
    if !db.is_finite() || range <= 0.0 {
        return 0.0;
    }
    ((db - floor_db) / range).clamp(0.0, 1.0)
}

fn tick_values(range_db: i32) -> &'static [f32] {
    match range_db {
        48 => &TICKS_48,
        72 => &TICKS_72,
        90 => &TICKS_90,
        _ => &TICKS_60,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn responsive_bar_layout_never_overflows_narrow_panes() {
        for avail in [16.0_f32, 32.0, 64.0, 128.0, 240.0] {
            for count in 1..=8 {
                let (start, bar, gap) = compute_bar_layout(avail, count);
                let total = start + count as f32 * bar + count.saturating_sub(1) as f32 * gap;
                assert!(
                    total <= avail + 0.5,
                    "avail={avail} count={count} start={start} bar={bar} gap={gap} total={total}"
                );
            }
        }
    }

    #[test]
    fn responsive_bar_layout_keeps_minimums_when_there_is_room() {
        for count in 1..=8 {
            let (start, bar, gap) = compute_bar_layout(128.0, count);
            assert!(bar >= MIN_BAR_THICKNESS, "count={count} bar={bar}");
            if count > 1 {
                assert!(gap >= MIN_BAR_GAP, "count={count} gap={gap}");
            }
            let total = start + count as f32 * bar + count.saturating_sub(1) as f32 * gap;
            assert!(total <= 128.5);
        }
    }

    #[test]
    fn six_channel_layout_stays_inside_a_128px_pane() {
        let (start, bar, gap) = compute_bar_layout(128.0, 6);
        assert!(bar >= MIN_BAR_THICKNESS);
        assert!(gap >= MIN_BAR_GAP);
        assert!(start + 6.0 * bar + 5.0 * gap <= 128.5);
    }
}
