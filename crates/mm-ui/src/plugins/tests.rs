use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

use gpui_kit::assets::IconName;
use gpui_kit::base::test_support::texts;
use gpui_kit::component::label::Label;
use gpui_kit::test::TestWindowExt;
use gpui_kit::{
    AnyView, AnyWindowHandle, App, AppContext, ElementId, Entity, MenuItem, Render, SharedString,
    Subscription, TestAppContext, Window, size,
};
use mm_audio::PlayerStatus;
use mm_core::{DockZoneId, MenuAction, SettingsPatch};
use mm_plugin_api::{
    CommandContribution, HostEvent, Invocation, MenuContribution, MenuGroup, MenuItemAction,
    NewTab, Plugin, PluginCategory, PluginHost, PluginManifest, SubmenuItem, decode_state,
    encode_state,
};
use serde::{Deserialize, Serialize};

use super::{PluginRegistry, builtin_plugins};
use crate::state::{WorkbenchState, active_group_placement};
use crate::test_support::{Boot, boot, dock_control_id, edit_text, seed_one_track, seed_tracks};
use crate::tests::{sample_wav, wait_until};
use mm_plugin_properties::PropertiesTabState;

#[derive(Debug)]
struct Probe {
    manifest: PluginManifest,
    calls: RefCell<Vec<(String, Invocation)>>,
}

impl Probe {
    fn new() -> Rc<Self> {
        Rc::new(Self {
            manifest: PluginManifest {
                id: "probe",
                name_key: "shell.dock.newChat",
                icon: IconName::Play,
                category: PluginCategory::View,
                new_tab_command: Some("new"),
                default_zone: DockZoneId::Right,
                min_size: size(Default::default(), Default::default()),
                menu_items: vec![
                    MenuContribution {
                        id: "look",
                        group: MenuGroup::View,
                        order: -10,
                        label_key: |_| "properties.menu.view",
                        enabled: |_| true,
                        action: MenuItemAction::Command("look"),
                    },
                    MenuContribution {
                        id: "fix",
                        group: MenuGroup::Edit,
                        order: 0,
                        label_key: |_| "properties.menu.view",
                        enabled: |ctx| ctx.track_ids.len() == 1,
                        action: MenuItemAction::Command("ping"),
                    },
                ],
                commands: ["ping", "new", "look"]
                    .into_iter()
                    .map(|id| CommandContribution {
                        id,
                        label_key: "shell.dock.newChat",
                        keywords: if id == "ping" { &["ping"] } else { &[] },
                        shortcuts: &[],
                        native_menu: None,
                        needs_selection: id == "look",
                    })
                    .collect(),
                settings_pages: vec![],
            },
            calls: RefCell::default(),
        })
    }
}

#[derive(Default, Deserialize, Serialize)]
struct ProbeTabState {
    follow: bool,
    track_ids: Vec<i64>,
}

impl ProbeTabState {
    fn new_tab(&self) -> NewTab {
        NewTab {
            title: None,
            state: encode_state(self),
            zone: None,
        }
    }
}

struct ProbeView {
    track_id: Option<i64>,
    _events: Subscription,
}

impl Render for ProbeView {
    fn render(
        &mut self,
        _: &mut Window,
        _: &mut gpui_kit::Context<Self>,
    ) -> impl gpui_kit::IntoElement {
        let track = self
            .track_id
            .map_or_else(|| "—".into(), |id| id.to_string());
        Label::new(track).id("probe-track")
    }
}

impl Plugin for Probe {
    fn manifest(&self) -> &PluginManifest {
        &self.manifest
    }

    fn create_view(
        &self,
        tab_id: SharedString,
        host: PluginHost,
        _: &mut Window,
        cx: &mut App,
    ) -> AnyView {
        let ProbeTabState { follow, track_ids } = host.state(cx);
        let track_id = if follow {
            host.services().now_playing(cx).map(|track| track.track_id)
        } else {
            track_ids.first().copied()
        };
        let events = host.services().events(cx);
        cx.new(|cx| ProbeView {
            track_id,
            _events: cx.subscribe(&events, move |view: &mut ProbeView, _, event, cx| {
                if follow && let HostEvent::PlayerChanged { now_playing } = event {
                    view.track_id = now_playing.as_ref().map(|track| track.track_id);
                    host.services()
                        .set_tab_title(&tab_id, Some("♪ probe".into()), cx);
                    cx.notify();
                }
            }),
        })
        .into()
    }

    fn run_command(&self, command: &str, invocation: Invocation, host: &PluginHost, cx: &mut App) {
        match command {
            "new" => {
                if let Some(tab_id) = host.find_tab("probe", cx, |tab: &ProbeTabState| tab.follow) {
                    host.services().focus_tab(&tab_id, cx);
                } else {
                    let state = ProbeTabState {
                        follow: true,
                        track_ids: vec![],
                    };
                    host.services().open_tab("probe", state.new_tab(), cx);
                }
            }
            "look" => {
                let state = ProbeTabState {
                    follow: false,
                    track_ids: invocation.track_ids,
                };
                host.services().open_tab("probe", state.new_tab(), cx);
            }
            _ => self.calls.borrow_mut().push((command.into(), invocation)),
        }
    }
}

