//! Vector plotting foundation for real-time analyzers.
//!
//! [`PlotCanvas`] is the only place in the workspace that wraps `gpui_kit::canvas` for
//! custom drawing (guardrail Rule 5 lives here by exemption). Analyzer plugins paint
//! through [`PlotPainter`], which accepts design-token [`Hsla`] colours from
//! [`MeterPalette`](crate::theme::MeterPalette) and local `f32` geometry — never raw
//! colours or raw pixel literals (Rule 9).

use crate::theme::mono_font_family;
use gpui_kit::base::TestSupportExt;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, App, Bounds, ContentMask, ElementId, Hsla, InteractiveElement as _, IntoElement,
    MouseMoveEvent, ParentElement as _, PathBuilder, Pixels, Point, SharedString,
    StatefulInteractiveElement as _, Styled as _, TextRun, Window, canvas, div, fill,
    linear_color_stop, linear_gradient, point, px, size,
};
use std::cell::Cell;
use std::fmt;
use std::rc::Rc;

/// Circle approximation constant for four cubic Bézier quadrants.
const CIRCLE_KAPPA: f32 = 0.552_284_8;
/// A malformed dash pattern can never produce an unbounded number of path commands.
const MAX_DASH_SEGMENTS: usize = 4096;

/// A point in canvas-local logical pixels, measured from the canvas top-left.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PlotPoint {
    pub x: f32,
    pub y: f32,
}

/// A rectangle in canvas-local logical pixels, measured from the canvas top-left.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PlotRect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl PlotRect {
    pub fn right(self) -> f32 {
        self.x + self.w
    }

    pub fn bottom(self) -> f32 {
        self.y + self.h
    }
}

/// Horizontal anchor of [`PlotPainter::draw_text`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlotTextAlign {
    Left,
    Center,
    Right,
}

/// Drawing surface handed to a [`PlotCanvas`] paint callback during the paint phase.
pub struct PlotPainter<'a> {
    bounds: Bounds<Pixels>,
    window: &'a mut Window,
    cx: &'a mut App,
}

impl fmt::Debug for PlotPainter<'_> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("PlotPainter")
            .field("bounds", &self.bounds)
            .finish_non_exhaustive()
    }
}

