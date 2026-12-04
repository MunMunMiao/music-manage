//! Column order, header sort commands, auto-fit/sizing, and column resize/reorder pointer handling.

use super::*;

impl TrackTableView {
    pub(super) fn sync_column_order(&mut self, visible: &[ColumnId]) {
        if visible.is_empty() {
            if self.column_order.as_slice() != mm_core::CORE_COLUMN_IDS {
                self.column_order = mm_core::CORE_COLUMN_IDS.to_vec();
            }
        } else if self.column_order.as_slice() != visible {
            self.column_order.clear();
            self.column_order.extend_from_slice(visible);
        }
    }

    pub(super) fn sort_by_click(
        &mut self,
        column: ColumnId,
        modifiers: gpui_kit::Modifiers,
        cx: &mut Context<Self>,
    ) {
        let Some(field) = mm_core::column_meta(column).sort_field else {
            return;
        };
        let query = self.state.read(cx).query().clone();
        let has_secondary = query
            .then_by
            .as_ref()
            .is_some_and(|specs| !specs.is_empty());
        if modifiers.shift {
            let next = shift_sort(&query, field);
            self.state.update(cx, |state, cx| state.set_query(next, cx));
        } else if has_secondary {
            let next = plain_sort_replacing_secondary(&query, field);
            self.state.update(cx, |state, cx| state.set_query(next, cx));
        } else {
            self.state
                .update(cx, |state, cx| state.toggle_sort_field(field, cx));
        }
    }

    pub(super) fn apply_header_sort_command(
        &mut self,
        column: ColumnId,
        dir: Option<SortDir>,
        cx: &mut Context<Self>,
    ) {
        let field = mm_core::column_meta(column).sort_field;
        self.state.update(cx, |state, cx| {
            let mut query = state.query().clone();
            match (field, dir) {
                (Some(field), Some(dir)) => {
                    query.sort = Some(SortSpec { field, dir });
                    query.then_by = None;
                    state.set_query(query, cx);
                }
                (_, None) => {
                    query.sort = Some(SortSpec {
                        field: SortField::WorklistPosition,
                        dir: SortDir::Asc,
                    });
                    query.then_by = None;
                    state.set_query(query, cx);
                }
                (None, Some(_)) => {}
            }
        });
        self.close_menus(cx);
    }

    /// Sorts the selected rows by `column` among the slots they occupy and commits the result
    /// as a visible reorder. Each row is keyed once; selections of
    /// [`BACKGROUND_SORT_MIN`] rows or more are keyed and sorted on the background executor.
    pub(super) fn selection_sort(
        &mut self,
        column: ColumnId,
        dir: SortDir,
        cx: &mut Context<Self>,
    ) {
        self.close_menus(cx);
        let (locale, worklist_id) = {
            let state = self.state.read(cx);
            let Some(worklist_id) = state.active_worklist_id() else {
                return;
            };
            (state.locale(), worklist_id)
        };
        let selected_set = {
            let selection = self.selection_slice.read(cx);
            if selection.selected_track_ids().len() < 2 {
                return;
            }
            Arc::clone(selection.selected_track_id_set())
        };
        let visible = self.row_ids(cx);
        let selected = self
            .state
            .read(cx)
            .tracks_page()
            .rows
            .iter()
            .enumerate()
            .filter(|(_, row)| selected_set.contains(&row.id))
            .map(|(index, row)| (index, SortInput::of(row, column, locale)))
            .collect::<Vec<_>>();
        if selected.len() < BACKGROUND_SORT_MIN {
            let next_visible = sort_selection(&visible, selected, dir);
            self.commit_visible_order(worklist_id, &visible, next_visible, None, cx);
            return;
        }
        let shown = Arc::clone(&visible);
        let sorted = cx.background_spawn(async move { sort_selection(&shown, selected, dir) });
        cx.spawn(async move |this, cx| {
            let next_visible = sorted.await;
            let _ = this.update(cx, |table, cx| {
                table.commit_visible_order(worklist_id, &visible, next_visible, None, cx);
            });
        })
        .detach();
    }

