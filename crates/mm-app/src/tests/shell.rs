use std::sync::{Arc, Mutex};
use std::time::Duration;

use mm_core::{
    BackendEvent, DockZoneId, Locale, PopoutWindowKind, PopoutWindowState, RpcErrorCode,
    TabLocation, TabRecord, WindowBounds, WorkspaceState,
};
use serde_json::json;

use crate::{
    AppServiceConfig, DesktopShellHooks, HeadlessDesktopShellHooks, PopoutOpenParams,
    PopoutWindowHandle, PopoutWindowHooks, PopoutWindowManager, PopoutWindowManagerDeps,
    ProductionDesktopShellHooks, QuitGuard, apply_dock_back_to_workspace,
    dispatch_external_auth_url_with, is_safe_external_url,
};

use super::support::open_app;

#[test]
fn external_urls_allow_https_and_loopback_http_only() {
    assert!(is_safe_external_url("https://example.com/path"));
    assert!(is_safe_external_url("https://EXAMPLE.com"));
    assert!(is_safe_external_url("http://127.0.0.1:9/callback"));
    assert!(is_safe_external_url("http://LOCALHOST/oauth"));
    assert!(is_safe_external_url("http://[::1]/cb"));
    assert!(!is_safe_external_url("http://192.168.1.1/"));
    let local_url = url::Url::from_file_path(std::env::temp_dir().join("secret")).unwrap();
    assert!(!is_safe_external_url(local_url.as_str()));
    assert!(!is_safe_external_url("not a url"));
    assert!(!is_safe_external_url("javascript:alert(1)"));

    let production = ProductionDesktopShellHooks::default();
    let rejected = production
        .open_external_url("file:///etc/passwd")
        .unwrap_err();
    assert_eq!(rejected.code, RpcErrorCode::InvalidArgument);
    let remote = production
        .open_external_url("http://example.com")
        .unwrap_err();
    assert_eq!(remote.code, RpcErrorCode::InvalidArgument);
}