fn install_probe(cx: &mut TestAppContext) -> Rc<Probe> {
    let probe = Probe::new();
    cx.update(|cx| {
        let mut plugins = builtin_plugins();
        plugins.push(probe.clone());
        PluginRegistry::install(cx, plugins);
    });
    probe
}

#[gpui_kit::test]
fn row_menu_groups_plugin_items_by_group_and_order(cx: &mut TestAppContext) {
    let probe = install_probe(cx);
    let Boot { window, state, .. } = boot(cx);
    let ids = seed_tracks(&state, cx);
    cx.update_window(window, |_, window, cx| {
        window.render_frame(cx);
        window.right_click(format!("track-row-{}", ids[0]), cx);
        let menu = window.within("track-context-menu");
        let order = [
            "ctx-play",
            "ctx-group-view",
            "ctx-probe-look",
            "ctx-cover-viewer-view",
            "ctx-lyrics-view",
            "ctx-group-edit",
            "ctx-probe-fix",
            "ctx-properties-edit",
            "ctx-lyrics-edit",
            "ctx-group-process",
            "ctx-transcode-add",
            "ctx-transcode-transcode-as",
            "ctx-copy-tracks",
            "ctx-remove-from-worklist",
            "ctx-undo-edit",
        ];
        for [first, second] in order.array_windows() {
            assert!(menu.find(*first).bounds().top() < menu.find(*second).bounds().top());
        }
        window.press("escape", cx);
        PluginRegistry::install(cx, vec![probe]);
        window.right_click(format!("track-row-{}", ids[0]), cx);
        assert!(window.try_find("ctx-group-process").is_none());
    })
    .unwrap();
}

#[gpui_kit::test]
fn single_only_item_is_disabled_for_multi_selection(cx: &mut TestAppContext) {
    let probe = install_probe(cx);
    let Boot { window, state, .. } = boot(cx);
    let ids = seed_tracks(&state, cx);
    cx.update_window(window, |_, window, cx| {
        state.update(cx, |state, cx| state.select_tracks(ids[..2].to_vec(), cx));
        window.render_frame(cx);
        window.right_click(format!("track-row-{}", ids[0]), cx);
        assert_eq!(window.find("ctx-probe-fix").disabled(), Some(true));
        window.click("ctx-probe-fix", cx);
        assert!(window.find("ctx-probe-fix").visible());
        window.press("escape", cx);
        window.right_click(format!("track-row-{}", ids[2]), cx);
        assert_ne!(window.find("ctx-probe-fix").disabled(), Some(true));
        window.click("ctx-probe-fix", cx);
    })
    .unwrap();
    let calls = probe.calls.borrow();
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].1.track_ids, [ids[2]]);
}

#[gpui_kit::test]
fn plugin_submenu_passes_arguments_through_the_row_menu(cx: &mut TestAppContext) {
    let mut probe = Probe::new();
    Rc::get_mut(&mut probe)
        .unwrap()
        .manifest
        .menu_items
        .push(MenuContribution {
            id: "more",
            group: MenuGroup::View,
            order: 0,
            label_key: |_| "properties.menu.view",
            enabled: |_| true,
            action: MenuItemAction::Submenu(|_, host, cx| {
                vec![SubmenuItem {
                    id: "option".into(),
                    label: host.t("shell.dock.newChat", cx).into(),
                    command: "ping",
                    arg: Some("option-value".into()),
                }]
            }),
        });
    cx.update(|cx| {
        let mut plugins = builtin_plugins();
        plugins.push(probe.clone());
        PluginRegistry::install(cx, plugins);
    });
    let Boot { window, state, .. } = boot(cx);
    let ids = seed_tracks(&state, cx);
    cx.update_window(window, |_, window, cx| {
        window.render_frame(cx);
        window.right_click(format!("track-row-{}", ids[0]), cx);
        window.click("ctx-probe-more", cx);
        assert!(window.find("ctx-probe-more-option").visible());
        window.click("ctx-probe-more-option", cx);
    })
    .unwrap();
    let calls = probe.calls.borrow();
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].0, "ping");
    assert_eq!(calls[0].1.track_ids, [ids[0]]);
    assert_eq!(calls[0].1.arg.as_deref(), Some("option-value"));
}

