//! Row drag-and-drop: drop-slot hit testing, edge auto-scroll, and drops.

use super::*;

/// Distance from the table's top/bottom edge inside which a row drag auto-scrolls.
const AUTOSCROLL_ZONE: gpui_kit::Pixels = px(36.);

/// Where the dragged rows sit in the table, computed once per drag and page so each drop-slot
/// change is O(1) instead of an O(N) scan plus a set build.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum DragBlock {
    /// None of the dragged ids is on the page.
    Absent,
    /// The dragged rows are `len` consecutive rows from `first`.
    Contiguous { first: usize, len: usize },
    /// The dragged rows are not consecutive: every slot moves something.
    Scattered,
}

impl DragBlock {
    pub(super) fn of(order: &[i64], dragged: &[i64]) -> Self {
        if dragged.is_empty() || order.is_empty() {
            return Self::Absent;
        }
        let mut set = crate::state::i64_set_with_capacity(dragged.len());
        set.extend(dragged.iter().copied());
        let mut first = None;
        let mut last = 0;
        let mut len = 0;
        for (index, id) in order.iter().enumerate() {
            if set.contains(id) {
                first.get_or_insert(index);
                last = index;
                len += 1;
            }
        }
        match first {
            None => Self::Absent,
            Some(first) if last - first + 1 == len => Self::Contiguous { first, len },
            Some(_) => Self::Scattered,
        }
    }

    /// `insertion_would_change(order, dragged, slot)` for the order this block was built from.
    pub(super) fn would_change(self, slot: usize, order_len: usize) -> bool {
        match self {
            Self::Absent => false,
            Self::Scattered => true,
            Self::Contiguous { first, len } => {
                let slot = slot.min(order_len);
                slot < first || slot > first + len
            }
        }
    }
}

impl TrackTableView {
    pub(super) fn clear_row_drag(&mut self) -> bool {
        self.drag_pointer = None;
        self.drag_ids = Arc::from([]);
        self.drag_block = None;
        self.drop_slot.take().is_some()
    }

    /// The drag's [`DragBlock`] for the current page, rebuilt only when the drag or the page
    /// changes.
    pub(super) fn drag_block(&mut self, cx: &gpui_kit::App) -> DragBlock {
        let state = self.state.read(cx);
        let revision = state.tracks_revision();
        if let Some((ids, cached_revision, block)) = &self.drag_block
            && Arc::ptr_eq(ids, &self.drag_ids)
            && *cached_revision == revision
        {
            return *block;
        }
        let block = DragBlock::of(state.track_row_ids(), &self.drag_ids);
        self.drag_block = Some((Arc::clone(&self.drag_ids), revision, block));
        block
    }

    fn slot_at(&self, y: Pixels, row_count: usize) -> usize {
        let scroll = &self.scroll_handle.0.borrow().base_handle;
        let y_in_content = y - scroll.bounds().top() - scroll.offset().y;
        ((y_in_content.as_f32() / TRACK_ROW_HEIGHT as f32).round() as usize).min(row_count)
    }

    pub(super) fn update_row_drag(&mut self, position: Point<Pixels>, cx: &mut Context<Self>) {
        self.drag_pointer = Some(position);
        let count = self.state.read(cx).tracks_page().rows.len();
        let next = Some(self.slot_at(position.y, count));
        if self.drop_slot != next {
            self.drop_slot = next;
            cx.notify();
        }
    }

    pub(super) fn schedule_drag_scroll(&mut self, window: &Window, cx: &mut Context<Self>) {
        if self.drag_frame_pending {
            return;
        }
        self.drag_frame_pending = true;
        let table = cx.entity().downgrade();
        window.on_next_frame(move |window, cx| {
            let _ = table.update(cx, |this, cx| {
                this.drag_frame_pending = false;
                let Some(pointer) = this.drag_pointer.filter(|_| cx.has_active_drag()) else {
                    if this.clear_row_drag() {
                        cx.notify();
                    }
                    return;
                };
                let scroll = this.scroll_handle.0.borrow().base_handle.clone();
                let bounds = scroll.bounds();
                let zone = AUTOSCROLL_ZONE.min(bounds.size.height / 3.);
                if zone <= px(0.) {
                    return;
                }
                let top = ((bounds.top() + zone - pointer.y) / zone).clamp(0., 1.);
                let bottom = ((pointer.y - (bounds.bottom() - zone)) / zone).clamp(0., 1.);
                let mut offset = scroll.offset();
                let next =
                    (offset.y + px(18. * (top - bottom))).clamp(-scroll.max_offset().y, px(0.));
                if next != offset.y {
                    offset.y = next;
                    scroll.set_offset(offset);
                    cx.notify();
                    this.schedule_drag_scroll(window, cx);
                }
                this.update_row_drag(pointer, cx);
            });
        });
    }

    pub(super) fn drop_tracks(
        &mut self,
        payload: &TrackDragPayload,
        y: Pixels,
        cx: &mut Context<Self>,
    ) {
        self.clear_row_drag();
        cx.notify();
        let active = self.state.read(cx).active_worklist_id();
        if payload.from_worklist_id != active {
            return;
        }
        let Some(worklist_id) = active else {
            return;
        };
        let visible = self.row_ids(cx);
        let slot = self.slot_at(y, visible.len());
        let next_visible = insertion_reorder(&visible, &payload.track_ids, slot);
        if next_visible.as_slice() == visible.as_ref() {
            return;
        }
        self.commit_visible_order(
            worklist_id,
            &visible,
            next_visible,
            Some("library.table.reordered"),
            cx,
        );
    }
}

pub(super) fn drop_line(slot: Option<usize>, index: usize, row_count: usize) -> Option<bool> {
    let slot = slot?;
    if slot == index {
        Some(true)
    } else if slot == row_count && slot == index + 1 {
        Some(false)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::super::formatting::insertion_would_change;
    use super::DragBlock;

    #[test]
    fn drag_block_matches_insertion_would_change_exhaustively() {
        let order = [10_i64, 11, 12, 13, 14];
        for mask in 0_u32..(1 << order.len()) {
            let mut dragged = order
                .iter()
                .enumerate()
                .filter(|(index, _)| mask & (1 << index) != 0)
                .map(|(_, id)| *id)
                .collect::<Vec<_>>();
            dragged.push(99);
            let block = DragBlock::of(&order, &dragged);
            for slot in 0..=order.len() + 1 {
                assert_eq!(
                    block.would_change(slot, order.len()),
                    insertion_would_change(&order, &dragged, slot),
                    "mask {mask:b} slot {slot}"
                );
            }
        }
    }
}
