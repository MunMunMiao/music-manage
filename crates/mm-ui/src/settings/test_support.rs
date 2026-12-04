//! Accessibility links recorded by the headless settings tests.

thread_local! {
    static SETTINGS_ACCESSKIT: std::cell::RefCell<std::collections::BTreeMap<&'static str, gpui_kit::accesskit::Node>> = const { std::cell::RefCell::new(std::collections::BTreeMap::new()) };
}

pub(super) fn record_settings_accesskit(id: &'static str, node: gpui_kit::accesskit::Node) {
    SETTINGS_ACCESSKIT.with_borrow_mut(|nodes| {
        nodes.insert(id, node);
    });
}

pub fn settings_accesskit() -> std::collections::BTreeMap<&'static str, gpui_kit::accesskit::Node> {
    SETTINGS_ACCESSKIT.with_borrow(Clone::clone)
}

impl super::SettingsDialogView {
    pub fn settings_read_for_test(&self) -> Option<Result<(), &str>> {
        match &self.settings_read {
            super::Probe::Ready(()) => Some(Ok(())),
            super::Probe::Failed(error) => Some(Err(error)),
            _ => None,
        }
    }
}
