//! Application Settings → Lyrics page.
//!
//! Two independently persisted choices decide every lyrics read and write: where to read from
//! and where to save to. The page writes `AppService::set_lyrics_settings` immediately and
//! broadcasts [`HostEvent::PluginSettingsChanged`], so an open tab's `⚙` popover reflects the
//! change without reopening anything.

use gpui_kit::TestSupportExt as _;
use gpui_kit::component::input::InputState;
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyView, App, Context, Entity, FocusHandle, IntoElement, ParentElement, Render, Styled,
    Subscription, Window, div, px,
};
use mm_media::lyrics::{LyricsPluginSettings, LyricsReadSource, LyricsSaveTarget};
use mm_plugin_api::settings::{SettingsPage, SettingsPageChrome, SettingsPageView};
use mm_plugin_api::{HostEvent, PluginHost, SettingsSearchContribution};
use mm_ui_kit::components::{
    FieldRow, MonoButton, MonoButtonSize, MonoButtonVariant, SectionHeader, compact_select_end,
};

use crate::state::LYRICS_PLUGIN;

/// The manifest's settings-page id (`"general"`).
#[cfg_attr(
    not(any(test, feature = "test-support")),
    expect(
        unreachable_pub,
        reason = "Re-exported by the plugin's test-support module"
    )
)]
pub const LYRICS_SETTINGS_PAGE_ID: &str = "general";

/// The Lyrics settings page body.
#[cfg_attr(
    not(any(test, feature = "test-support")),
    expect(
        unreachable_pub,
        reason = "Re-exported by the plugin's test-support module"
    )
)]
pub struct LyricsSettingsPage {
    host: PluginHost,
    settings: LyricsPluginSettings,
    _events: Subscription,
}

impl std::fmt::Debug for LyricsSettingsPage {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("LyricsSettingsPage")
            .finish_non_exhaustive()
    }
}

impl LyricsSettingsPage {
    pub(crate) fn new(host: PluginHost, _focus: FocusHandle, cx: &mut Context<Self>) -> Self {
        let settings = host
            .services()
            .app(cx)
            .get_lyrics_settings()
            .unwrap_or_default();
        let events = host.services().events(cx);
        let subscription = cx.subscribe(&events, |page: &mut Self, _, event, cx| {
            if let HostEvent::PluginSettingsChanged { plugin } = event
                && *plugin == LYRICS_PLUGIN
            {
                page.settings = page
                    .host
                    .services()
                    .app(cx)
                    .get_lyrics_settings()
                    .unwrap_or_default();
                cx.notify();
            }
        });
        Self {
            host,
            settings,
            _events: subscription,
        }
    }

    fn apply(&mut self, next: LyricsPluginSettings, cx: &mut Context<Self>) {
        if next == self.settings {
            return;
        }
        self.settings = self
            .host
            .services()
            .app(cx)
            .set_lyrics_settings(next)
            .unwrap_or(next);
        self.host
            .services()
            .notify_plugin_settings_changed(LYRICS_PLUGIN, cx);
        cx.notify();
    }

    fn set_read_source(&mut self, value: LyricsReadSource, cx: &mut Context<Self>) {
        let mut next = self.settings;
        next.read_source = value;
        self.apply(next, cx);
    }

    fn set_save_target(&mut self, value: LyricsSaveTarget, cx: &mut Context<Self>) {
        let mut next = self.settings;
        next.save_target = value;
        self.apply(next, cx);
    }
}

impl Render for LyricsSettingsPage {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = self.host.services().theme(cx);

        let read_trigger = MonoButton::new(
            "lyrics-settings-read-source",
            read_source_label(self.settings.read_source, &self.host, cx),
        )
        .size(MonoButtonSize::Xs)
        .build(&theme, cx);
        let read_view = cx.weak_entity();
        let read_control = compact_select_end(
            read_trigger,
            read_options(self.settings.read_source, &self.host, cx),
            theme,
            cx,
            move |value, cx| {
                let _ = read_view.update(cx, |page, cx| page.set_read_source(value, cx));
            },
        );

        let save_trigger = MonoButton::new(
            "lyrics-settings-save-target",
            save_target_label(self.settings.save_target, &self.host, cx),
        )
        .size(MonoButtonSize::Xs)
        .build(&theme, cx);
        let save_view = cx.weak_entity();
        let save_control = compact_select_end(
            save_trigger,
            save_options(self.settings.save_target, &self.host, cx),
            theme,
            cx,
            move |value, cx| {
                let _ = save_view.update(cx, |page, cx| page.set_save_target(value, cx));
            },
        );

        let reset = MonoButton::new(
            "lyrics-settings-reset",
            self.host.t("lyrics.settings.reset", cx),
        )
        .variant(MonoButtonVariant::Secondary)
        .size(MonoButtonSize::Sm)
        .build(&theme, cx)
        .on_click(cx.listener(|page, _, _, cx| page.apply(LyricsPluginSettings::default(), cx)));