#[gpui_kit::test]
fn add_menu_lists_only_plugins_with_new_tab_command(cx: &mut TestAppContext) {
    install_probe(cx);
    let Boot { window, state, .. } = boot(cx);
    cx.update_window(window, |_, window, cx| {
        state.update(cx, |state, cx| {
            state.set_dock_open(DockZoneId::Right, true, cx)
        });
        window.render_frame(cx);
        window.click(
            dock_control_id(state.read(cx), DockZoneId::Right, "add"),
            cx,
        );
        assert!(window.find("dock-menu-chat").visible());
        assert!(window.find("dock-menu-transcode").visible());
        assert!(window.try_find("dock-menu-properties").is_none());
        assert!(window.find("dock-menu-probe").visible());
        window.press("escape", cx);
        state.update(cx, |state, cx| {
            state.set_dock_open(DockZoneId::Left, true, cx)
        });
        window.render_frame(cx);
        assert!(window.find("empty-new-chat").visible());
        assert!(window.find("empty-new-transcode").visible());
        assert!(window.try_find("empty-new-properties").is_none());
        window.click("empty-new-chat", cx);
    })
    .unwrap();
    let group = cx.read(|cx| {
        state
            .read(cx)
            .workspace()
            .docks
            .left
            .active_group_id
            .clone()
            .unwrap()
    });
    cx.update_window(window, |_, window, cx| {
        window.render_frame(cx);
        window.click(format!("dock-group-{group}-add"), cx);
        window.click("dock-menu-chat", cx);
    })
    .unwrap();
    cx.read(|cx| {
        let state = state.read(cx);
        let tabs = state.workspace().docks.group_tabs(&group).unwrap();
        assert_eq!(tabs.len(), 2);
        assert!(
            tabs.iter()
                .all(|id| state.workspace().tabs[id].plugin == "chat")
        );
    });
}

fn seed_playable_tracks(state: &Entity<WorkbenchState>, cx: &mut TestAppContext) -> [i64; 2] {
    cx.update(|cx| {
        state.update(cx, |state, cx| {
            [(1, "Alpha"), (2, "Bravo")].map(|(index, title)| {
                let path = state.app().data_dir().join(format!("{title}.wav"));
                seed_one_track(state, cx, sample_wav(&path, index, title, 60_000))
            })
        })
    })
}

fn play_probe_track(
    window: AnyWindowHandle,
    state: &Entity<WorkbenchState>,
    track_id: i64,
    cx: &mut TestAppContext,
) {
    cx.update_window(window, |_, window, cx| {
        window.render_frame(cx);
        window.right_click(format!("track-row-{track_id}"), cx);
        window.click("ctx-play", cx);
    })
    .unwrap();
    wait_until(cx, |cx| {
        cx.read(|cx| state.read(cx).player_worker_idle_for_test())
    });
    cx.read(|cx| {
        let player = state.read(cx).player_snapshot();
        assert_eq!(player.track_id, Some(track_id));
        assert_eq!(player.status, PlayerStatus::Playing);
    });
}

fn add_tab_from_menu(
    window: AnyWindowHandle,
    state: &Entity<WorkbenchState>,
    plugin: &str,
    cx: &mut TestAppContext,
) {
    cx.update_window(window, |_, window, cx| {
        state.update(cx, |state, cx| {
            state.set_dock_open(DockZoneId::Right, true, cx)
        });
        window.render_frame(cx);
        window.click(
            dock_control_id(state.read(cx), DockZoneId::Right, "add"),
            cx,
        );
        window.click(format!("dock-menu-{plugin}"), cx);
    })
    .unwrap();
}

fn assert_probe_track(window: AnyWindowHandle, track_id: i64, cx: &mut TestAppContext) {
    cx.update_window(window, |_, window, cx| {
        window.render_frame(cx);
        let expected = track_id.to_string();
        assert!(
            texts(window).iter().any(|text| text.visible()
                && text.path().contains(&ElementId::from("probe-track"))
                && text.text() == expected),
            "the probe should paint track {track_id}"
        );
    })
    .unwrap();
}

fn record_playing_ids(
    host: &PluginHost,
    cx: &mut App,
) -> (Rc<RefCell<Vec<Option<i64>>>>, Subscription) {
    let ids = Rc::new(RefCell::new(Vec::new()));
    let observed = Rc::clone(&ids);
    let sub = cx.subscribe(&host.services().events(cx), move |_, event, _| {
        if let HostEvent::PlayerChanged { now_playing } = event {
            observed
                .borrow_mut()
                .push(now_playing.as_ref().map(|track| track.track_id));
        }
    });
    (ids, sub)
}