impl PlotPainter<'_> {
    /// Canvas width and height in logical pixels.
    pub fn size(&self) -> (f32, f32) {
        (
            self.bounds.size.width.as_f32(),
            self.bounds.size.height.as_f32(),
        )
    }

    pub fn fill_rect(&mut self, rect: PlotRect, color: Hsla) {
        let bounds = self.rect_bounds(rect);
        if bounds.size.width <= px(0.) || bounds.size.height <= px(0.) {
            return;
        }
        self.window.paint_quad(fill(bounds, color));
    }

    /// Bottom-to-top two-stop gradient.
    pub fn fill_vertical_gradient(&mut self, rect: PlotRect, bottom: Hsla, top: Hsla) {
        let bounds = self.rect_bounds(rect);
        if bounds.size.width <= px(0.) || bounds.size.height <= px(0.) {
            return;
        }
        self.window.paint_quad(fill(
            bounds,
            linear_gradient(
                0.,
                linear_color_stop(bottom, 0.),
                linear_color_stop(top, 1.),
            ),
        ));
    }

    /// Left-to-right two-stop gradient.
    pub fn fill_horizontal_gradient(&mut self, rect: PlotRect, left: Hsla, right: Hsla) {
        let bounds = self.rect_bounds(rect);
        if bounds.size.width <= px(0.) || bounds.size.height <= px(0.) {
            return;
        }
        self.window.paint_quad(fill(
            bounds,
            linear_gradient(
                90.,
                linear_color_stop(left, 0.),
                linear_color_stop(right, 1.),
            ),
        ));
    }

    pub fn stroke_line(&mut self, a: PlotPoint, b: PlotPoint, width: f32, color: Hsla) {
        if !valid_width(width) {
            return;
        }
        let mut path = PathBuilder::stroke(px(width));
        path.move_to(self.local(a));
        path.line_to(self.local(b));
        self.paint_stroke(path, color);
    }

    pub fn stroke_dashed_line(
        &mut self,
        a: PlotPoint,
        b: PlotPoint,
        width: f32,
        dash: f32,
        gap: f32,
        color: Hsla,
    ) {
        if !valid_width(width) {
            return;
        }
        let mut path = PathBuilder::stroke(px(width));
        let mut any = false;
        for_each_dash_segment(a, b, dash, gap, |start, end| {
            path.move_to(self.local(start));
            path.line_to(self.local(end));
            any = true;
        });
        if any {
            self.paint_stroke(path, color);
        }
    }

    pub fn stroke_polyline(&mut self, points: &[PlotPoint], width: f32, color: Hsla) {
        if !valid_width(width) || points.len() < 2 {
            return;
        }
        let mut path = PathBuilder::stroke(px(width));
        path.move_to(self.local(points[0]));
        for point in &points[1..] {
            path.line_to(self.local(*point));
        }
        self.paint_stroke(path, color);
    }

    pub fn fill_polygon(&mut self, points: &[PlotPoint], color: Hsla) {
        if points.len() < 3 {
            return;
        }
        let mut path = PathBuilder::fill();
        path.move_to(self.local(points[0]));
        for point in &points[1..] {
            path.line_to(self.local(*point));
        }
        path.close();
        if let Ok(path) = path.build() {
            self.window.paint_path(path, color);
        }
    }

    pub fn stroke_circle(&mut self, center: PlotPoint, radius: f32, width: f32, color: Hsla) {
        if !valid_width(width) || !radius.is_finite() || radius <= 0.0 {
            return;
        }
        let k = radius * CIRCLE_KAPPA;
        let origin = self.local(center);
        let r = px(radius);
        let k = px(k);
        let mut path = PathBuilder::stroke(px(width));
        path.move_to(point(origin.x + r, origin.y));
        path.cubic_bezier_to(
            point(origin.x, origin.y + r),
            point(origin.x + r, origin.y + k),
            point(origin.x + k, origin.y + r),
        );
        path.cubic_bezier_to(
            point(origin.x - r, origin.y),
            point(origin.x - k, origin.y + r),
            point(origin.x - r, origin.y + k),
        );
        path.cubic_bezier_to(
            point(origin.x, origin.y - r),
            point(origin.x - r, origin.y - k),
            point(origin.x - k, origin.y - r),
        );
        path.cubic_bezier_to(
            point(origin.x + r, origin.y),
            point(origin.x + k, origin.y - r),
            point(origin.x + r, origin.y - k),
        );
        path.close();
        self.paint_stroke(path, color);
    }

    /// Shape and paint one monospace line clipped to the canvas bounds.
    pub fn draw_text(
        &mut self,
        pos: PlotPoint,
        text: &str,
        font_size: Pixels,
        color: Hsla,
        align: PlotTextAlign,
    ) {
        if text.is_empty() || font_size <= px(0.) {
            return;
        }
        let text = text.replace('\n', " ");
        let mut font = self.window.text_style().font();
        font.family = mono_font_family(self.cx);
        let run = TextRun {
            len: text.len(),
            font,
            color,
            ..Default::default()
        };
        let line =
            self.window
                .text_system()
                .shape_line(SharedString::from(text), font_size, &[run], None);
        let width = line.width().as_f32();
        let x = match align {
            PlotTextAlign::Left => pos.x,
            PlotTextAlign::Center => pos.x - width * 0.5,
            PlotTextAlign::Right => pos.x - width,
        };
        let origin = self.local(PlotPoint { x, y: pos.y });
        let _ = line.paint(
            origin,
            font_size,
            gpui_kit::TextAlign::Left,
            None,
            self.window,
            self.cx,
        );
    }

    fn rect_bounds(&self, rect: PlotRect) -> Bounds<Pixels> {
        Bounds::new(
            self.local(PlotPoint {
                x: rect.x,
                y: rect.y,
            }),
            size(px(rect.w.max(0.)), px(rect.h.max(0.))),
        )
    }

    fn local(&self, p: PlotPoint) -> Point<Pixels> {
        point(
            self.bounds.origin.x + px(p.x),
            self.bounds.origin.y + px(p.y),
        )
    }

    fn paint_stroke(&mut self, path: PathBuilder, color: Hsla) {
        if let Ok(path) = path.build() {
            self.window.paint_path(path, color);
        }
    }
}