        div()
            .id("lyrics-settings-page")
            .test_support()
            .size_full()
            .min_w(px(0.))
            .overflow_y_scroll()
            .p_4()
            .flex()
            .flex_col()
            .gap_4()
            .child(SectionHeader::new(
                "lyrics-settings-storage",
                self.host.t("lyrics.settings.storageTitle", cx),
                theme,
            ))
            .child(
                FieldRow::new(
                    "lyrics-settings-read-source-row",
                    self.host.t("lyrics.settings.readSource", cx),
                    theme,
                )
                .hint(Some(
                    self.host.t("lyrics.settings.readSourceHint", cx).into(),
                ))
                .control(read_control),
            )
            .child(
                FieldRow::new(
                    "lyrics-settings-save-target-row",
                    self.host.t("lyrics.settings.saveTarget", cx),
                    theme,
                )
                .hint(Some(
                    self.host.t("lyrics.settings.saveTargetHint", cx).into(),
                ))
                .control(save_control),
            )
            .child(div().flex().justify_end().child(reset))
    }
}

impl SettingsPageView for LyricsSettingsPage {
    fn chrome(&mut self, _narrow: bool, _cx: &mut Context<Self>) -> SettingsPageChrome {
        SettingsPageChrome::default()
    }

    fn navigate(&mut self, _item: Option<&str>, _window: &mut Window, _cx: &mut Context<Self>) {}

    fn focused_input(&self, _window: &Window, _cx: &App) -> Option<Entity<InputState>> {
        None
    }

    fn cancel_confirmation(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> bool {
        false
    }
}

/// Wraps the typed page in the host's settings adapter.
pub(crate) fn create_settings_page(host: PluginHost, cx: &mut App) -> AnyView {
    let focus = cx.focus_handle();
    let body = cx.new(|cx| LyricsSettingsPage::new(host, focus.clone(), cx));
    cx.new(|cx| SettingsPage::new(body, focus, cx)).into()
}

/// Search entries for the settings dialog's jump list.
pub(crate) fn settings_search_entries(
    host: &PluginHost,
    cx: &App,
) -> Vec<SettingsSearchContribution> {
    vec![
        SettingsSearchContribution {
            page_id: LYRICS_SETTINGS_PAGE_ID,
            item_id: "lyrics-read-source".to_owned(),
            title: host.t("lyrics.settings.readSource", cx),
            subtitle: Some(host.t("lyrics.settings.readSourceHint", cx)),
            keywords: ["lyrics", "read", "source", "lrc", "tag"]
                .into_iter()
                .map(str::to_owned)
                .collect(),
        },
        SettingsSearchContribution {
            page_id: LYRICS_SETTINGS_PAGE_ID,
            item_id: "lyrics-save-target".to_owned(),
            title: host.t("lyrics.settings.saveTarget", cx),
            subtitle: Some(host.t("lyrics.settings.saveTargetHint", cx)),
            keywords: ["lyrics", "save", "target", "lrc", "tag"]
                .into_iter()
                .map(str::to_owned)
                .collect(),
        },
    ]
}

fn read_source_label(value: LyricsReadSource, host: &PluginHost, cx: &App) -> String {
    let key = match value {
        LyricsReadSource::EmbeddedFirst => "lyrics.settings.readEmbeddedFirst",
        LyricsReadSource::SidecarFirst => "lyrics.settings.readSidecarFirst",
        LyricsReadSource::EmbeddedOnly => "lyrics.settings.readEmbeddedOnly",
        LyricsReadSource::SidecarOnly => "lyrics.settings.readSidecarOnly",
    };
    host.t(key, cx)
}

fn read_options(
    current: LyricsReadSource,
    host: &PluginHost,
    cx: &App,
) -> Vec<(String, String, LyricsReadSource, bool)> {
    [
        (
            "lyrics-settings-read-embedded-first",
            LyricsReadSource::EmbeddedFirst,
        ),
        (
            "lyrics-settings-read-sidecar-first",
            LyricsReadSource::SidecarFirst,
        ),
        (
            "lyrics-settings-read-embedded-only",
            LyricsReadSource::EmbeddedOnly,
        ),
        (
            "lyrics-settings-read-sidecar-only",
            LyricsReadSource::SidecarOnly,
        ),
    ]
    .into_iter()
    .map(|(id, value)| {
        (
            id.to_owned(),
            read_source_label(value, host, cx),
            value,
            value == current,
        )
    })
    .collect()
}

fn save_target_label(value: LyricsSaveTarget, host: &PluginHost, cx: &App) -> String {
    let key = match value {
        LyricsSaveTarget::EmbeddedOnly => "lyrics.settings.saveEmbeddedOnly",
        LyricsSaveTarget::SidecarOnly => "lyrics.settings.saveSidecarOnly",
        LyricsSaveTarget::EmbeddedAndSidecar => "lyrics.settings.saveBoth",
    };
    host.t(key, cx)
}

fn save_options(
    current: LyricsSaveTarget,
    host: &PluginHost,
    cx: &App,
) -> Vec<(String, String, LyricsSaveTarget, bool)> {
    [
        (
            "lyrics-settings-save-embedded-only",
            LyricsSaveTarget::EmbeddedOnly,
        ),
        (
            "lyrics-settings-save-sidecar-only",
            LyricsSaveTarget::SidecarOnly,
        ),
        (
            "lyrics-settings-save-both",
            LyricsSaveTarget::EmbeddedAndSidecar,
        ),
    ]
    .into_iter()
    .map(|(id, value)| {
        (
            id.to_owned(),
            save_target_label(value, host, cx),
            value,
            value == current,
        )
    })
    .collect()
}
