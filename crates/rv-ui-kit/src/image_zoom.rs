//! Image sizing and zoom geometry shared by the lightbox and cover viewer.

pub const MIN_ZOOM: f32 = 0.25;
pub const MAX_ZOOM: f32 = 8.0;
pub const DOUBLE_CLICK_ZOOM: f32 = 2.2;

/// Fit inside 90% width / 78% height, upscaling at most 2.5x, then apply `zoom`.
pub fn fitted_image_box(
    image_w: f32,
    image_h: f32,
    viewport_w: f32,
    viewport_h: f32,
    zoom: f32,
) -> (f32, f32) {
    let max_w = (viewport_w * 0.90).max(1.0);
    let max_h = (viewport_h * 0.78).max(1.0);
    let image_w = image_w.max(1.0);
    let image_h = image_h.max(1.0);
    let fit = (max_w / image_w).min(max_h / image_h).min(2.5);
    let zoom = zoom.clamp(MIN_ZOOM, MAX_ZOOM);
    (image_w * fit * zoom, image_h * fit * zoom)
}

/// Cursor-anchored zoom. Point gestures always clear pan at 1:1 or below;
/// factor zooms clear it only on zoom-out, even when clamped at MIN_ZOOM.
#[expect(
    clippy::too_many_arguments,
    reason = "pure geometry over scalar zoom, pan, cursor and centre coordinates, tested directly"
)]
pub fn anchor_zoom(
    scale: f32,
    pan_x: f32,
    pan_y: f32,
    target: f32,
    cursor_x: f32,
    cursor_y: f32,
    center_x: f32,
    center_y: f32,
    reset_any_subunit: bool,
) -> (f32, f32, f32) {
    let next = target.clamp(MIN_ZOOM, MAX_ZOOM);
    if next <= 1.001 && (reset_any_subunit || target < scale) {
        return (next, 0.0, 0.0);
    }
    let current = if scale <= f32::EPSILON { 1.0 } else { scale };
    let dx = cursor_x - center_x;
    let dy = cursor_y - center_y;
    let ratio = next / current;
    (next, dx - (dx - pan_x) * ratio, dy - (dy - pan_y) * ratio)
}

/// Wheel zoom factor. Ctrl-wheel uses an exponential step; other wheels step by 1.12.
pub fn wheel_zoom_factor(delta_y: f32, modified: bool) -> f32 {
    if delta_y.abs() < f32::EPSILON {
        return 1.0;
    }
    if modified {
        (-delta_y * 0.01).exp()
    } else if delta_y < 0.0 {
        1.12
    } else {
        1.0 / 1.12
    }
}
