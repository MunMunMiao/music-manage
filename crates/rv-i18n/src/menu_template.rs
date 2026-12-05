//! Application menu tree mapped from `buildApplicationMenuTemplate`.

use crate::menu_copy::menu_copy;
use rv_core::{
    CORE_COLUMN_IDS, ColumnId, LOCALE_DISPLAY_NAMES, Locale, MenuAction, PlaybackMode,
    SUPPORTED_LOCALES, SupportedPlatform, ThemePreference,
};
use std::collections::HashSet;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ApplicationMenuState<'a> {
    pub locale: Locale,
    pub theme: ThemePreference,
    pub playback_mode: PlaybackMode,
    pub visible_columns: Option<&'a [ColumnId]>,
    pub platform: SupportedPlatform,
    pub is_dev: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuRole {
    Services,
    Hide,
    HideOthers,
    Unhide,
    Quit,
    Close,
    Undo,
    Redo,
    Cut,
    Copy,
    Paste,
    SelectAll,
    Reload,
    ToggleDevTools,
    ToggleFullscreen,
    Minimize,
    Zoom,
    Front,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MenuTemplateEntry {
    Action {
        action: MenuAction,
        label: &'static str,
        accelerator: Option<&'static str>,
    },
    Radio {
        action: MenuAction,
        label: &'static str,
        checked: bool,
    },
    Checkbox {
        action: MenuAction,
        label: &'static str,
        checked: bool,
        enabled: bool,
    },
    Role {
        role: MenuRole,
        label: &'static str,
    },
    Separator,
    Submenu {
        label: &'static str,
        items: Vec<MenuTemplateEntry>,
    },
}

const COLUMN_MENU_ITEMS: [(ColumnId, MenuAction); 17] = [
    (ColumnId::Title, MenuAction::ViewColumnToggleTitle),
    (ColumnId::Artist, MenuAction::ViewColumnToggleArtist),
    (ColumnId::Album, MenuAction::ViewColumnToggleAlbum),
    (
        ColumnId::AlbumArtist,
        MenuAction::ViewColumnToggleAlbumArtist,
    ),
    (ColumnId::Genre, MenuAction::ViewColumnToggleGenre),
    (ColumnId::TrackNo, MenuAction::ViewColumnToggleTrackNo),
    (ColumnId::DiscNo, MenuAction::ViewColumnToggleDiscNo),
    (ColumnId::Year, MenuAction::ViewColumnToggleYear),
    (ColumnId::Format, MenuAction::ViewColumnToggleFormat),
    (ColumnId::Health, MenuAction::ViewColumnToggleHealth),
    (ColumnId::Duration, MenuAction::ViewColumnToggleDuration),
    (ColumnId::Cover, MenuAction::ViewColumnToggleCover),
    (ColumnId::SampleSpec, MenuAction::ViewColumnToggleSampleSpec),
    (ColumnId::Bitrate, MenuAction::ViewColumnToggleBitrate),
    (ColumnId::Size, MenuAction::ViewColumnToggleSize),
    (ColumnId::Path, MenuAction::ViewColumnTogglePath),
    (ColumnId::AddedAt, MenuAction::ViewColumnToggleAddedAt),
];

const FORMAT_FILTER_MENU_ITEMS: [(&str, MenuAction); 8] = [
    ("FLAC", MenuAction::ViewFilterFormatFlac),
    ("MP3", MenuAction::ViewFilterFormatMp3),
    ("M4A", MenuAction::ViewFilterFormatM4a),
    ("AAC", MenuAction::ViewFilterFormatAac),
    ("OPUS", MenuAction::ViewFilterFormatOpus),
    ("WAV", MenuAction::ViewFilterFormatWav),
    ("OGG", MenuAction::ViewFilterFormatOgg),
    ("AIFF", MenuAction::ViewFilterFormatAiff),
];

fn action(
    action: MenuAction,
    label: &'static str,
    accelerator: Option<&'static str>,
) -> MenuTemplateEntry {
    MenuTemplateEntry::Action {
        action,
        label,
        accelerator,
    }
}

fn radio(action: MenuAction, label: &'static str, checked: bool) -> MenuTemplateEntry {
    MenuTemplateEntry::Radio {
        action,
        label,
        checked,
    }
}

fn role(role: MenuRole, label: &'static str) -> MenuTemplateEntry {
    MenuTemplateEntry::Role { role, label }
}

pub fn build_application_menu_template(state: ApplicationMenuState<'_>) -> Vec<MenuTemplateEntry> {
    let copy = menu_copy(state.locale);
    let is_mac = state.platform == SupportedPlatform::Darwin;
    let listed: Vec<ColumnId> = state
        .visible_columns
        .map(<[ColumnId]>::to_vec)
        .unwrap_or_else(|| CORE_COLUMN_IDS.to_vec());
    let mut seen = HashSet::new();
    let unique_active: Vec<ColumnId> = listed
        .into_iter()
        .filter(|column| seen.insert(*column))
        .collect();

    let mut template = Vec::new();
    if is_mac {
        template.push(MenuTemplateEntry::Submenu {
            label: copy.app_name,
            items: vec![
                action(MenuAction::SettingsAbout, copy.about, None),
                MenuTemplateEntry::Separator,
                action(
                    MenuAction::SettingsGeneral,
                    copy.settings,
                    Some("CmdOrCtrl+,"),
                ),
                action(MenuAction::SettingsPlayback, copy.playback_settings, None),
                MenuTemplateEntry::Separator,
                role(MenuRole::Services, copy.services),
                MenuTemplateEntry::Separator,
                role(MenuRole::Hide, copy.hide),
                role(MenuRole::HideOthers, copy.hide_others),
                role(MenuRole::Unhide, copy.unhide),
                MenuTemplateEntry::Separator,
                role(MenuRole::Quit, copy.quit),
            ],
        });
    }

    let mut file_items = vec![
        action(
            MenuAction::ImportFolder,
            copy.add_folder,
            Some("CmdOrCtrl+O"),
        ),
        action(
            MenuAction::ImportFiles,
            copy.add_files,
            Some("CmdOrCtrl+Shift+O"),
        ),
        action(MenuAction::ImportCue, copy.add_cue, None),
        MenuTemplateEntry::Separator,
        action(MenuAction::WorklistNew, copy.new_list, Some("CmdOrCtrl+N")),
        action(MenuAction::WorklistRename, copy.rename_list, None),
        action(MenuAction::WorklistDuplicate, copy.duplicate_list, None),
        action(MenuAction::WorklistDelete, copy.delete_list, None),
        MenuTemplateEntry::Separator,
    ];
    if is_mac {
        file_items.push(role(MenuRole::Close, copy.close_window));
    } else {
        file_items.extend([
            action(
                MenuAction::SettingsGeneral,
                copy.settings,
                Some("CmdOrCtrl+,"),
            ),
            action(MenuAction::SettingsPlayback, copy.playback_settings, None),
            MenuTemplateEntry::Separator,
            role(MenuRole::Quit, copy.quit),
        ]);
    }
    template.push(MenuTemplateEntry::Submenu {
        label: copy.file,
        items: file_items,
    });

    template.push(MenuTemplateEntry::Submenu {
        label: copy.edit,
        items: vec![
            role(MenuRole::Undo, copy.undo),
            role(MenuRole::Redo, copy.redo),
            MenuTemplateEntry::Separator,
            role(MenuRole::Cut, copy.cut),
            role(MenuRole::Copy, copy.copy),
            role(MenuRole::Paste, copy.paste),
            role(MenuRole::SelectAll, copy.select_all),
            MenuTemplateEntry::Separator,
            action(
                MenuAction::EditUndo,
                copy.undo_tag_edit,
                Some("CmdOrCtrl+Shift+Z"),
            ),
            action(
                MenuAction::WorklistRemoveSelected,
                copy.remove_selected,
                None,
            ),
            MenuTemplateEntry::Separator,
            action(
                MenuAction::LibraryFocusSearch,
                copy.find_in_library,
                Some("CmdOrCtrl+F"),
            ),
            action(
                MenuAction::DialogCommandPalette,
                copy.command_palette,
                Some("CmdOrCtrl+Shift+P"),
            ),
        ],
    });

    template.push(MenuTemplateEntry::Submenu {
        label: copy.playback,
        items: vec![
            action(MenuAction::PlaybackToggle, copy.play_pause, None),
            action(MenuAction::PlaybackStop, copy.stop, None),
            action(MenuAction::PlaybackPrev, copy.prev_track, None),
            action(MenuAction::PlaybackNext, copy.next_track, None),
            MenuTemplateEntry::Separator,
            MenuTemplateEntry::Submenu {
                label: copy.playback_order,
                items: vec![
                    radio(
                        MenuAction::PlaybackModeSequential,
                        copy.mode_sequential,
                        state.playback_mode == PlaybackMode::Sequential,
                    ),
                    radio(
                        MenuAction::PlaybackModeRepeatAll,
                        copy.mode_repeat_all,
                        state.playback_mode == PlaybackMode::RepeatAll,
                    ),
                    radio(
                        MenuAction::PlaybackModeRepeatOne,
                        copy.mode_repeat_one,
                        state.playback_mode == PlaybackMode::RepeatOne,
                    ),
                    radio(
                        MenuAction::PlaybackModeRandom,
                        copy.mode_random,
                        state.playback_mode == PlaybackMode::Random,
                    ),
                    radio(
                        MenuAction::PlaybackModeShuffle,
                        copy.mode_shuffle,
                        state.playback_mode == PlaybackMode::Shuffle,
                    ),
                ],
            },
            MenuTemplateEntry::Separator,
            action(MenuAction::PlaybackToggleMute, copy.toggle_mute, None),
        ],
    });

    let mut format_items = vec![
        action(MenuAction::ViewFilterFormatAll, copy.filter_all, None),
        MenuTemplateEntry::Separator,
    ];
    format_items.extend(FORMAT_FILTER_MENU_ITEMS.map(|(label, id)| action(id, label, None)));
    let mut column_items = Vec::new();
    for (column, id) in COLUMN_MENU_ITEMS {
        let checked = unique_active.contains(&column);
        column_items.push(MenuTemplateEntry::Checkbox {
            action: id,
            label: copy.column_labels.get(column),
            checked,
            enabled: !(checked && unique_active.len() <= 1),
        });
    }
    column_items.push(MenuTemplateEntry::Separator);
    column_items.push(action(
        MenuAction::ViewColumnReset,
        copy.reset_columns,
        None,
    ));

    let mut view_items = vec![
        action(
            MenuAction::ViewToggleLeftDock,
            copy.toggle_left_dock,
            Some("CmdOrCtrl+B"),
        ),
        action(
            MenuAction::ViewToggleBottomDock,
            copy.toggle_bottom_dock,
            Some("CmdOrCtrl+J"),
        ),
        action(
            MenuAction::ViewToggleRightDock,
            copy.toggle_right_dock,
            Some("CmdOrCtrl+\\"),
        ),
        MenuTemplateEntry::Submenu {
            label: copy.filter,
            items: vec![
                MenuTemplateEntry::Submenu {
                    label: copy.filter_format,
                    items: format_items,
                },
                MenuTemplateEntry::Submenu {
                    label: copy.filter_cover,
                    items: vec![
                        action(MenuAction::ViewFilterCoverAll, copy.filter_all, None),
                        action(
                            MenuAction::ViewFilterCoverPresent,
                            copy.filter_cover_present,
                            None,
                        ),
                        action(
                            MenuAction::ViewFilterCoverMissing,
                            copy.filter_cover_missing,
                            None,
                        ),
                    ],
                },
                MenuTemplateEntry::Separator,
                action(MenuAction::ViewFilterClear, copy.clear_filters, None),
            ],
        },
        MenuTemplateEntry::Submenu {
            label: copy.columns,
            items: column_items,
        },
        action(MenuAction::ViewResetLayout, copy.reset_layout, None),
        MenuTemplateEntry::Separator,
        MenuTemplateEntry::Submenu {
            label: copy.appearance,
            items: vec![
                radio(
                    MenuAction::ViewThemeSystem,
                    copy.theme_system,
                    state.theme == ThemePreference::System,
                ),
                radio(
                    MenuAction::ViewThemeLight,
                    copy.theme_light,
                    state.theme == ThemePreference::Light,
                ),
                radio(
                    MenuAction::ViewThemeDark,
                    copy.theme_dark,
                    state.theme == ThemePreference::Dark,
                ),
            ],
        },
        MenuTemplateEntry::Submenu {
            label: copy.language,
            items: SUPPORTED_LOCALES
                .into_iter()
                .map(|locale| {
                    let action_id = match locale {
                        Locale::EnUs => MenuAction::ViewLocaleEnUS,
                        Locale::ZhHans => MenuAction::ViewLocaleZhHans,
                        Locale::ZhHantHk => MenuAction::ViewLocaleZhHantHK,
                        Locale::ZhHantTw => MenuAction::ViewLocaleZhHantTW,
                        Locale::Ja => MenuAction::ViewLocaleJa,
                        Locale::Ko => MenuAction::ViewLocaleKo,
                        Locale::Ar => MenuAction::ViewLocaleAr,
                        Locale::Es => MenuAction::ViewLocaleEs,
                        Locale::Fr => MenuAction::ViewLocaleFr,
                        Locale::Ru => MenuAction::ViewLocaleRu,
                    };
                    let label = LOCALE_DISPLAY_NAMES
                        .iter()
                        .find(|(candidate, _)| *candidate == locale)
                        .map(|(_, name)| *name)
                        .unwrap_or(locale.display_name());
                    radio(action_id, label, state.locale == locale)
                })
                .collect(),
        },
        MenuTemplateEntry::Separator,
    ];
    if state.is_dev {
        view_items.extend([
            role(MenuRole::Reload, copy.reload),
            role(MenuRole::ToggleDevTools, copy.dev_tools),
            MenuTemplateEntry::Separator,
        ]);
    }
    view_items.push(role(MenuRole::ToggleFullscreen, copy.toggle_fullscreen));
    template.push(MenuTemplateEntry::Submenu {
        label: copy.view,
        items: view_items,
    });

    let mut window_items = vec![
        role(MenuRole::Minimize, copy.minimize),
        role(MenuRole::Zoom, copy.zoom),
    ];
    if is_mac {
        window_items.push(MenuTemplateEntry::Separator);
        window_items.push(role(MenuRole::Front, copy.front));
    } else {
        window_items.push(role(MenuRole::Close, copy.close_window));
    }
    template.push(MenuTemplateEntry::Submenu {
        label: copy.window_menu,
        items: window_items,
    });
    if !is_mac {
        template.push(MenuTemplateEntry::Submenu {
            label: copy.help,
            items: vec![action(MenuAction::SettingsAbout, copy.about, None)],
        });
    }
    template
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn menu_accelerators_match_workbench_shortcuts() {
        fn find(items: &[MenuTemplateEntry], wanted: MenuAction) -> Option<Option<&'static str>> {
            items.iter().find_map(|item| match item {
                MenuTemplateEntry::Action {
                    action,
                    accelerator,
                    ..
                } if *action == wanted => Some(*accelerator),
                MenuTemplateEntry::Submenu { items, .. } => find(items, wanted),
                _ => None,
            })
        }
        for platform in [
            SupportedPlatform::Darwin,
            SupportedPlatform::Linux,
            SupportedPlatform::Win32,
        ] {
            let template = build_application_menu_template(ApplicationMenuState {
                locale: Locale::EnUs,
                theme: ThemePreference::System,
                playback_mode: PlaybackMode::Sequential,
                visible_columns: None,
                platform,
                is_dev: true,
            });
            for (action, accelerator) in [
                (MenuAction::ViewToggleLeftDock, Some("CmdOrCtrl+B")),
                (MenuAction::ViewToggleBottomDock, Some("CmdOrCtrl+J")),
                (MenuAction::ViewToggleRightDock, Some("CmdOrCtrl+\\")),
                (MenuAction::DialogCommandPalette, Some("CmdOrCtrl+Shift+P")),
                (MenuAction::PlaybackPrev, None),
                (MenuAction::PlaybackNext, None),
            ] {
                assert_eq!(
                    find(&template, action),
                    Some(accelerator),
                    "{platform:?} {action:?}"
                );
            }
        }
    }

    fn find_checkbox(
        items: &[MenuTemplateEntry],
        action: MenuAction,
    ) -> Option<&MenuTemplateEntry> {
        for item in items {
            match item {
                MenuTemplateEntry::Checkbox { action: id, .. } if *id == action => {
                    return Some(item);
                }
                MenuTemplateEntry::Submenu { items, .. } => {
                    if let Some(found) = find_checkbox(items, action) {
                        return Some(found);
                    }
                }
                _ => {}
            }
        }
        None
    }

    #[test]
    fn duplicate_visible_column_cannot_be_unchecked() {
        let columns = [ColumnId::Title, ColumnId::Title];
        let template = build_application_menu_template(ApplicationMenuState {
            locale: Locale::EnUs,
            theme: ThemePreference::System,
            playback_mode: PlaybackMode::Sequential,
            visible_columns: Some(&columns),
            platform: SupportedPlatform::Linux,
            is_dev: false,
        });
        match find_checkbox(&template, MenuAction::ViewColumnToggleTitle) {
            Some(MenuTemplateEntry::Checkbox {
                checked, enabled, ..
            }) => {
                assert!(*checked);
                assert!(!*enabled);
            }
            other => panic!("missing title checkbox: {other:?}"),
        }
    }
}