#[gpui_kit::test]
fn plugin_tab_store_keeps_entries_until_their_tabs_close(cx: &mut TestAppContext) {
    use mm_plugin_api::tab_store::tab_store;

    let Boot { state, .. } = boot(cx);
    let (store, first, second) = cx.update(|cx| {
        let host = state.read(cx).plugin_host(None);
        let (first, second) = state.update(cx, |state, cx| {
            let mut open = || {
                state.open_plugin_tab(
                    "cover-viewer",
                    DockZoneId::Right,
                    None,
                    serde_json::Value::Null,
                    cx,
                )
            };
            (SharedString::from(open()), SharedString::from(open()))
        });
        let store = tab_store::<u8>(&host, cx);
        assert_eq!(store.entity_id(), tab_store::<u8>(&host, cx).entity_id());
        assert_ne!(
            store.entity_id(),
            tab_store::<String>(&host, cx).entity_id()
        );
        store.update(cx, |store, _| {
            store
                .entries
                .extend([(first.clone(), 1), (second.clone(), 2)])
        });
        state.update(cx, |state, cx| state.close_dock_tab(&first, cx));
        (store, first, second)
    });
    cx.read(|cx| {
        assert!(!store.read(cx).entries.contains_key(&first));
        assert_eq!(store.read(cx).entries.get(&second), Some(&2));
    });
}

#[gpui_kit::test]
fn player_changed_reaches_plugin_views(cx: &mut TestAppContext) {
    install_probe(cx);
    let Boot { window, state, .. } = boot(cx);
    let [a, b] = seed_playable_tracks(&state, cx);
    play_probe_track(window, &state, a, cx);
    add_tab_from_menu(window, &state, "probe", cx);
    assert_probe_track(window, a, cx);

    play_probe_track(window, &state, b, cx);
    assert_probe_track(window, b, cx);
}

#[gpui_kit::test]
fn plugin_decides_single_follow_tab(cx: &mut TestAppContext) {
    install_probe(cx);
    let Boot { window, state, .. } = boot(cx);
    let [a, _] = seed_playable_tracks(&state, cx);
    add_tab_from_menu(window, &state, "probe", cx);
    let (host, first) = cx.read(|cx| {
        let host = state.read(cx).plugin_host(None);
        let first = host
            .find_tab("probe", cx, |tab: &ProbeTabState| tab.follow)
            .unwrap();
        (host, first)
    });
    add_tab_from_menu(window, &state, "chat", cx);
    add_tab_from_menu(window, &state, "probe", cx);
    cx.read(|cx| {
        let tabs = host.services().tabs_of("probe", cx);
        assert_eq!(tabs.len(), 1);
        assert_eq!(tabs[0].id, first.as_str());
        assert!(decode_state::<ProbeTabState>(&tabs[0].state).follow);
        assert_eq!(
            state.read(cx).active_tab(DockZoneId::Right).unwrap().id,
            first.as_str()
        );
    });

    play_probe_track(window, &state, a, cx);
    cx.read(|cx| {
        let tab = host.services().tab(&first, cx).unwrap();
        assert_eq!(tab.title.as_deref(), Some("♪ probe"));
    });
}

#[gpui_kit::test]
fn explicit_tab_ignores_player_changed(cx: &mut TestAppContext) {
    install_probe(cx);
    let Boot { window, state, .. } = boot(cx);
    let [a, b] = seed_playable_tracks(&state, cx);
    let host = cx.read(|cx| state.read(cx).plugin_host(None));
    let (playing_ids, _sub) = cx.update(|cx| record_playing_ids(&host, cx));
    for _ in 0..2 {
        cx.update_window(window, |_, window, cx| {
            window.render_frame(cx);
            window.right_click(format!("track-row-{a}"), cx);
            window.click("ctx-probe-look", cx);
        })
        .unwrap();
    }
    cx.read(|cx| {
        let tabs = host.services().tabs_of("probe", cx);
        assert_eq!(tabs.len(), 2);
        for record in &tabs {
            let tab = decode_state::<ProbeTabState>(&record.state);
            assert!(!tab.follow);
            assert_eq!(tab.track_ids, [a]);
        }
    });
    assert_probe_track(window, a, cx);

    play_probe_track(window, &state, b, cx);
    assert_eq!(*playing_ids.borrow(), [Some(b)]);
    assert_probe_track(window, a, cx);
    cx.read(|cx| {
        assert!(
            host.services()
                .tabs_of("probe", cx)
                .iter()
                .all(|tab| tab.title.is_none())
        )
    });
}

