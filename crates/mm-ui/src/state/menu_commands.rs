//! Application-menu state and the menu/shell command dispatch.

use super::*;

impl WorkbenchState {
    /// Menu template inputs for the current settings.
    pub fn menu_state(&self) -> ApplicationMenuState<'_> {
        ApplicationMenuState {
            locale: self.settings.locale,
            theme: self.settings.theme,
            playback_mode: self.player_snapshot.mode,
            visible_columns: Some(self.settings.library.columns.as_slice()),
            platform: current_platform(),
            is_dev: cfg!(any(feature = "devtools", debug_assertions)),
        }
    }

    /// Apply a menu action.
    pub fn apply_menu_action(&mut self, action: mm_core::MenuAction, cx: &mut Context<Self>) {
        if self.quit_guard_request_id.is_some() {
            return;
        }
        use mm_core::MenuAction::*;
        match action {
            SettingsGeneral => self.open_settings(SettingsTab::General, cx),
            SettingsPlayback => self.open_settings(SettingsTab::Playback, cx),
            SettingsAbout => self.open_settings(SettingsTab::About, cx),
            ImportFolder => self.open_import_dialog(ImportDialogMode::Folder, cx),
            ImportFiles => self.open_import_dialog(ImportDialogMode::Files, cx),
            ImportCue => self.open_import_dialog(ImportDialogMode::Cue, cx),
            WorklistNew => {
                self.create_worklist(None, None, cx);
            }
            WorklistRename => self.request_worklist_draft(cx),
            WorklistDuplicate => {
                if let Some(id) = self.active_worklist_id() {
                    let name = self
                        .active_worklist()
                        .map(|worklist| {
                            mm_i18n::t_args(
                                self.locale(),
                                "shell.worklists.duplicateName",
                                &[("name", worklist.name.as_str())],
                            )
                        })
                        .unwrap_or_else(|| {
                            mm_i18n::t(self.locale(), "shell.worklists.duplicateFallback")
                                .to_owned()
                        });
                    self.duplicate_worklist(id, name, cx);
                }
            }
            WorklistDelete => {
                if let Some(id) = self.active_worklist_id() {
                    self.delete_worklist(id, cx);
                }
            }
            WorklistRemoveSelected => {
                if !self.dialog_open()
                    && !self.right_drawer_open()
                    && let Some(id) = self.active_worklist_id()
                {
                    let ids = self.selected_track_ids.to_vec();
                    self.remove_tracks_from_worklist(id, ids, cx);
                }
            }
            EditUndo => self.undo_last_edit(cx),
            DialogCommandPalette => self.open_command_center(CommandCenterMode::Command, cx),
            LibraryFocusSearch => self.open_command_center(CommandCenterMode::Search, cx),
            PlaybackToggle => self.toggle_play_pause(cx),
            PlaybackStop => self.stop_playback(cx),
            PlaybackPrev => self.play_previous(cx),
            PlaybackNext => self.play_next(cx),
            PlaybackToggleMute => self.toggle_mute(cx),
            PlaybackModeSequential => self.set_playback_mode(PlaybackMode::Sequential, cx),
            PlaybackModeRepeatAll => self.set_playback_mode(PlaybackMode::RepeatAll, cx),
            PlaybackModeRepeatOne => self.set_playback_mode(PlaybackMode::RepeatOne, cx),
            PlaybackModeRandom => self.set_playback_mode(PlaybackMode::Random, cx),
            PlaybackModeShuffle => self.set_playback_mode(PlaybackMode::Shuffle, cx),
            ViewToggleLeftDock => self.toggle_dock(DockZoneId::Left, cx),
            ViewToggleRightDock => self.toggle_dock(DockZoneId::Right, cx),
            ViewToggleBottomDock => self.toggle_dock(DockZoneId::Bottom, cx),
            ViewResetLayout => self.reset_layout(cx),
            ViewColumnReset => self.reset_columns(cx),
            ViewColumnToggleTitle => self.toggle_column(ColumnId::Title, cx),
            ViewColumnToggleArtist => self.toggle_column(ColumnId::Artist, cx),
            ViewColumnToggleAlbum => self.toggle_column(ColumnId::Album, cx),
            ViewColumnToggleAlbumArtist => self.toggle_column(ColumnId::AlbumArtist, cx),
            ViewColumnToggleGenre => self.toggle_column(ColumnId::Genre, cx),
            ViewColumnToggleTrackNo => self.toggle_column(ColumnId::TrackNo, cx),
            ViewColumnToggleDiscNo => self.toggle_column(ColumnId::DiscNo, cx),
            ViewColumnToggleYear => self.toggle_column(ColumnId::Year, cx),
            ViewColumnToggleFormat => self.toggle_column(ColumnId::Format, cx),
            ViewColumnToggleHealth => self.toggle_column(ColumnId::Health, cx),
            ViewColumnToggleDuration => self.toggle_column(ColumnId::Duration, cx),
            ViewColumnToggleCover => self.toggle_column(ColumnId::Cover, cx),
            ViewColumnToggleSampleSpec => self.toggle_column(ColumnId::SampleSpec, cx),
            ViewColumnToggleBitrate => self.toggle_column(ColumnId::Bitrate, cx),
            ViewColumnToggleSize => self.toggle_column(ColumnId::Size, cx),
            ViewColumnTogglePath => self.toggle_column(ColumnId::Path, cx),
            ViewColumnToggleAddedAt => self.toggle_column(ColumnId::AddedAt, cx),
            ViewFilterClear => self.clear_filters(cx),
            ViewFilterCoverAll => self.set_has_cover_filter(None, cx),
            ViewFilterCoverPresent => self.set_has_cover_filter(Some(true), cx),
            ViewFilterCoverMissing => self.set_has_cover_filter(Some(false), cx),
            ViewFilterFormatAll => self.set_format_filter(None, cx),
            ViewFilterFormatFlac => self.set_format_filter(Some("flac".into()), cx),
            ViewFilterFormatMp3 => self.set_format_filter(Some("mp3".into()), cx),
            ViewFilterFormatM4a => self.set_format_filter(Some("m4a".into()), cx),
            ViewFilterFormatAac => self.set_format_filter(Some("aac".into()), cx),
            ViewFilterFormatOpus => self.set_format_filter(Some("opus".into()), cx),
            ViewFilterFormatWav => self.set_format_filter(Some("wav".into()), cx),
            ViewFilterFormatOgg => self.set_format_filter(Some("ogg".into()), cx),
            ViewFilterFormatAiff => self.set_format_filter(Some("aiff".into()), cx),
            ViewThemeSystem => self.set_theme(ThemePreference::System, cx),
            ViewThemeLight => self.set_theme(ThemePreference::Light, cx),
            ViewThemeDark => self.set_theme(ThemePreference::Dark, cx),
            ViewLocaleEnUS => self.set_locale(mm_core::Locale::EnUs, cx),
            ViewLocaleZhHans => self.set_locale(mm_core::Locale::ZhHans, cx),
            ViewLocaleZhHantHK => self.set_locale(mm_core::Locale::ZhHantHk, cx),
            ViewLocaleZhHantTW => self.set_locale(mm_core::Locale::ZhHantTw, cx),
            ViewLocaleJa => self.set_locale(mm_core::Locale::Ja, cx),
            ViewLocaleKo => self.set_locale(mm_core::Locale::Ko, cx),
            ViewLocaleAr => self.set_locale(mm_core::Locale::Ar, cx),
            ViewLocaleEs => self.set_locale(mm_core::Locale::Es, cx),
            ViewLocaleFr => self.set_locale(mm_core::Locale::Fr, cx),
            ViewLocaleRu => self.set_locale(mm_core::Locale::Ru, cx),
        }
    }

    /// Apply a shell command.
    pub fn apply_shell_command(&mut self, command: &str, cx: &mut Context<Self>) {
        match command {
            "quit" => {
                let _ = self.request_quit(cx);
            }
            "close-window" => {
                let _ = self.handle_close_window(cx);
            }
            "dock-back" => {
                if let Some(window_id) = self.newest_popout_id() {
                    self.dock_back_popout(window_id, cx);
                }
            }
            "toggle-theme" => self.toggle_theme(cx),
            "reload" => self.reload_library(cx),
            #[cfg(any(feature = "devtools", debug_assertions))]
            "devtools" => cx.defer(|cx| cx.dispatch_action(&gpui_kit::component::ToggleInspector)),
            "move-left" => self.move_context_tab(DockZoneId::Left, cx),
            "move-right" => self.move_context_tab(DockZoneId::Right, cx),
            "move-bottom" => self.move_context_tab(DockZoneId::Bottom, cx),
            "popout-tab" => {
                if let Some(tab_id) = self.command_dock_tab() {
                    self.open_popout_tab(tab_id, cx);
                }
            }
            "close-tab" => {
                if let Some(tab_id) = self.command_dock_tab() {
                    self.request_close_dock_tab(tab_id, cx);
                }
            }
            "close-other-tabs" => {
                if let Some(tab_id) = self.command_dock_tab() {
                    self.request_close_other_dock_tabs(&tab_id, cx);
                }
            }
            _ => {}
        }
    }

    fn newest_popout_id(&self) -> Option<String> {
        self.workspace.popouts.keys().next_back().cloned()
    }

    fn move_context_tab(&mut self, zone: DockZoneId, cx: &mut Context<Self>) {
        if let Some(tab_id) = self.command_dock_tab()
            && self.zone_of_tab(&tab_id) != Some(zone)
        {
            self.move_tab(tab_id, zone, active_group_placement(), cx);
        }
    }

    fn command_dock_tab(&self) -> Option<String> {
        self.context_tab_id
            .clone()
            .filter(|id| self.workspace.tabs.contains_key(id))
            .or_else(|| {
                self.active_tab_in_group(self.focused_group_id()?)
                    .map(|tab| tab.id.clone())
            })
    }
}