/// Clamp the painter's coordinate space to non-negative finite values.
fn valid_width(width: f32) -> bool {
    width.is_finite() && width > 0.0
}

/// Visit every dash segment of `a..b`; a degenerate pattern emits one solid segment.
fn for_each_dash_segment(
    a: PlotPoint,
    b: PlotPoint,
    dash: f32,
    gap: f32,
    mut visit: impl FnMut(PlotPoint, PlotPoint),
) {
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    let length = dx.hypot(dy);
    if !length.is_finite() || length <= 0.0 {
        return;
    }
    let step = dash + gap;
    if !dash.is_finite()
        || dash <= 0.0
        || gap.is_nan()
        || gap < 0.0
        || !step.is_finite()
        || step <= 0.0
    {
        visit(a, b);
        return;
    }
    let unit = (dx / length, dy / length);
    let mut start = 0.0_f32;
    let mut emitted = 0;
    while start < length && emitted < MAX_DASH_SEGMENTS {
        let end = (start + dash).min(length);
        let at = |distance: f32| PlotPoint {
            x: a.x + unit.0 * distance,
            y: a.y + unit.1 * distance,
        };
        visit(at(start), at(end));
        emitted += 1;
        start += step;
    }
}

type PlotPaintFn = Rc<dyn Fn(&mut PlotPainter<'_>)>;
type PlotClickHandler = Rc<dyn Fn(&mut Window, &mut App)>;
type PlotHoverHandler = Rc<dyn Fn(Option<PlotPoint>, &mut Window, &mut App)>;

/// Builder for an interactive, clipped vector plot.
pub struct PlotCanvas {
    id: ElementId,
    paint: PlotPaintFn,
    bg: Option<Hsla>,
    a11y_label: Option<SharedString>,
    on_click: Option<PlotClickHandler>,
    on_hover: Option<PlotHoverHandler>,
}

impl fmt::Debug for PlotCanvas {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("PlotCanvas")
            .field("id", &self.id)
            .finish_non_exhaustive()
    }
}