#[gpui_kit::test]
fn now_playing_is_none_after_stop_and_kept_while_paused(cx: &mut TestAppContext) {
    let Boot { window, state, .. } = boot(cx);
    let [a, _] = seed_playable_tracks(&state, cx);
    let host = cx.read(|cx| state.read(cx).plugin_host(None));
    let (playing_ids, _sub) = cx.update(|cx| record_playing_ids(&host, cx));
    cx.read(|cx| assert!(host.services().now_playing(cx).is_none()));
    play_probe_track(window, &state, a, cx);

    cx.update(|cx| state.update(cx, |state, cx| state.seek(5.0, cx)));
    wait_until(cx, |cx| {
        cx.read(|cx| state.read(cx).player_worker_idle_for_test())
    });
    cx.update(|cx| state.update(cx, WorkbenchState::toggle_play_pause));
    wait_until(cx, |cx| {
        cx.read(|cx| state.read(cx).player_worker_idle_for_test())
    });
    cx.read(|cx| {
        assert_eq!(
            state.read(cx).player_snapshot().status,
            PlayerStatus::Paused
        );
        let playing = host.services().now_playing(cx).expect("paused track");
        assert_eq!(playing.track_id, a);
        assert_eq!(playing.title, "Alpha");
        assert_eq!(playing.artist.as_deref(), Some("Artist"));
        assert!(!playing.has_cover);
        assert_eq!(playing.cover_hash, None);
    });

    cx.read(|cx| state.read(cx).player().toggle_play_pause());
    wait_until(cx, |cx| {
        cx.read(|cx| state.read(cx).player_snapshot().status == PlayerStatus::Playing)
    });
    cx.update(|cx| state.update(cx, WorkbenchState::stop_playback));
    wait_until(cx, |cx| {
        cx.read(|cx| state.read(cx).player_worker_idle_for_test())
    });
    cx.read(|cx| {
        assert_eq!(state.read(cx).player_snapshot().status, PlayerStatus::Idle);
        assert!(host.services().now_playing(cx).is_none());
    });
    assert_eq!(*playing_ids.borrow(), [Some(a), Some(a), Some(a), None]);
}

#[gpui_kit::test]
fn seek_or_play_track_resumes_paused_current_track_and_loads_other_track_at_offset(
    cx: &mut TestAppContext,
) {
    let Boot { window, state, .. } = boot(cx);
    let [a, b] = seed_playable_tracks(&state, cx);
    let host = cx.read(|cx| state.read(cx).plugin_host(None));
    play_probe_track(window, &state, a, cx);

    // Pause the current track, then audition it at an offset: it must resume, not restart.
    cx.update(|cx| state.update(cx, WorkbenchState::toggle_play_pause));
    wait_until(cx, |cx| {
        cx.read(|cx| state.read(cx).player_worker_idle_for_test())
    });
    cx.read(|cx| {
        assert_eq!(
            state.read(cx).player_snapshot().status,
            PlayerStatus::Paused
        )
    });

    cx.update(|cx| host.services().seek_or_play_track(a, 12.0, cx));
    wait_until(cx, |cx| {
        cx.read(|cx| state.read(cx).player_worker_idle_for_test())
    });
    cx.read(|cx| {
        let snapshot = state.read(cx).player_snapshot();
        assert_eq!(snapshot.track_id, Some(a));
        assert_eq!(snapshot.status, PlayerStatus::Playing);
        assert!(
            snapshot.current_time >= 12.0,
            "resumed at {} s",
            snapshot.current_time
        );
    });

    // Another track loads directly at the offset, without flashing from 0 s.
    cx.update(|cx| host.services().seek_or_play_track(b, 30.0, cx));
    wait_until(cx, |cx| {
        cx.read(|cx| state.read(cx).player_worker_idle_for_test())
    });
    cx.read(|cx| {
        let snapshot = state.read(cx).player_snapshot();
        assert_eq!(snapshot.track_id, Some(b));
        assert_eq!(snapshot.status, PlayerStatus::Playing);
        assert!(
            snapshot.current_time >= 30.0,
            "loaded at {} s",
            snapshot.current_time
        );
    });
}

fn record_closed_tabs(
    host: &PluginHost,
    cx: &mut App,
) -> (Rc<RefCell<Vec<SharedString>>>, Subscription) {
    let closed = Rc::new(RefCell::new(Vec::new()));
    let observed = Rc::clone(&closed);
    let listener = host.clone();
    let sub = cx.subscribe(&host.services().events(cx), move |_, event, cx| {
        if let HostEvent::TabClosed { tab_id } = event {
            assert!(listener.services().tab(tab_id, cx).is_none());
            observed.borrow_mut().push(tab_id.clone());
        }
    });
    (closed, sub)
}

#[gpui_kit::test]
fn tab_closed_event_fires_once(cx: &mut TestAppContext) {
    install_probe(cx);
    let Boot { state, .. } = boot(cx);
    let host = cx.read(|cx| state.read(cx).plugin_host(None));
    let (closed, _sub) = cx.update(|cx| record_closed_tabs(&host, cx));
    let [left, keep, right, popout, single] = cx.update(|cx| {
        std::array::from_fn(|_| {
            host.services().open_tab(
                "probe",
                NewTab {
                    zone: Some(DockZoneId::Left),
                    ..ProbeTabState::default().new_tab()
                },
                cx,
            )
        })
    });
    cx.update(|cx| {
        host.services().close_tab(&single, cx);
        host.services().close_tab(&single, cx);
        state.update(cx, |state, cx| {
            state.open_popout_tab(popout.to_string(), cx);
            let window = state
                .workspace()
                .popouts
                .values()
                .find(|window| window.tab_id.as_deref() == Some(popout.as_str()))
                .unwrap()
                .window_id
                .clone();
            state.close_popout(window.clone(), cx);
            state.close_popout(window, cx);
            let group = state.workspace().docks.locate(&keep).unwrap().group_id;
            state.close_tabs_to_right(&group, &keep, cx);
            state.request_close_other_dock_tabs(&keep, cx);

            state.move_tab(
                keep.to_string(),
                DockZoneId::Bottom,
                active_group_placement(),
                cx,
            );
            state.popout_bottom_dock(cx);
            let bottom = state
                .workspace()
                .bottom_dock_popped_out_window_id
                .clone()
                .unwrap();
            state.dock_back_popout(bottom, cx);
        });
    });
    assert_eq!(*closed.borrow(), [single, popout, right, left]);
    cx.read(|cx| assert!(host.services().tab(&keep, cx).is_some()));
}

