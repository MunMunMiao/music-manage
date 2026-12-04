use gpui_kit::{Bounds, Pixels, Point};
use mm_core::DropEdge;
use mm_ui_kit::theme::metrics;

const MIN_EDGE_BAND: Pixels = metrics::SPACE_32;
const MAX_EDGE_BANDS: usize = 4;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum DropZone {
    Center,
    Edge(DropEdge),
    Strip { index: usize },
}

pub(crate) fn drop_zone(bounds: Bounds<Pixels>, point: Point<Pixels>, rtl: bool) -> DropZone {
    let max_edge_band = MIN_EDGE_BAND * MAX_EDGE_BANDS;
    let x_band = (bounds.size.width * 0.25).clamp(MIN_EDGE_BAND, max_edge_band);
    let y_band = (bounds.size.height * 0.25).clamp(MIN_EDGE_BAND, max_edge_band);
    [
        (DropEdge::Left, (point.x - bounds.left()) / x_band),
        (DropEdge::Right, (bounds.right() - point.x) / x_band),
        (DropEdge::Top, (point.y - bounds.top()) / y_band),
        (DropEdge::Bottom, (bounds.bottom() - point.y) / y_band),
    ]
    .into_iter()
    .filter(|(_, distance)| *distance < 1.)
    .min_by(|(_, a), (_, b)| a.total_cmp(b))
    .map_or(DropZone::Center, |(edge, _)| {
        DropZone::Edge(mirror_edge(edge, rtl))
    })
}

pub(super) fn mirror_edge(edge: DropEdge, rtl: bool) -> DropEdge {
    match (edge, rtl) {
        (DropEdge::Left, true) => DropEdge::Right,
        (DropEdge::Right, true) => DropEdge::Left,
        _ => edge,
    }
}
