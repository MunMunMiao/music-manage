//! Cached resolved column widths for [`super::TrackTableView`].

use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

use mm_core::ColumnId;

use super::formatting::resolved_widths;

#[derive(Clone, Debug, PartialEq, Eq)]
struct WidthCacheKey {
    viewport_width_bits: u32,
    available_width_bits: u32,
    rtl: bool,
    auto: bool,
    column_order: Vec<ColumnId>,
    column_weights: BTreeMap<String, i64>,
    column_widths: BTreeMap<String, i64>,
    live_auto_weight: Option<(ColumnId, u64)>,
}

/// Caches resolved column widths across frames so scrolling, playback ticks,
/// and manual pointer drags never recompute column layout unnecessarily.
#[derive(Default)]
pub(super) struct CachedResolvedWidths {
    key: Option<WidthCacheKey>,
    settings_weights: HashMap<ColumnId, f64>,
    widths: Arc<[(ColumnId, f32)]>,
    columns_width: f32,
    #[cfg(test)]
    recompute_count: usize,
}

impl CachedResolvedWidths {
    #[expect(
        clippy::too_many_arguments,
        reason = "every argument is part of the cache key this method compares"
    )]
    pub(super) fn resolve(
        &mut self,
        viewport_width: f32,
        available_width: f32,
        rtl: bool,
        auto: bool,
        column_order: &[ColumnId],
        settings_weights: &BTreeMap<String, i64>,
        settings_widths: &BTreeMap<String, i64>,
        live_auto_weight: Option<(ColumnId, f64)>,
    ) -> (Arc<[(ColumnId, f32)]>, f32) {
        let viewport_width_bits = viewport_width.to_bits();
        let available_width_bits = if auto { available_width.to_bits() } else { 0 };
        let live_auto_key = if auto {
            live_auto_weight.map(|(col, weight)| (col, weight.to_bits()))
        } else {
            None
        };

        let cache_hit = self.key.as_ref().is_some_and(|key| {
            key.viewport_width_bits == viewport_width_bits
                && key.available_width_bits == available_width_bits
                && key.rtl == rtl
                && key.auto == auto
                && key.column_order.as_slice() == column_order
                && (!auto || key.column_weights == *settings_weights)
                && (auto || key.column_widths == *settings_widths)
                && key.live_auto_weight == live_auto_key
        });
        if cache_hit {
            return (Arc::clone(&self.widths), self.columns_width);
        }

        let next_weights = if auto {
            if self
                .key
                .as_ref()
                .is_none_or(|key| !key.auto || key.column_weights != *settings_weights)
            {
                self.settings_weights = weights_from_settings(settings_weights);
            }
            if let Some((col, weight)) = live_auto_weight {
                let mut effective = self.settings_weights.clone();
                effective.insert(col, weight);
                Some(effective)
            } else {
                None
            }
        } else {
            self.settings_weights.clear();
            None
        };

        let weights_ref = next_weights.as_ref().unwrap_or(&self.settings_weights);
        let widths = resolved_widths(
            column_order,
            auto,
            available_width,
            weights_ref,
            settings_widths,
        );
        let columns_width = widths.iter().map(|(_, width)| *width).sum::<f32>();
        self.widths = Arc::from(widths);
        self.columns_width = columns_width;
        self.key = Some(WidthCacheKey {
            viewport_width_bits,
            available_width_bits,
            rtl,
            auto,
            column_order: column_order.to_vec(),
            column_weights: if auto {
                settings_weights.clone()
            } else {
                BTreeMap::new()
            },
            column_widths: if auto {
                BTreeMap::new()
            } else {
                settings_widths.clone()
            },
            live_auto_weight: live_auto_key,
        });
        #[cfg(test)]
        {
            self.recompute_count += 1;
        }
        (Arc::clone(&self.widths), self.columns_width)
    }

    #[cfg(test)]
    pub(super) fn recompute_count(&self) -> usize {
        self.recompute_count
    }
}

fn weights_from_settings(stored: &BTreeMap<String, i64>) -> HashMap<ColumnId, f64> {
    let mut weights = HashMap::with_capacity(stored.len());
    for (key, weight) in stored {
        if let Some(column) = ColumnId::ALL
            .into_iter()
            .find(|column| column.as_str() == key)
        {
            weights.insert(column, *weight as f64);
        }
    }
    weights
}
