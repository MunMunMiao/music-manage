//! The inputs a preview depends on and the bound tracks whose details are loaded.

use super::*;

/// Most tracks whose full tag details the pane loads eagerly. Details only supply the cover
/// sample's hash and the display titles of preview rows (which fall back to the file path the
/// preview already carries), so a select-all of 100k tracks loads the aggregate summary plus
/// this many rows instead of every tag map on every library revision.
pub(super) const DETAIL_LOAD_LIMIT: usize = 256;

/// Everything a preview request depends on, compared by reference on each render.
#[derive(Clone)]
pub(super) struct PreviewInputs {
    library_revision: u64,
    modes: BTreeMap<String, FieldMode>,
    values: BTreeMap<String, String>,
    rules: [RuleEntry; 4],
    cover_edit: Rc<CoverEdit>,
}

impl BatchView {
    pub(super) fn preview_inputs(&self) -> PreviewInputs {
        PreviewInputs {
            library_revision: self.library_revision,
            modes: self.draft.modes.clone(),
            values: self.draft.values.clone(),
            rules: self.draft.rules.clone(),
            cover_edit: Rc::clone(&self.draft.cover_edit),
        }
    }

    /// Whether `inputs` still describes the current draft and library.
    pub(super) fn preview_inputs_current(&self, inputs: &PreviewInputs) -> bool {
        inputs.library_revision == self.library_revision
            && inputs.modes == self.draft.modes
            && inputs.values == self.draft.values
            && inputs.rules == self.draft.rules
            && (Rc::ptr_eq(&inputs.cover_edit, &self.draft.cover_edit)
                || inputs.cover_edit == self.draft.cover_edit)
    }
}

/// The ids whose details are loaded: the cover sample first, then selection order, at most
/// [`DETAIL_LOAD_LIMIT`].
pub(super) fn detail_ids(ids: &[i64], sample: Option<i64>) -> Vec<i64> {
    let mut chosen = Vec::with_capacity(ids.len().min(DETAIL_LOAD_LIMIT));
    chosen.extend(sample);
    chosen.extend(
        ids.iter()
            .copied()
            .filter(|id| Some(*id) != sample)
            .take(DETAIL_LOAD_LIMIT - chosen.len()),
    );
    chosen
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detail_ids_put_the_cover_sample_first_and_cap_the_load() {
        let ids = (0..10_000).collect::<Vec<i64>>();
        let chosen = detail_ids(&ids, Some(9_999));
        assert_eq!(chosen.len(), DETAIL_LOAD_LIMIT);
        assert_eq!(chosen[0], 9_999);
        assert_eq!(chosen[1..], ids[..DETAIL_LOAD_LIMIT - 1]);
        assert_eq!(detail_ids(&[3, 1, 2], Some(1)), [1, 3, 2]);
        assert_eq!(detail_ids(&[3, 1], None), [3, 1]);
    }
}