#[gpui_kit::test]
fn workspace_tab_close_for_synced_and_settings_removals(cx: &mut TestAppContext) {
    install_probe(cx);
    let Boot { state, .. } = boot(cx);
    let host = cx.read(|cx| state.read(cx).plugin_host(None));
    let (closed, _sub) = cx.update(|cx| record_closed_tabs(&host, cx));
    let [synced, patched, kept] = cx.update(|cx| {
        std::array::from_fn(|_| {
            host.services()
                .open_tab("probe", ProbeTabState::default().new_tab(), cx)
        })
    });
    cx.update(|cx| {
        state.update(cx, |state, cx| {
            let mut workspace = state.workspace().clone();
            workspace.docks.remove(&synced);
            workspace.tabs.remove(synced.as_str()).unwrap();
            state.apply_synced_workspace(workspace.clone(), "remote", cx);
            state.apply_synced_workspace(workspace, "remote", cx);
        });
    });
    assert_eq!(closed.borrow().as_slice(), std::slice::from_ref(&synced));
    cx.read(|cx| {
        assert!(host.services().tab(&kept, cx).is_some());
        assert!(host.services().tab(&patched, cx).is_some());
    });

    cx.update(|cx| {
        state.update(cx, |state, cx| {
            let mut workspace = state.workspace().clone();
            workspace.docks.remove(&patched);
            workspace.tabs.remove(patched.as_str()).unwrap();
            state.patch_settings(
                SettingsPatch {
                    workspace: Some(Some(workspace)),
                    ..SettingsPatch::default()
                },
                cx,
            );
        });
    });
    assert_eq!(*closed.borrow(), [synced, patched]);
    cx.read(|cx| assert!(host.services().tab(&kept, cx).is_some()));
}

#[gpui_kit::test]
fn workspace_tab_close_for_sanitized_unknown_plugin(cx: &mut TestAppContext) {
    install_probe(cx);
    let Boot { state, .. } = boot(cx);
    let host = cx.read(|cx| state.read(cx).plugin_host(None));
    let (closed, _sub) = cx.update(|cx| record_closed_tabs(&host, cx));
    let id = cx.update(|cx| {
        host.services()
            .open_tab("probe", ProbeTabState::default().new_tab(), cx)
    });
    cx.update(|cx| {
        PluginRegistry::install(cx, builtin_plugins());
        state.update(cx, |state, cx| {
            let workspace = state.workspace().clone();
            state.apply_synced_workspace(workspace.clone(), "remote", cx);
            state.apply_synced_workspace(workspace, "remote", cx);
            state.workspace().validate().unwrap();
        });
    });
    assert_eq!(*closed.borrow(), [id]);
}

#[gpui_kit::test]
fn selection_library_and_cover_events_expose_updated_state(cx: &mut TestAppContext) {
    #[derive(Debug, PartialEq, Eq)]
    enum Change {
        Selection(Vec<i64>),
        Library(u64),
        Covers(u64),
    }

    let Boot { state, .. } = boot(cx);
    let ids = seed_tracks(&state, cx);
    let [a, b] = [ids[0], ids[1]];
    let changes = Rc::new(RefCell::new(Vec::new()));
    let (revision, tick, _sub) = cx.update(|cx| {
        let snapshot = state.read(cx);
        let revision = snapshot.library_revision();
        let tick = snapshot.cover_tick().read(cx).0;
        let host = snapshot.plugin_host(None);
        let observed = Rc::clone(&changes);
        let state = state.clone();
        let sub = cx.subscribe(&host.services().events(cx), move |_, event, cx| {
            let state = state.read(cx);
            let change = match event {
                HostEvent::SelectionChanged => {
                    let selection = state.selection_slice().read(cx);
                    Change::Selection(selection.selected_track_ids().to_vec())
                }
                HostEvent::LibraryChanged { revision } => {
                    assert_eq!(*revision, state.library_revision());
                    Change::Library(*revision)
                }
                HostEvent::CoversChanged => Change::Covers(state.cover_tick().read(cx).0),
                _ => return,
            };
            observed.borrow_mut().push(change);
        });
        (revision, tick, sub)
    });
    cx.update(|cx| {
        state.update(cx, |state, cx| {
            state.select_tracks(vec![a], cx);
            state.select_tracks(vec![a], cx);
            state.reload_tracks(cx);
            state.reload_library(cx);
            let cover = image::Frame::new(image::RgbaImage::new(2, 2));
            let image = Arc::new(gpui_kit::RenderImage::new([cover]));
            state.seed_cover_image(a, None, image, cx);
            assert!(state.resolve_cover_image(b, None, cx).is_none());
        });
    });
    cx.run_until_parked();
    assert_eq!(
        *changes.borrow(),
        [
            Change::Selection(vec![a]),
            Change::Library(revision + 1),
            Change::Covers(tick + 1),
            Change::Covers(tick + 2),
        ]
    );
}

