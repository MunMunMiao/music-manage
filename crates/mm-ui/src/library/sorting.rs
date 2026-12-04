//! Selection sort with cached collation keys, and type-to-find over cached lowercase titles.

use std::cmp::Ordering;
use std::sync::Arc;

use mm_core::{ColumnId, SortDir, TrackRow, is_ecmascript_whitespace};
use mm_i18n::Locale;

use super::formatting::{cell_text, collation_key, compare_collated};

/// Selections at least this large are keyed and sorted on the background executor.
pub(super) const BACKGROUND_SORT_MIN: usize = 2_000;

/// A row's value for a column, read on the GPUI thread. Turning text into its collation key
/// (lowercasing, accent folding, regex passes) happens in [`SortInput::into_key`], once per
/// row, wherever the sort runs.
pub(super) enum SortInput {
    Number(i64),
    Text(String),
}

impl SortInput {
    pub(super) fn of(row: &TrackRow, column: ColumnId, locale: Locale) -> Self {
        let number = match column {
            ColumnId::Duration => Some(row.duration_ms),
            ColumnId::Year => Some(row.year.unwrap_or(0)),
            ColumnId::TrackNo => Some(row.track_no.unwrap_or(0)),
            ColumnId::DiscNo => Some(row.disc_no.unwrap_or(0)),
            ColumnId::Bitrate => Some(row.bitrate.unwrap_or(0)),
            ColumnId::Size => Some(row.size_bytes),
            _ => None,
        };
        number.map_or_else(|| Self::Text(cell_text(row, column, locale)), Self::Number)
    }

    fn into_key(self) -> SortKey {
        match self {
            Self::Number(value) => SortKey::Number(value),
            Self::Text(text) => SortKey::Text(collation_key(&text)),
        }
    }
}

/// A cached sort key; text keys compare with the table's collation rules.
enum SortKey {
    Number(i64),
    Text(String),
}

impl SortKey {
    fn compare(&self, other: &Self) -> Ordering {
        match (self, other) {
            (Self::Number(left), Self::Number(right)) => left.cmp(right),
            (Self::Text(left), Self::Text(right)) => compare_collated(left, right),
            (Self::Number(_), Self::Text(_)) => Ordering::Less,
            (Self::Text(_), Self::Number(_)) => Ordering::Greater,
        }
    }
}

/// Sorts the selected rows among the slots they occupy in `visible` and returns the new
/// visible order. `selected` holds `(row index, input)` in row order. Each row is keyed once
/// and the sort is stable, so ties keep their displayed order (descending included).
pub(super) fn sort_selection(
    visible: &[i64],
    selected: Vec<(usize, SortInput)>,
    dir: SortDir,
) -> Vec<i64> {
    let mut next = visible.to_vec();
    if selected.len() < 2 {
        return next;
    }
    let slots = selected.iter().map(|(index, _)| *index).collect::<Vec<_>>();
    let mut keyed = selected
        .into_iter()
        .map(|(index, input)| (input.into_key(), index))
        .collect::<Vec<_>>();
    keyed.sort_by(|(left, _), (right, _)| {
        let ordering = left.compare(right);
        if dir == SortDir::Desc {
            ordering.reverse()
        } else {
            ordering
        }
    });
    for (slot, (_, index)) in slots.into_iter().zip(keyed) {
        next[slot] = visible[index];
    }
    next
}

/// Lowercased titles of one table page, built on the first type-find keystroke after a reload.
pub(super) struct TypeFindKeys {
    pub(super) tracks_revision: u64,
    pub(super) lower: Arc<[Box<str>]>,
}

impl TypeFindKeys {
    pub(super) fn build(rows: &[TrackRow], tracks_revision: u64) -> Self {
        Self {
            tracks_revision,
            lower: rows
                .iter()
                .map(|row| row.title.as_deref().unwrap_or("").to_lowercase().into())
                .collect(),
        }
    }
}

/// `mm_core::find_next_type_find_index` over pre-lowercased labels, scanning from the cursor
/// and stopping at the first match instead of lowercasing every label per keystroke.
pub(super) fn next_type_find_match(
    lower: &[Box<str>],
    query: &str,
    focused_index: usize,
    all_same_char: bool,
) -> Option<usize> {
    let len = lower.len();
    let query = query
        .trim_start_matches(is_ecmascript_whitespace)
        .to_lowercase();
    if len == 0 || query.is_empty() {
        return None;
    }
    let trimmed = |index: usize| lower[index].trim_start_matches(is_ecmascript_whitespace);
    let start = if focused_index < len {
        focused_index
    } else {
        0
    };
    if all_same_char {
        let first_unit = query.encode_utf16().next();
        let start = if focused_index < len {
            (focused_index + 1) % len
        } else {
            0
        };
        return (0..len)
            .map(|offset| (start + offset) % len)
            .find(|&index| trimmed(index).encode_utf16().next() == first_unit);
    }
    (0..len)
        .map(|offset| (start + offset) % len)
        .find(|&index| trimmed(index).starts_with(&query))
        .or_else(|| {
            (0..len)
                .map(|offset| (start + offset) % len)
                .find(|&index| lower[index].contains(&query))
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn type_find_matches_the_core_reference_for_every_cursor() {
        let titles = [
            "  Alpha",
            "beta",
            "Bravo",
            "ÄRGER",
            "",
            "alphabet soup",
            "\u{feff}bb",
            "Cab",
        ];
        let lower = titles
            .iter()
            .map(|title| Box::<str>::from(title.to_lowercase()))
            .collect::<Vec<_>>();
        for query in ["a", "al", "b", "bb", "ab", "är", "zz", " b", "c"] {
            let mut chars = query.chars();
            let first = chars.next().unwrap();
            let all_same = query.chars().count() > 1 && chars.all(|ch| ch == first);
            for focused in 0..titles.len() + 2 {
                let expected =
                    mm_core::find_next_type_find_index(&titles, query, focused as i64, all_same);
                let actual = next_type_find_match(&lower, query, focused, all_same)
                    .map_or(-1, |index| index as i64);
                assert_eq!(actual, expected, "query {query:?} from {focused}");
            }
        }
    }
}
