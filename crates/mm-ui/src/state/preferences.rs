//! Settings, theme, locale, viewport, and workspace publication.
//!
//! Every setter shows its change at once and hands the write to the settings writer
//! ([`super::settings_writes`]), which runs it off the GPUI thread and reconciles by settings
//! revision. The workspace (docks, tabs, active worklist) lives in this state and is persisted
//! after a short quiet period. Theme and menus are rebuilt only when their inputs change.

use super::settings_writes::SettingsOp;
use super::*;

/// Inputs of the native menu bar: locale, theme, playback mode, and visible columns.
pub(super) type MenuInputs = (
    mm_core::Locale,
    ThemePreference,
    PlaybackMode,
    Vec<ColumnId>,
);

impl WorkbenchState {
    pub fn settings(&self) -> &AppSettings {
        &self.settings
    }

    pub fn locale(&self) -> mm_core::Locale {
        self.settings.locale
    }

    pub fn is_rtl(&self) -> bool {
        mm_i18n::is_rtl_locale(self.settings.locale)
    }

    pub fn t(&self, key: &str) -> String {
        mm_i18n::t(self.settings.locale, key).to_owned()
    }

    pub fn t_args(&self, key: &str, args: &[(&str, &str)]) -> String {
        mm_i18n::t_args(self.settings.locale, key, args)
    }

    pub fn tokens(&self) -> mm_core::ThemeTokens {
        mm_core::ThemeTokens::for_theme(self.settings.theme, self.system_dark)
    }

    pub fn is_dark(&self) -> bool {
        self.mono.is_dark
    }

    pub fn mono_theme(&self) -> MonoTheme {
        self.mono
    }

    pub fn app(&self) -> &Arc<AppService> {
        &self.app
    }

    pub fn tokio_handle(&self) -> &tokio::runtime::Handle {
        &self.tokio
    }

    pub fn set_system_dark(&mut self, system_dark: bool, cx: &mut Context<Self>) {
        if self.system_dark == system_dark {
            return;
        }
        self.system_dark = system_dark;
        self.reapply_appearance(cx);
    }

    pub fn set_auto_quit_on_confirm(&mut self, enabled: bool) {
        self.auto_quit_on_confirm = enabled;
    }

    pub fn auto_quit_on_confirm(&self) -> bool {
        self.auto_quit_on_confirm
    }

    pub fn set_native_dialogs_enabled(&mut self, enabled: bool) {
        self.native_dialogs = enabled;
    }

    pub fn native_dialogs_enabled(&self) -> bool {
        self.native_dialogs
    }

    pub fn note_viewport(&mut self, width: f64, height: f64) {
        if width.is_finite() && height.is_finite() && width > 0.0 && height > 0.0 {
            self.viewport = (width, height);
            self.shared_viewport.set(width, height);
        }
    }

    pub(crate) fn note_viewport_and_sync(
        &mut self,
        width: f64,
        height: f64,
        cx: &mut Context<Self>,
    ) {
        if width.is_finite()
            && height.is_finite()
            && width > 0.0
            && height > 0.0
            && self.viewport != (width, height)
        {
            self.note_viewport(width, height);
            self.dock_layout
                .update(cx, |layout, cx| layout.notify_viewport_change(cx));
            cx.notify();
        }
    }

    pub fn viewport(&self) -> (f64, f64) {
        self.viewport
    }

    pub fn note_text_editing(&mut self, active: bool) {
        if active {
            self.text_editing = self.text_editing.saturating_add(1);
        } else {
            self.text_editing = self.text_editing.saturating_sub(1);
        }
    }

    pub fn text_editing(&self) -> bool {
        self.text_editing > 0
    }

    pub fn set_theme(&mut self, theme: ThemePreference, cx: &mut Context<Self>) {
        self.write_patch(
            SettingsPatch {
                theme: Some(Some(theme)),
                ..SettingsPatch::default()
            },
            cx,
        );
    }