#[gpui_kit::test]
fn notify_plugin_settings_changed_broadcasts_plugin_event(cx: &mut TestAppContext) {
    let Boot { state, .. } = boot(cx);
    let host = cx.read(|cx| state.read(cx).plugin_host(None));
    let seen = Rc::new(RefCell::new(Vec::new()));
    let observed = Rc::clone(&seen);
    let _sub = cx.update(|cx| {
        cx.subscribe(&host.services().events(cx), move |_, event, _| {
            if let HostEvent::PluginSettingsChanged { plugin } = event {
                observed.borrow_mut().push(*plugin);
            }
        })
    });
    cx.update(|cx| host.services().notify_plugin_settings_changed("lyrics", cx));
    assert_eq!(*seen.borrow(), vec!["lyrics"]);
}

#[gpui_kit::test]
fn command_center_runs_plugin_command(cx: &mut TestAppContext) {
    let probe = install_probe(cx);
    let Boot { window, state, .. } = boot(cx);
    let ids = seed_tracks(&state, cx);
    cx.update_window(window, |_, window, cx| {
        state.update(cx, |state, cx| state.select_tracks(vec![ids[0]], cx));
        window.render_frame(cx);
        window.press(
            if cfg!(target_os = "macos") {
                "cmd-k"
            } else {
                "ctrl-k"
            },
            cx,
        );
        window.render_frame(cx);
        assert!(window.find("command-center-input").visible());
    })
    .unwrap();
    cx.update_window(window, |_, window, cx| window.input("ping", cx))
        .unwrap();
    let worklist = cx
        .update_window(window, |_, window, cx| {
            window.render_frame(cx);
            assert_eq!(state.read(cx).command_center_query(), "ping");
            assert!(window.find("command-item-0").visible());
            window.press("enter", cx);
            state.read(cx).active_worklist_id()
        })
        .unwrap();
    let calls = probe.calls.borrow();
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].0, "ping");
    assert_eq!(calls[0].1.track_ids, [ids[0]]);
    assert_eq!(calls[0].1.worklist_id, worklist);
    assert_eq!(calls[0].1.arg, None);
}

#[gpui_kit::test]
fn properties_opens_one_tab_per_file_and_one_per_set(cx: &mut TestAppContext) {
    let Boot { state, .. } = boot(cx);
    let ids = seed_tracks(&state, cx);
    let [a, b] = [ids[0], ids[1]];
    for track_ids in [vec![a], vec![a], vec![a, b], vec![b, a]] {
        cx.update(|cx| {
            state.update(cx, |state, cx| {
                let invocation = Invocation {
                    track_ids,
                    worklist_id: state.active_worklist_id(),
                    arg: None,
                };
                state.run_plugin_command("properties", "edit", invocation, None, cx);
            })
        });
    }
    cx.read(|cx| {
        let state = state.read(cx);
        let mut tabs: Vec<_> = state
            .workspace()
            .tabs
            .values()
            .filter_map(PropertiesTabState::from_record)
            .map(|tab| tab.track_ids)
            .collect();
        tabs.sort();
        assert_eq!(tabs, [vec![a], vec![a, b]]);
        assert_eq!(state.root_tab_ids(DockZoneId::Bottom).len(), 2);
    });
}

#[gpui_kit::test]
fn dirty_plugin_tab_still_guards_close_and_quit(cx: &mut TestAppContext) {
    let Boot { window, state, .. } = boot(cx);
    let id = cx.update(|cx| {
        state.update(cx, |state, cx| {
            state.set_bottom_height(380., cx);
            let track = sample_wav(&state.app().data_dir().join("draft.wav"), 1, "Alpha", 1000);
            seed_one_track(state, cx, track)
        })
    });
    cx.update_window(window, |_, window, cx| {
        window.render_frame(cx);
        window.right_click(format!("track-row-{id}"), cx);
        window.click("ctx-properties-edit", cx);
    })
    .unwrap();
    let tab = cx.read(|cx| {
        state
            .read(cx)
            .active_tab(DockZoneId::Bottom)
            .unwrap()
            .id
            .clone()
    });
    let title = format!("track-field-{tab}-TITLE");
    wait_until(cx, |cx| {
        cx.update_window(window, |_, window, cx| {
            window.render_frame(cx);
            window
                .try_find(title.clone())
                .is_some_and(|field| field.visible() && field.value() == Some("Alpha"))
        })
        .unwrap()
    });
    cx.update_window(window, |_, window, cx| {
        assert_ne!(window.find(title.clone()).disabled(), Some(true));
        window.click(title, cx);
    })
    .unwrap();
    edit_text(cx, window, " edited");
    cx.update_window(window, |_, window, cx| {
        assert!(state.read(cx).tab_dirty(&tab, cx));
        window.hover(format!("dock-tab-{tab}"), cx);
        window.click(format!("dock-tab-close-{tab}"), cx);
        assert!(window.find("dirty-tab-close-dialog").visible());
        window.click("dirty-tab-close-cancel", cx);
        state.update(cx, |state, cx| assert!(!state.request_quit(cx)));
        window.render_frame(cx);
        assert!(window.find("quit-guard-card").visible());
    })
    .unwrap();
}