impl PlotCanvas {
    pub fn new(id: impl Into<ElementId>, paint: impl Fn(&mut PlotPainter<'_>) + 'static) -> Self {
        Self {
            id: id.into(),
            paint: Rc::new(paint),
            bg: None,
            a11y_label: None,
            on_click: None,
            on_hover: None,
        }
    }

    pub fn bg(mut self, color: Hsla) -> Self {
        self.bg = Some(color);
        self
    }

    pub fn a11y_label(mut self, label: impl Into<SharedString>) -> Self {
        self.a11y_label = Some(label.into());
        self
    }

    pub fn on_click(mut self, handler: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_click = Some(Rc::new(handler));
        self
    }

    /// `Some(local_point)` on each move inside the canvas, `None` when hover ends.
    pub fn on_hover(
        mut self,
        handler: impl Fn(Option<PlotPoint>, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_hover = Some(Rc::new(handler));
        self
    }
}

impl IntoElement for PlotCanvas {
    type Element = AnyElement;

    fn into_element(self) -> Self::Element {
        let Self {
            id,
            paint,
            bg,
            a11y_label,
            on_click,
            on_hover,
        } = self;
        let measured: Rc<Cell<Bounds<Pixels>>> = Rc::new(Cell::new(Bounds::default()));
        let prepaint_cell = Rc::clone(&measured);
        let mut element = div()
            .id(id)
            .test_support()
            .relative()
            .size_full()
            .when_some(a11y_label, |this, label| this.aria_label(label))
            .child(
                canvas(
                    move |bounds, _, _| prepaint_cell.set(bounds),
                    move |bounds, _, window, cx| {
                        window.with_content_mask(Some(ContentMask { bounds }), |window| {
                            if let Some(color) = bg {
                                window.paint_quad(fill(bounds, color));
                            }
                            let mut painter = PlotPainter { bounds, window, cx };
                            paint(&mut painter);
                        });
                    },
                )
                .absolute()
                .inset_0(),
            );
        if let Some(handler) = on_click {
            element = element.on_click(move |_, window, cx| handler(window, cx));
        }
        if let Some(handler) = on_hover {
            let move_handler = Rc::clone(&handler);
            let cell = Rc::clone(&measured);
            element = element.on_mouse_move(move |event: &MouseMoveEvent, window, cx| {
                let bounds = cell.get();
                let x = (event.position.x - bounds.origin.x)
                    .as_f32()
                    .clamp(0., bounds.size.width.as_f32());
                let y = (event.position.y - bounds.origin.y)
                    .as_f32()
                    .clamp(0., bounds.size.height.as_f32());
                move_handler(Some(PlotPoint { x, y }), window, cx);
            });
            let exit_handler = Rc::clone(&handler);
            element = element.on_hover(move |hovered: &bool, window, cx| {
                if !hovered {
                    exit_handler(None, window, cx);
                }
            });
        }
        element.into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::MonoTheme;
    use mm_core::{MeterPaletteChoice, ThemeTokens};

    fn segments(a: PlotPoint, b: PlotPoint, dash: f32, gap: f32) -> Vec<(PlotPoint, PlotPoint)> {
        let mut out = Vec::new();
        for_each_dash_segment(a, b, dash, gap, |start, end| out.push((start, end)));
        out
    }

    #[test]
    fn dashed_line_splits_into_uniform_segments() {
        let out = segments(
            PlotPoint { x: 0., y: 0. },
            PlotPoint { x: 100., y: 0. },
            10.,
            10.,
        );
        assert_eq!(out.len(), 5);
        assert_eq!(out[0].0, PlotPoint { x: 0., y: 0. });
        assert_eq!(out[0].1, PlotPoint { x: 10., y: 0. });
        assert_eq!(out[4].0, PlotPoint { x: 80., y: 0. });
        assert_eq!(out[4].1, PlotPoint { x: 90., y: 0. });
        // A dash that runs past the line end is clipped to it.
        let clipped = segments(
            PlotPoint { x: 0., y: 0. },
            PlotPoint { x: 25., y: 0. },
            10.,
            10.,
        );
        assert_eq!(
            clipped.last().copied(),
            Some((PlotPoint { x: 20., y: 0. }, PlotPoint { x: 25., y: 0. }))
        );
    }

    #[test]
    fn degenerate_dash_pattern_emits_one_segment_and_zero_length_emits_none() {
        assert_eq!(
            segments(
                PlotPoint { x: 0., y: 0. },
                PlotPoint { x: 30., y: 40. },
                0.,
                5.
            )
            .len(),
            1
        );
        assert!(
            segments(
                PlotPoint { x: 5., y: 5. },
                PlotPoint { x: 5., y: 5. },
                2.,
                2.
            )
            .is_empty()
        );
    }

    #[test]
    fn plot_rect_reports_far_edges() {
        let rect = PlotRect {
            x: 10.,
            y: 20.,
            w: 30.,
            h: 40.,
        };
        assert_eq!(rect.right(), 40.);
        assert_eq!(rect.bottom(), 60.);
    }

    #[test]
    fn meter_palette_projection_follows_choice_and_theme() {
        let light = MonoTheme::from_tokens(ThemeTokens::light(), false);
        let dark = MonoTheme::from_tokens(ThemeTokens::dark(), true);
        let light_mono = light.meter_palette(MeterPaletteChoice::Monochrome);
        assert_eq!(
            light_mono.bg,
            crate::theme::rgba_to_hsla(ThemeTokens::light().meter_mono.bg)
        );
        assert_ne!(
            light.meter_palette(MeterPaletteChoice::Monochrome).bg,
            dark.meter_palette(MeterPaletteChoice::Monochrome).bg
        );
        assert_eq!(
            light.meter_palette(MeterPaletteChoice::DarkScope),
            dark.meter_palette(MeterPaletteChoice::DarkScope)
        );
        assert_eq!(
            light
                .meter_palette(MeterPaletteChoice::Classic)
                .series
                .len(),
            6
        );
    }
}