    pub fn toggle_theme(&mut self, cx: &mut Context<Self>) {
        let next = match self.settings.theme {
            ThemePreference::Light => ThemePreference::Dark,
            ThemePreference::Dark => ThemePreference::System,
            ThemePreference::System => ThemePreference::Light,
        };
        self.set_theme(next, cx);
    }

    pub fn set_locale(&mut self, locale: mm_core::Locale, cx: &mut Context<Self>) {
        self.write_patch(
            SettingsPatch {
                locale: Some(Some(locale)),
                ..SettingsPatch::default()
            },
            cx,
        );
    }

    pub fn patch_settings(&mut self, patch: SettingsPatch, cx: &mut Context<Self>) {
        self.write_patch(patch, cx);
    }

    pub fn reset_settings(&mut self, cx: &mut Context<Self>) {
        self.enqueue_settings_write(
            SettingsOp::Reset(mm_core::SettingsKey::ALL.to_vec()),
            None,
            cx,
        );
    }

    pub(super) fn write_patch(&mut self, patch: SettingsPatch, cx: &mut Context<Self>) {
        self.patch_settings_and_then(patch, true, |_, _| {}, cx);
    }

    /// Shows `patch` now and writes it off the GPUI thread; `complete` runs once it landed or
    /// failed (and was rolled back). The workspace key updates the local workspace,
    /// whose single writer is the debounced workspace persist.
    pub(crate) fn patch_settings_and_then(
        &mut self,
        mut patch: SettingsPatch,
        preserve_live_gain: bool,
        complete: impl FnOnce(Result<(), mm_core::RpcErrorPayload>, &mut Context<Self>) + 'static,
        cx: &mut Context<Self>,
    ) {
        if let Some(Some(workspace)) = patch.workspace.take() {
            let (workspace, _) = self.keep_local_drafts(workspace, cx);
            self.publish_workspace_snapshot(workspace, cx);
        }
        if patch == SettingsPatch::default() {
            complete(Ok(()), cx);
            return;
        }
        if let Some(Some(playback)) = patch.playback {
            self.player_snapshot.mode = playback.mode;
        }
        self.enqueue_settings_write(
            SettingsOp::Patch {
                patch: Box::new(patch),
                preserve_live_gain,
            },
            Some(Box::new(complete)),
            cx,
        );
    }

    /// The workspace of record (`settings().workspace`) to persist. It is the local workspace
    /// once that was published; until then (startup without workspace restore) it is the stored
    /// one, which window-geometry saves update without replacing.
    pub(super) fn workspace_patch(&self) -> SettingsPatch {
        SettingsPatch {
            workspace: Some(Some(self.settings.workspace.clone())),
            ..SettingsPatch::default()
        }
    }

    /// Publishes the local workspace to other windows now and persists it once changes pause
    /// for [`WORKSPACE_PERSIST_DEBOUNCE`] (dock tab switches, resizes, and worklist switches
    /// arrive in bursts).
    pub(crate) fn publish_workspace(&mut self, cx: &mut Context<Self>) {
        self.publish_workspace_snapshot(self.workspace.clone(), cx);
    }

    fn publish_workspace_snapshot(&mut self, workspace: WorkspaceState, cx: &mut Context<Self>) {
        self.replace_workspace(workspace, cx);
        let _ = self.app.sync_workspace(&SyncWorkspaceParams {
            workspace: self.workspace.clone(),
            sender_window_id: MAIN_SENDER.to_owned(),
        });
        self.drain_events(cx);
        self.schedule_workspace_persist(cx);
        cx.notify();
        self.schedule_window_reconcile(cx);
    }

    /// Apply a workspace snapshot pushed by another window.
    pub fn apply_synced_workspace(
        &mut self,
        workspace: WorkspaceState,
        sender: &str,
        cx: &mut Context<Self>,
    ) {
        self.apply_remote_workspace(workspace, sender, cx);
        self.schedule_window_reconcile(cx);
    }

    pub(super) fn schedule_window_reconcile(&self, cx: &mut Context<Self>) {
        let this = cx.entity();
        cx.defer(move |cx| {
            crate::app::reconcile_shell_windows(&this, cx);
        });
    }
}