#[gpui_kit::test]
fn removed_menu_actions_are_gone(cx: &mut TestAppContext) {
    assert_eq!(MenuAction::ALL.len(), 72);
    let Boot { window, state, .. } = boot(cx);
    let open_chat = cx.read(|cx| {
        let state = state.read(cx);
        let locale = state.locale();
        let copy = mm_i18n::menu_copy(locale);
        let menus = crate::menu::build_gpui_menus(state.menu_state(), cx);
        let edit = menus
            .iter()
            .find(|menu| menu.name.as_ref() == copy.edit)
            .unwrap();
        for (plugin, command, key) in [
            ("transcode", "open", "transcode.command.open"),
            ("properties", "edit", "properties.command.edit"),
        ] {
            assert!(edit.items.iter().any(|item| matches!(item,
                MenuItem::Action { name, action, .. }
                    if name.as_ref() == mm_i18n::t(locale, key)
                    && action.as_any().downcast_ref::<crate::actions::RunPluginCommand>()
                        .is_some_and(|action| action.plugin == plugin && action.command == command)
            )));
        }
        let view = menus
            .iter()
            .find(|menu| menu.name.as_ref() == copy.view)
            .unwrap();
        let plugins = view
            .items
            .iter()
            .find_map(|item| match item {
                MenuItem::Submenu(menu) if menu.name.as_ref() == copy.plugins => Some(menu),
                _ => None,
            })
            .unwrap();
        let commands: Vec<_> = plugins
            .items
            .iter()
            .filter_map(|item| match item {
                MenuItem::Action { action, .. } => {
                    action.as_any().downcast_ref::<crate::actions::OpenPlugin>()
                }
                _ => None,
            })
            .collect();
        assert_eq!(
            commands
                .iter()
                .map(|action| action.plugin.as_str())
                .collect::<Vec<_>>(),
            [
                "cover-viewer",
                "lyrics",
                "peak-meter",
                "spectrum",
                "oscilloscope",
                "spectrogram",
                "chat",
                "transcode",
            ]
        );
        commands
            .into_iter()
            .find(|action| action.plugin == "chat")
            .expect("chat menu action")
            .clone()
    });
    let ids = seed_tracks(&state, cx);
    let right_tabs = cx.read(|cx| state.read(cx).root_tab_ids(DockZoneId::Right).len());
    cx.update_window(window, |_, window, cx| {
        window.dispatch_action(Box::new(open_chat), cx);
    })
    .unwrap();
    cx.read(|cx| {
        assert_eq!(
            state.read(cx).root_tab_ids(DockZoneId::Right).len(),
            right_tabs + 1
        )
    });
    cx.update_window(window, |_, window, cx| {
        state.update(cx, |state, cx| state.select_tracks(ids[..2].to_vec(), cx));
        window.press(
            if cfg!(target_os = "macos") {
                "cmd-e"
            } else {
                "ctrl-e"
            },
            cx,
        );
    })
    .unwrap();
    cx.update_window(window, |_, window, cx| {
        let transcode = crate::actions::RunPluginCommand {
            plugin: "transcode".into(),
            command: "open".into(),
        };
        assert!(!window.bindings_for_action(&transcode).is_empty());
        window.press(
            if cfg!(target_os = "macos") {
                "cmd-t"
            } else {
                "ctrl-t"
            },
            cx,
        );
    })
    .unwrap();
    cx.read(|cx| {
        let state = state.read(cx);
        let bottom = state
            .active_tab(DockZoneId::Bottom)
            .and_then(PropertiesTabState::from_record)
            .unwrap();
        let right = state
            .active_tab(DockZoneId::Right)
            .expect("transcode shortcut activates the queue in the right dock");
        assert_eq!(bottom.track_ids, ids[..2]);
        assert_eq!(right.plugin, "transcode");
        assert_eq!(right.state["targetTrackIds"], serde_json::json!(ids[..2]));
        assert_eq!(state.root_tab_ids(DockZoneId::Right).len(), right_tabs + 2);
    });
}