#[tokio::test]
async fn loopback_auto_follow_hits_callback_without_opening_a_browser() {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let hits = Arc::new(Mutex::new(0_u32));
    let hit_sink = hits.clone();
    tokio::spawn(async move {
        loop {
            let Ok((mut socket, _)) = listener.accept().await else {
                break;
            };
            let hit_sink = hit_sink.clone();
            tokio::spawn(async move {
                use tokio::io::{AsyncReadExt, AsyncWriteExt};
                let mut buf = [0_u8; 1024];
                let _ = socket.read(&mut buf).await;
                *hit_sink.lock().unwrap() += 1;
                let body = "ok";
                let raw = format!(
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = socket.write_all(raw.as_bytes()).await;
            });
        }
    });
    let url = format!("http://127.0.0.1:{port}/oauth/callback?code=1");
    assert!(url.starts_with("http://127.0.0.1:"));
    let opened = Arc::new(Mutex::new(false));
    let opened_flag = opened.clone();
    dispatch_external_auth_url_with(&url, true, move |_| {
        *opened_flag.lock().unwrap() = true;
        Ok(())
    })
    .unwrap();
    let deadline = tokio::time::Instant::now() + Duration::from_secs(2);
    while tokio::time::Instant::now() < deadline && *hits.lock().unwrap() == 0 {
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    assert_eq!(*hits.lock().unwrap(), 1);
    assert!(!*opened.lock().unwrap());
}

#[test]
fn open_creates_database_parent_directory() {
    let root = tempfile::tempdir().unwrap();
    let mut config = AppServiceConfig::for_testing(root.path().join("data"));
    let db = root.path().join("nested").join("library.db");
    config.db_path = Some(db.clone());
    crate::AppService::open(config).unwrap();
    assert!(db.is_file());
}

#[test]
fn library_change_invalidates_covers_only_for_edit_and_undo() {
    let test = open_app();
    let entry = test.dir.path().join("cache/covers").join("cover-42-1-1");
    std::fs::create_dir_all(&entry).unwrap();
    std::fs::write(entry.join("original"), b"img").unwrap();
    test.app
        .library_changed(mm_core::LibraryChangeReason::Worklists, vec![42]);
    assert!(entry.exists());
    test.app
        .library_changed(mm_core::LibraryChangeReason::Edit, vec![42]);
    assert!(!entry.exists());
    std::fs::create_dir_all(&entry).unwrap();
    test.app
        .library_changed(mm_core::LibraryChangeReason::Undo, vec![42]);
    assert!(!entry.exists());
}

#[tokio::test]
async fn quit_guard_acks_confirms_and_times_out() {
    let guard = QuitGuard::new();
    assert!(!guard.is_active());
    assert!(!guard.request_quit(|_| {}, |_| {}, Duration::from_secs(1)));
    guard.set_active(true);
    assert!(guard.is_active());

    let prompted = Arc::new(Mutex::new(None::<String>));
    let prompt_slot = Arc::clone(&prompted);
    let (allow_tx, allow_rx) = std::sync::mpsc::channel::<String>();
    assert!(guard.request_quit(
        move |id| *prompt_slot.lock().expect("prompt") = Some(id.to_owned()),
        {
            let allow_tx = allow_tx.clone();
            move |id| {
                let _ = allow_tx.send(id.to_owned());
            }
        },
        Duration::from_millis(50),
    ));
    assert!(guard.request_quit(|_| {}, |_| {}, Duration::from_secs(1)));
    let request_id = prompted.lock().expect("prompt").clone().expect("id");
    assert!(guard.ack(&request_id));
    assert!(!guard.ack("other"));
    tokio::time::sleep(Duration::from_millis(90)).await;
    assert!(allow_rx.try_recv().is_err());
    assert!(guard.confirm(&request_id, false));
    assert!(allow_rx.try_recv().is_err());
    assert!(!guard.confirm(&request_id, true));

    let prompted = Arc::new(Mutex::new(None::<String>));
    let prompt_slot = Arc::clone(&prompted);
    let (allow_tx, allow_rx) = std::sync::mpsc::channel::<String>();
    assert!(guard.request_quit(
        move |id| *prompt_slot.lock().expect("prompt") = Some(id.to_owned()),
        move |id| {
            let _ = allow_tx.send(id.to_owned());
        },
        Duration::from_millis(40),
    ));
    let timed = tokio::task::spawn_blocking(move || {
        allow_rx
            .recv_timeout(Duration::from_secs(2))
            .expect("auto allow")
    })
    .await
    .expect("join");
    assert_eq!(timed, prompted.lock().expect("prompt").clone().unwrap());
    assert!(!guard.request_quit(|_| {}, |_| {}, Duration::from_millis(20)));

    guard.set_active(false);
    assert!(!guard.is_active());
    guard.set_active(true);
    let prompted = Arc::new(Mutex::new(None::<String>));
    let prompt_slot = Arc::clone(&prompted);
    assert!(guard.request_quit(
        move |id| *prompt_slot.lock().expect("prompt") = Some(id.to_owned()),
        |_| {},
        Duration::from_secs(5),
    ));
    let request_id = prompted.lock().expect("prompt").clone().unwrap();
    assert!(guard.confirm(&request_id, true));
    guard.dispose();
    assert!(!guard.is_active());
    assert!(!guard.confirm(&request_id, true));
}

#[test]
fn quit_guard_thread_fallback_auto_allows() {
    let done = std::thread::spawn(|| {
        let guard = QuitGuard::new();
        guard.set_active(true);
        let (tx, rx) = std::sync::mpsc::channel();
        assert!(guard.request_quit(
            |_| {},
            move |_| {
                let _ = tx.send(());
            },
            Duration::from_millis(40),
        ));
        rx.recv_timeout(Duration::from_secs(2))
            .expect("thread timeout");
    });
    done.join().expect("thread");
}

#[tokio::test]
async fn popout_manager_docks_back_and_shell_records_windows() {
    let broadcasts = Arc::new(Mutex::new(Vec::<BackendEvent>::new()));
    let dock_backs = Arc::new(Mutex::new(Vec::<String>::new()));
    let focused = Arc::new(Mutex::new(Vec::<String>::new()));
    let hooks = Arc::new(Mutex::new(std::collections::HashMap::<
        String,
        PopoutWindowHooks,
    >::new()));
    let closed = Arc::new(Mutex::new(Vec::<String>::new()));
    let manager = PopoutWindowManager::new(PopoutWindowManagerDeps {
        create_window: {
            let hooks = Arc::clone(&hooks);
            let closed = Arc::clone(&closed);
            let focused = Arc::clone(&focused);
            Arc::new(move |params, window_hooks| {
                hooks
                    .lock()
                    .expect("hooks")
                    .insert(params.window_id.clone(), window_hooks.clone());
                let window_id = params.window_id.clone();
                let closed_flag = Arc::clone(&closed);
                let focused_log = Arc::clone(&focused);
                let focus_id = window_id.clone();
                Ok(PopoutWindowHandle {
                    is_destroyed: Arc::new({
                        let closed_flag = Arc::clone(&closed_flag);
                        let window_id = window_id.clone();
                        move || {
                            closed_flag
                                .lock()
                                .expect("closed")
                                .iter()
                                .any(|id| id == &window_id)
                        }
                    }),
                    is_minimized: None,
                    restore: None,
                    focus: Arc::new(move || {
                        focused_log.lock().expect("focus").push(focus_id.clone());
                    }),
                    close: Arc::new(move || {
                        closed_flag.lock().expect("closed").push(window_id.clone());
                        (window_hooks.on_destroyed)();
                    }),
                })
            })
        },
        get_main_window: {
            let focused = Arc::clone(&focused);
            Arc::new(move || {
                let focused = Arc::clone(&focused);
                Some(PopoutWindowHandle {
                    is_destroyed: Arc::new(|| false),
                    is_minimized: None,
                    restore: None,
                    focus: Arc::new(move || {
                        focused.lock().expect("focus").push("main".into());
                    }),
                    close: Arc::new(|| {}),
                })
            })
        },
        broadcast: {
            let broadcasts = Arc::clone(&broadcasts);
            Arc::new(move |event| broadcasts.lock().expect("events").push(event))
        },
        on_dock_back: {
            let dock_backs = Arc::clone(&dock_backs);
            Arc::new(move |window_id| dock_backs.lock().expect("dock").push(window_id.to_owned()))
        },
        on_bounds_updated: None,
    });

    let params = PopoutOpenParams {
        window_id: "win-1".into(),
        kind: PopoutWindowKind::Tab,
        tab_id: Some("tab-1".into()),
        origin_dock: DockZoneId::Right,
        title: "Chat".into(),
        bounds: None,
    };
    manager.open_popout(params.clone()).unwrap();
    assert_eq!(manager.open_window_ids(), vec!["win-1".to_owned()]);
    manager.open_popout(params).unwrap();
    assert!(
        focused
            .lock()
            .expect("focus")
            .iter()
            .any(|id| id == "win-1")
    );
    hooks
        .lock()
        .expect("hooks")
        .get("win-1")
        .unwrap()
        .on_bounds_changed
        .as_ref()(WindowBounds {
        x: 10,
        y: 20,
        width: 520,
        height: 640,
    });
    hooks
        .lock()
        .expect("hooks")
        .get("win-1")
        .unwrap()
        .on_closed_by_user
        .as_ref()();
    assert_eq!(
        dock_backs.lock().expect("dock").clone(),
        vec!["win-1".to_owned()]
    );
    assert!(focused.lock().expect("focus").iter().any(|id| id == "main"));

    manager
        .open_popout(PopoutOpenParams {
            window_id: "win-2".into(),
            kind: PopoutWindowKind::BottomDock,
            tab_id: None,
            origin_dock: DockZoneId::Bottom,
            title: "Bottom".into(),
            bounds: None,
        })
        .unwrap();
    manager.close_popout("win-2");
    assert_eq!(
        dock_backs.lock().expect("dock").clone(),
        vec!["win-1".to_owned()]
    );

    manager
        .open_popout(PopoutOpenParams {
            window_id: "win-3".into(),
            kind: PopoutWindowKind::Tab,
            tab_id: Some("tab-3".into()),
            origin_dock: DockZoneId::Left,
            title: "Transcode".into(),
            bounds: None,
        })
        .unwrap();
    manager.dock_back("win-3");
    assert_eq!(
        dock_backs.lock().expect("dock").clone(),
        vec!["win-1".to_owned(), "win-3".to_owned()]
    );
    manager.sync_workspace(WorkspaceState::default(), "win-3");
    assert!(broadcasts.lock().expect("events").iter().any(|event| {
        matches!(event, BackendEvent::WorkspaceChanged(payload) if payload.sender_window_id == "win-3")
    }));

    let mut workspace = WorkspaceState::default();
    workspace.tabs.insert(
        "t1".into(),
        TabRecord {
            id: "t1".into(),
            plugin: "chat".into(),
            title: Some("Chat 1".into()),
            state: json!({}),
        },
    );
    workspace.popouts.insert(
        "wTab".into(),
        PopoutWindowState {
            window_id: "wTab".into(),
            kind: PopoutWindowKind::Tab,
            tab_id: Some("t1".into()),
            origin_dock: DockZoneId::Right,
            bounds: None,
        },
    );
    workspace.popouts.insert(
        "wBot".into(),
        PopoutWindowState {
            window_id: "wBot".into(),
            kind: PopoutWindowKind::BottomDock,
            tab_id: None,
            origin_dock: DockZoneId::Bottom,
            bounds: None,
        },
    );
    workspace.bottom_dock_popped_out_window_id = Some("wBot".into());
    let after_tab = apply_dock_back_to_workspace(&workspace, "wTab", "restored");
    assert_eq!(
        after_tab.docks.locate("t1"),
        Some(TabLocation {
            zone: DockZoneId::Right,
            group_id: "restored".into(),
            index: 0
        })
    );
    assert_eq!(
        after_tab.docks.right.active_group_id.as_deref(),
        Some("restored")
    );
    assert!(!after_tab.popouts.contains_key("wTab"));
    let after_bottom = apply_dock_back_to_workspace(&after_tab, "wBot", "unused");
    assert!(after_bottom.bottom_dock_popped_out_window_id.is_none());
    assert!(after_bottom.docks.bottom.open);
    assert_eq!(
        apply_dock_back_to_workspace(&after_bottom, "missing", "unused")
            .popouts
            .len(),
        after_bottom.popouts.len()
    );
    manager.close_all();

    let minimized = Arc::new(Mutex::new(true));
    let restored = Arc::new(Mutex::new(0_i32));
    let focused_count = Arc::new(Mutex::new(0_i32));
    let events = Arc::new(Mutex::new(Vec::new()));
    let locator = PopoutWindowManager::new(PopoutWindowManagerDeps {
        create_window: Arc::new(|_, _| {
            Ok(PopoutWindowHandle {
                is_destroyed: Arc::new(|| false),
                is_minimized: None,
                restore: None,
                focus: Arc::new(|| {}),
                close: Arc::new(|| {}),
            })
        }),
        get_main_window: {
            let minimized = Arc::clone(&minimized);
            let restored = Arc::clone(&restored);
            let focused_count = Arc::clone(&focused_count);
            Arc::new(move || {
                let minimized = Arc::clone(&minimized);
                let minimized_restore = Arc::clone(&minimized);
                let restored = Arc::clone(&restored);
                let focused_count = Arc::clone(&focused_count);
                Some(PopoutWindowHandle {
                    is_destroyed: Arc::new(|| false),
                    is_minimized: Some(Arc::new(move || *minimized.lock().expect("min"))),
                    restore: Some(Arc::new(move || {
                        *minimized_restore.lock().expect("min") = false;
                        *restored.lock().expect("restore") += 1;
                    })),
                    focus: Arc::new(move || *focused_count.lock().expect("focus") += 1),
                    close: Arc::new(|| {}),
                })
            })
        },
        broadcast: {
            let events = Arc::clone(&events);
            Arc::new(move |event| events.lock().expect("events").push(event))
        },
        on_dock_back: Arc::new(|_| {}),
        on_bounds_updated: None,
    });
    locator.locate_track(42, Some(3));
    assert_eq!(*restored.lock().expect("restore"), 1);
    assert!(!*minimized.lock().expect("min"));
    assert_eq!(*focused_count.lock().expect("focus"), 1);
    locator.locate_track(7, None);
    assert_eq!(*restored.lock().expect("restore"), 1);
    assert_eq!(*focused_count.lock().expect("focus"), 2);
    match &events.lock().expect("events")[1] {
        BackendEvent::WindowsLocateTrack(payload) => {
            assert_eq!(payload.track_id, 7);
            assert!(payload.worklist_id.is_none());
        }
        other => panic!("unexpected {other:?}"),
    }

    let test = open_app();
    test.app
        .dispatch("app.revealDataDir", json!({}))
        .await
        .unwrap();
    test.app
        .dispatch("app.revealLogsDir", json!({}))
        .await
        .unwrap();
    test.app
        .dispatch(
            "windows.openPopout",
            json!({
                "windowId": "pop",
                "kind": "tab",
                "tabId": "t",
                "originDock": "right",
                "title": "Chat"
            }),
        )
        .await
        .unwrap();
    test.app
        .dispatch("windows.dockBack", json!({"windowId": "pop"}))
        .await
        .unwrap();
    test.app
        .dispatch("windows.closePopout", json!({"windowId": "pop"}))
        .await
        .unwrap();
    test.app
        .dispatch(
            "windows.syncWorkspace",
            json!({
                "workspace": WorkspaceState::default(),
                "senderWindowId": "main"
            }),
        )
        .await
        .unwrap();
    test.app
        .dispatch(
            "windows.openImageViewer",
            json!({"src": "mm-media://cover/1", "title": "Cover"}),
        )
        .await
        .unwrap();
    test.app
        .dispatch("windows.closeImageViewer", json!({}))
        .await
        .unwrap();
    test.app
        .dispatch(
            "windows.locateTrack",
            json!({"trackId": 4, "worklistId": 1}),
        )
        .await
        .unwrap();
    let log = test.hooks.log();
    assert_eq!(log.revealed_paths.len(), 2);
    assert_eq!(log.opened_popouts.len(), 1);
    assert_eq!(log.docked_back, vec!["pop".to_owned()]);
    assert_eq!(log.closed_popouts, vec!["pop".to_owned()]);
    assert_eq!(log.synced_workspaces.len(), 1);
    assert_eq!(log.opened_image_viewers.len(), 1);
    assert_eq!(log.image_viewer_closes, 1);
    assert_eq!(log.located_tracks, vec![(4, Some(1))]);

    let headless = HeadlessDesktopShellHooks::default();
    headless.set_fail_reveal(true);
    assert!(
        headless
            .reveal_in_file_manager(std::path::Path::new("/tmp"))
            .is_err()
    );
    headless.set_open_image_viewer_result(false);
    let opened = headless
        .open_image_viewer(&mm_core::OpenImageViewerInput {
            src: "a".into(),
            title: "b".into(),
            subtitle: None,
            locale: None,
        })
        .unwrap();
    assert!(!opened.opened);
}

#[tokio::test]
async fn settings_set_validates_workspace_and_preserves_opaque_plugin_state() {
    let test = open_app();
    let mut workspace = json!(WorkspaceState::default());
    workspace["docks"]["right"]["activeGroupId"] = json!("group");
    workspace["docks"]["right"]["root"] = json!({
        "type":"group", "id":"group", "tabIds":["tab"], "activeTabId":"tab"
    });
    workspace["tabs"]["tab"] = json!({
        "id":"tab", "plugin":"example", "title":null, "state":{"size":0.5,"trackIds":[-1]}
    });
    let mut invalid = workspace.clone();
    invalid["docks"]["right"]["root"]["tabIds"] = json!(["tab", "tab"]);
    assert!(
        test.app
            .dispatch(
                "settings.set",
                json!({"locale":"zh-Hans", "workspace": invalid})
            )
            .await
            .is_err()
    );
    assert_eq!(
        test.app.dispatch("settings.get", json!({})).await.unwrap()["locale"],
        "en-US"
    );
    let updated = test
        .app
        .dispatch(
            "settings.set",
            json!({"locale":"zh-Hans", "workspace": workspace}),
        )
        .await
        .unwrap();
    assert_eq!(updated["locale"], "zh-Hans");
    assert_eq!(updated["workspace"], workspace);
    assert_eq!(
        test.app.dispatch("settings.get", json!({})).await.unwrap()["workspace"],
        updated["workspace"]
    );
    assert!(
        test.app
            .dispatch(
                "windows.syncWorkspace",
                json!({
                    "workspace": workspace, "senderWindowId": "main",
                })
            )
            .await
            .is_ok()
    );

    test.app
        .db()
        .with_conn(|conn| {
            conn.execute_batch(
                "CREATE TEMP TRIGGER deny_workspace BEFORE UPDATE ON settings
            WHEN NEW.key = 'workspace' BEGIN SELECT RAISE(ABORT, 'fixture workspace denial'); END;",
            )?;
            Ok(())
        })
        .unwrap();
    assert!(
        test.app
            .dispatch(
                "settings.set",
                json!({"locale":"en-US","workspace":workspace})
            )
            .await
            .is_err()
    );
    assert_eq!(
        test.app.dispatch("settings.get", json!({})).await.unwrap()["locale"],
        "zh-Hans"
    );
    test.app
        .db()
        .with_conn(|conn| {
            conn.execute_batch("DROP TRIGGER deny_workspace")?;
            Ok(())
        })
        .unwrap();

    let reset_locale = test
        .app
        .dispatch("settings.reset", json!({"keys":["locale"]}))
        .await
        .unwrap();
    assert_eq!(reset_locale["workspace"], updated["workspace"]);
    assert_eq!(
        test.app
            .dispatch("settings.reset", json!({"keys":["workspace"]}))
            .await
            .unwrap()["workspace"],
        json!(WorkspaceState::default())
    );
    workspace["docks"]["right"]["size"] = json!(139);
    assert!(
        test.app
            .dispatch("settings.set", json!({"workspace": workspace}))
            .await
            .is_err()
    );
    workspace["docks"]["right"]["size"] = json!(360);
    workspace["tabs"]["tab"]["id"] = json!("");
    assert!(
        test.app
            .dispatch("settings.set", json!({"workspace": workspace}))
            .await
            .is_err()
    );
}

#[tokio::test]
async fn image_viewer_rpc_accepts_safe_sources_and_rejects_paths_before_callbacks() {
    let test = open_app();
    let image = test.dir.path().join("sample image.PNG");
    let fake = test.dir.path().join("pretend.png");
    std::fs::write(&image, super::support::TINY_PNG).unwrap();
    std::fs::write(&fake, b"not a PNG").unwrap();
    for src in [
        "mm-media://cover/1?version=abc".to_owned(),
        "data:image/png;base64,iVBORw0KGgo=".to_owned(),
        "data:image/jpeg;base64,/9j/".to_owned(),
        "data:image/jpg;base64,/9j/".to_owned(),
        "data:image/webp;base64,UklGRg==".to_owned(),
        "data:image/gif;base64,R0lGODlh".to_owned(),
        "DATA:IMAGE/BMP,%42%4D".to_owned(),
        url::Url::from_file_path(&image).unwrap().to_string(),
        image.to_string_lossy().into_owned(),
    ] {
        assert_eq!(
            test.app
                .dispatch(
                    "windows.openImageViewer",
                    json!({"src":src,"title":"Cover"})
                )
                .await
                .unwrap(),
            json!({"opened":true})
        );
    }
    for src in [
        "file://external.example/cover.png".to_owned(),
        "https://example.com/image.png".to_owned(),
        "javascript:alert(1)".to_owned(),
        "data:text/html,<script>alert(1)</script>".to_owned(),
        "data:image/svg+xml,%3Csvg%2F%3E".to_owned(),
        "data:image/tiff;base64,SUk=".to_owned(),
        "data:image/;base64,iVBORw0KGgo=".to_owned(),
        "data:image/png;base64,".to_owned(),
        "data:image/png;base64,!invalid".to_owned(),
        "mm-media://audio/1".to_owned(),
        "mm-media://cover/1/../../2".to_owned(),
        "mm-media://cover/1%2F2".to_owned(),
        "mm-media://cover/9007199254740992".to_owned(),
        fake.to_string_lossy().into_owned(),
        format!("{}/../sample image.PNG", test.dir.path().display()),
    ] {
        let err = test
            .app
            .dispatch(
                "windows.openImageViewer",
                json!({"src":src,"title":"Cover"}),
            )
            .await
            .unwrap_err();
        assert_eq!(err.code, mm_core::RpcErrorCode::InvalidArgument, "{src}");
    }
    #[cfg(unix)]
    {
        let linked = test.dir.path().join("link.png");
        std::os::unix::fs::symlink(&image, &linked).unwrap();
        assert!(
            test.app
                .dispatch(
                    "windows.openImageViewer",
                    json!({"src":linked,"title":"Linked"})
                )
                .await
                .is_err()
        );
    }
    assert_eq!(test.hooks.log().opened_image_viewers.len(), 9);
}

#[test]
fn image_viewer_caps_image_data_url_size() {
    let prefix = "data:image/png;base64,";
    let mut src = format!("{prefix}{}", "A".repeat(16 * 1024 * 1024 - prefix.len()));
    assert!(crate::shell::validate_image_source(&src).is_ok());
    src.push('A');
    assert!(crate::shell::validate_image_source(&src).is_err());
}

#[test]
fn production_shell_validates_before_running_custom_hooks() {
    use std::path::Path;

    let hooks = crate::ProductionDesktopShellHooks::default()
        .with_open_external_url(|_| panic!("unsafe URL reached shell callback"))
        .with_reveal(|_| panic!("unsafe path reached shell callback"));
    assert!(!is_safe_external_url("https://username:secret@example.com"));
    assert!(!is_safe_external_url("https://example.com/\n"));
    let file_url = url::Url::from_file_path(std::env::temp_dir().join("secret")).unwrap();
    assert!(hooks.open_external_url(file_url.as_str()).is_err());
    assert!(
        hooks
            .reveal_in_file_manager(Path::new("relative.mp3"))
            .is_err()
    );
    assert!(
        hooks
            .reveal_in_file_manager(&std::env::temp_dir().join("..").join("music-manage"))
            .is_err()
    );
}

#[tokio::test]
async fn image_viewer_show_follows_open_result_and_settings_locale() {
    let test = open_app();
    test.app
        .dispatch("settings.set", json!({"locale": "zh-Hans"}))
        .await
        .unwrap();
    let mut events = test.app.subscribe_events();

    test.hooks.set_open_image_viewer_result(false);
    let closed = test
        .app
        .dispatch(
            "windows.openImageViewer",
            json!({
                "src": "mm-media://cover/1",
                "title": "Cover",
                "subtitle": "Hidden"
            }),
        )
        .await
        .unwrap();
    assert_eq!(closed, json!({"opened": false}));
    assert!(events.try_recv().is_err());

    test.hooks.set_open_image_viewer_result(true);
    let opened = test
        .app
        .dispatch(
            "windows.openImageViewer",
            json!({
                "src": "mm-media://cover/2",
                "title": "Cover",
                "subtitle": ""
            }),
        )
        .await
        .unwrap();
    assert_eq!(opened, json!({"opened": true}));
    match events.try_recv().expect("image show") {
        BackendEvent::ImageViewerShow(payload) => {
            assert_eq!(payload.subtitle, None);
            assert_eq!(payload.locale, Some(Locale::ZhHans));
            assert_eq!(payload.vibrancy, None);
        }
        other => panic!("unexpected {other:?}"),
    }

    let explicit = test
        .app
        .dispatch(
            "windows.openImageViewer",
            json!({
                "src": "mm-media://cover/3",
                "title": "Cover",
                "subtitle": "Detail",
                "locale": "en-US"
            }),
        )
        .await
        .unwrap();
    assert_eq!(explicit, json!({"opened": true}));
    match events.try_recv().expect("explicit image show") {
        BackendEvent::ImageViewerShow(payload) => {
            assert_eq!(payload.subtitle, Some("Detail".to_owned()));
            assert_eq!(payload.locale, Some(Locale::EnUs));
        }
        other => panic!("unexpected {other:?}"),
    }
}
