//! Field and raw-tag edits, tab navigation, input sync, and file actions.

use super::*;

impl SingleView {
    #[cfg_attr(
        not(feature = "test-support"),
        expect(unreachable_pub, reason = "Used by plugin integration tests")
    )]
    pub fn set_field(&mut self, key: &str, value: String, cx: &mut Context<Self>) {
        if !self.can_edit()
            || (self.is_cue() && !CUE_KEYS.contains(&key))
            || self
                .draft
                .fields
                .get(key)
                .is_some_and(|current| current == &value)
        {
            return;
        }
        self.draft.set_canonical(key, value);
        self.publish_edit(cx);
    }

    fn set_raw(&mut self, key: &str, text: String, cx: &mut Context<Self>) {
        if !self.can_edit() || self.is_cue() || !self.draft.raw_tags.contains_key(key) {
            return;
        }
        let values = split_raw_values(&text);
        if self.draft.raw_tags.get(key) == Some(&values) {
            if self.draft.raw_texts.get(key) != Some(&text) {
                self.draft.raw_texts.insert(key.to_owned(), text);
                self.persist_draft(cx);
            }
            return;
        }
        self.draft.raw_texts.insert(key.to_owned(), text);
        if STANDARD_KEYS.contains(&key) {
            let display = if self.draft.baseline_tags.get(key) == Some(&values) {
                self.draft
                    .baseline_fields
                    .get(key)
                    .cloned()
                    .unwrap_or_default()
            } else {
                values.first().cloned().unwrap_or_default()
            };
            self.draft.fields.insert(key.to_owned(), display);
        }
        self.draft.raw_tags.insert(key.to_owned(), values);
        self.publish_edit(cx);
    }

    /// Write a user edit through to the tab record, which makes the draft this window's own.
    pub(super) fn publish_edit(&mut self, cx: &mut Context<Self>) {
        self.write_draft(true, cx);
    }

    /// Loading and rebasing a draft keep its original author and version.
    pub(super) fn write_draft(&mut self, edited: bool, cx: &mut Context<Self>) {
        let Some(track_id) = self.track_id else {
            return;
        };
        let Some(mut tab) = self
            .tab_state(cx)
            .filter(|tab| tab.single_track_id() == Some(track_id))
        else {
            return;
        };
        let dirty = self.is_dirty();
        let previous = tab.selected_version(self.writer).cloned();
        let replacement = (edited && dirty).then(|| {
            let fields = self
                .draft
                .fields
                .iter()
                .filter(|(key, value)| self.draft.baseline_fields.get(*key) != Some(*value))
                .map(|(key, value)| (key.clone(), value.clone()))
                .collect();
            TrackDraftVersion::edited(self.writer, fields)
        });
        let changed = (edited || !dirty)
            && (tab.draft.is_some() || replacement.is_some())
            && tab.replace_draft_version(previous.as_ref(), replacement);
        if changed && !dirty && tab.bound_draft().is_some() {
            self.draft.unload();
            self.load_key = None;
        }
        self.persist_draft(cx);
        if changed {
            self.host.set_state(&tab, cx);
        }
        cx.notify();
    }

    pub(super) fn set_sub_tab(&mut self, sub: SingleSubTab, cx: &mut Context<Self>) {
        self.draft.active_sub_tab = sub;
        self.persist_draft(cx);
        if let Some(mut tab) = self.tab_state(cx)
            && tab.single_sub_tab != sub
        {
            tab.single_sub_tab = sub;
            self.host.set_state(&tab, cx);
        }
        cx.notify();
    }

    pub(super) fn reset_fields(&mut self, cx: &mut Context<Self>) {
        if self.bound_detail().is_none() || !self.is_dirty() || self.draft.saving {
            return;
        }
        self.draft.restore_baseline();
        self.publish_edit(cx);
        self.host.services().push_toast(
            self.host.t("inspector.status.reset", cx),
            ToastTone::Info,
            cx,
        );
    }

    pub(super) fn sync_inputs(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        for (key, input) in &self.inputs {
            let value = self.draft.fields.get(key).map_or("", String::as_str);
            sync_input(input, value, window, cx);
        }
        self.ensure_raw_inputs(window, cx);
        for (key, (input, _)) in &self.raw_inputs {
            let value = self.draft.raw_texts.get(key).map_or("", String::as_str);
            sync_input(input, value, window, cx);
        }
        sync_input(&self.cover_path, &self.draft.cover_path_text, window, cx);
        let placeholder = self.host.t("inspector.cover.pathPlaceholder", cx);
        self.cover_path.update(cx, |input, cx| {
            if input.presentation().placeholder().as_ref() != placeholder.as_str() {
                input.set_placeholder(placeholder, window, cx);
            }
        });
    }

    fn ensure_raw_inputs(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.raw_inputs
            .retain(|key, _| self.draft.raw_tags.contains_key(key));
        let keys = self.draft.raw_tags.keys().cloned().collect::<Vec<_>>();
        for key in keys {
            if self.raw_inputs.contains_key(&key) {
                continue;
            }
            let input = cx.new(|cx| fresh_input("", window, cx));
            let owned = key.clone();
            let sub = watch_input(&input, &self.host, cx, move |this, cx| {
                if let Some((input, _)) = this.raw_inputs.get(&owned) {
                    let value = input.read(cx).value().to_string();
                    this.set_raw(&owned, value, cx);
                }
            });
            self.raw_inputs.insert(key, (input, sub));
        }
    }

    #[cfg_attr(
        not(feature = "test-support"),
        expect(unreachable_pub, reason = "Used by plugin integration tests")
    )]
    pub fn add_custom_tag(&mut self, key: String, value: String, cx: &mut Context<Self>) -> bool {
        let key = js_trim(&key).to_uppercase();
        if !self.can_edit() || self.is_cue() || key.is_empty() || key.contains('\0') {
            return false;
        }
        if self.draft.raw_tags.contains_key(&key) {
            self.host.services().push_toast(
                self.host.t("inspector.tags.duplicate", cx),
                ToastTone::Warn,
                cx,
            );
            return false;
        }
        let value = js_trim(&value).to_owned();
        if STANDARD_KEYS.contains(&key.as_str()) {
            self.draft.fields.insert(key.clone(), value.clone());
        }
        self.draft.raw_tags.insert(key.clone(), vec![value.clone()]);
        self.draft.raw_texts.insert(key.clone(), value.clone());
        self.publish_edit(cx);
        true
    }

    pub(super) fn add_tag_in(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let key = self.new_key.read(cx).value().to_string();
        let value = self.new_value.read(cx).value().to_string();
        if self.add_custom_tag(key, value, cx) {
            self.draft.new_key_text.clear();
            self.draft.new_value_text.clear();
            self.persist_draft(cx);
            sync_input(&self.new_key, "", window, cx);
            sync_input(&self.new_value, "", window, cx);
        }
    }

    pub(super) fn remove_tag(&mut self, key: &str, cx: &mut Context<Self>) {
        if !self.can_edit() || self.is_cue() {
            return;
        }
        if STANDARD_KEYS.contains(&key) {
            self.draft.fields.insert(key.to_owned(), String::new());
        }
        self.draft.raw_tags.remove(key);
        self.draft.raw_texts.remove(key);
        self.publish_edit(cx);
    }

    pub(super) fn copy_path(&self, cx: &mut App) {
        let Some(path) = self.bound_detail().map(|track| track.row.path.clone()) else {
            return;
        };
        cx.write_to_clipboard(ClipboardItem::new_string(path));
        self.host.services().push_toast(
            self.host.t("inspector.file.pathCopied", cx),
            ToastTone::Ok,
            cx,
        );
    }

    pub(super) fn reveal(&self, cx: &mut Context<Self>) {
        let Some(id) = self.bound_detail().map(|track| track.row.id) else {
            return;
        };
        let app = self.host.services().app(cx);
        spawn_blocking(
            &self.host,
            cx,
            move || app.reveal_track(&TrackIdParams { id }),
            |this, result, cx| {
                if result.is_err() {
                    this.host.services().push_toast(
                        this.host.t("inspector.file.revealError", cx),
                        ToastTone::Err,
                        cx,
                    );
                }
            },
        );
    }
}