    pub(super) fn auto_fit_column(
        &mut self,
        column: ColumnId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let locale = self.state.read(cx).locale();
        // `measure_column_auto_fit_width` reads at most 500 values; format only those.
        let values = self
            .state
            .read(cx)
            .tracks_page()
            .rows
            .iter()
            .take(500)
            .map(|row| cell_text(row, column, locale))
            .collect::<Vec<_>>();
        let value_refs = values.iter().map(String::as_str).collect::<Vec<_>>();
        let header = mm_i18n::column_label(locale, column);
        let meta = mm_core::column_meta(column);
        let text_system = window.text_system().clone();
        let base_font = window.text_style().font();
        let measured = mm_core::measure_column_auto_fit_width(
            header,
            &value_refs,
            None,
            |text, size, weight| {
                if text.is_empty() {
                    return 0.0;
                }
                let sanitized = text.replace('\n', " ");
                let mut font = base_font.clone();
                font.weight = gpui_kit::FontWeight(f32::from(weight));
                let run = gpui_kit::TextRun {
                    len: sanitized.len(),
                    font,
                    ..Default::default()
                };
                text_system
                    .shape_line(SharedString::from(sanitized), px(size), &[run], None)
                    .width
                    .as_f32()
            },
        );
        let width = measured.max(meta.min_width as f32).round() as i64;
        self.state.update(cx, |state, cx| {
            let mut library = state.settings().library.clone();
            library.auto_size_columns = false;
            library
                .column_widths
                .insert(column.as_str().to_owned(), width);
            state.patch_settings(
                mm_core::SettingsPatch {
                    library: Some(Some(library)),
                    ..Default::default()
                },
                cx,
            );
        });
        self.resize = None;
        self.close_menus(cx);
    }

    pub(super) fn set_auto_size(&mut self, enabled: bool, cx: &mut Context<Self>) {
        self.state.update(cx, |state, cx| {
            if state.auto_size_columns() != enabled {
                let mut library = state.settings().library.clone();
                library.auto_size_columns = enabled;
                state.patch_settings(
                    mm_core::SettingsPatch {
                        library: Some(Some(library)),
                        ..Default::default()
                    },
                    cx,
                );
            }
        });
        cx.notify();
    }

    pub(super) fn reset_columns(&mut self, cx: &mut Context<Self>) {
        self.column_order = mm_core::CORE_COLUMN_IDS.to_vec();
        self.state.update(cx, |state, cx| state.reset_columns(cx));
        self.close_menus(cx);
    }

    pub(super) fn on_resize_move(&mut self, event: &MouseMoveEvent, cx: &mut Context<Self>) {
        let Some(resize) = self.resize else {
            return;
        };
        if event.pressed_button != Some(MouseButton::Left) {
            self.commit_resize(cx);
            cx.notify();
            return;
        }
        let delta = event.position.x.as_f32() - resize.start_x;
        let signed = if resize.rtl { -delta } else { delta };
        let width = clamp_column_width(resize.column, resize.start_width + signed);
        let next_weight = resize
            .auto
            .then(|| {
                (width != resize.start_width).then(|| (f64::from(width) / 10.0).round().max(2.0))
            })
            .flatten();
        if width == resize.live_width && next_weight == resize.live_weight {
            return;
        }
        if let Some(resize) = self.resize.as_mut() {
            resize.live_width = width;
            resize.live_weight = next_weight;
        }
        cx.notify();
    }

    fn commit_resize(&mut self, cx: &mut Context<Self>) {
        let Some(resize) = self.resize.take() else {
            return;
        };
        if resize.live_width == resize.start_width {
            return;
        }
        let width = resize.live_width.round() as i64;
        let weight = resize.live_weight.map(|value| value.round() as i64);
        self.state.update(cx, |state, cx| {
            if state.auto_size_columns() {
                if let Some(weight) = weight {
                    state.set_column_weight(resize.column, weight, cx);
                }
            } else {
                state.set_column_width(resize.column, width, cx);
            }
        });
    }

    pub(super) fn release_pointer_overlay(&mut self, cx: &mut Context<Self>) {
        let had_resize = self.resize.is_some();
        if had_resize {
            self.commit_resize(cx);
        }
        let cleared_drop = !cx.has_active_drag() && self.clear_row_drag();
        if had_resize || cleared_drop {
            cx.notify();
        }
    }

    pub(super) fn column_at_x(&self, x: Pixels, rtl: bool) -> Option<ColumnId> {
        let bounds = self.h_scroll.bounds();
        let x = x.clamp(bounds.left(), bounds.right());
        let x = (x - bounds.left() - self.h_scroll.offset().x).as_f32();
        let mut logical_x = if rtl {
            let content = self.header_index_width
                + self
                    .header_widths
                    .iter()
                    .map(|(_, width)| width)
                    .sum::<f32>();
            content.max(bounds.size.width.as_f32()) - x
        } else {
            x
        } - self.header_index_width;
        self.header_widths
            .iter()
            .find_map(|&(column, width)| {
                let hit = logical_x < width;
                logical_x -= width;
                hit.then_some(column)
            })
            .or_else(|| self.header_widths.last().map(|(column, _)| *column))
    }

    pub(super) fn drop_column(&mut self, x: Pixels, cx: &mut Context<Self>) {
        let Some((from, _)) = self.column_drag.take() else {
            return;
        };
        if let Some(over) = self.column_at_x(x, self.state.read(cx).is_rtl())
            && from != over
        {
            self.column_order = formatting::reorder_columns(&self.column_order, from, over);
            let order = self.column_order.clone();
            self.state
                .update(cx, |state, cx| state.set_visible_columns(order, cx));
        }
        cx.notify();
    }
}
