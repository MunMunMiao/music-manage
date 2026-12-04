use std::cell::Cell;
use std::future::Future;
use std::io::Read as _;
use std::path::Path;
use std::rc::Rc;

use base64::{Engine as _, engine::general_purpose::STANDARD};
use gpui_kit::{App, SharedString};
use mm_core::{RpcErrorCode, RpcErrorPayload, TrackRow};
use mm_plugin_api::{HostEvent, PluginHost};
use mm_ui_kit::components::{CoverArt, CoverSize};

pub(crate) fn read_cover_file(path: &Path) -> Option<(Vec<u8>, &'static str)> {
    let mut bytes = Vec::new();
    std::fs::File::open(path)
        .and_then(|file| file.take(16 * 1024 * 1024 + 1).read_to_end(&mut bytes))
        .ok()?;
    let mime = mm_media::detect_image_mime(&bytes)?;
    Some((bytes, mime))
}

pub(crate) fn encode_cover(bytes: &[u8]) -> String {
    STANDARD.encode(bytes)
}

pub(crate) fn cover_art(
    host: &PluginHost,
    row: Option<&TrackRow>,
    size: CoverSize,
    cleared: bool,
    cx: &mut App,
) -> CoverArt {
    let services = host.services();
    let id = row.map_or(0, |row| row.id);
    let visible = row.is_some_and(|row| row.has_cover) && !cleared;
    let image = visible
        .then(|| services.cover_thumbnail(id, row.and_then(|row| row.cover_hash.as_deref()), cx))
        .flatten();
    let title = row
        .and_then(|row| row.title.as_ref())
        .filter(|title| !title.is_empty())
        .cloned()
        .unwrap_or_else(|| host.t("library.table.untitled", cx));
    let art = CoverArt::new(id, image, size, services.theme(cx))
        .cleared(cleared)
        .label(title.clone());
    if row.is_none() {
        return art;
    }
    let subtitle = row
        .and_then(|row| row.artist.clone())
        .filter(|artist| !artist.is_empty());
    let label = host.t("shell.viewer.previewCover", cx);
    let host = host.clone();
    art.on_preview(label, visible, move |window, cx| {
        host.services()
            .open_cover_lightbox(id, title.clone(), subtitle.clone(), window, cx);
    })
}

/// Finish the receipt after unmount and allow draft updates only until the tab is retired.
pub(crate) fn spawn_write<T: Send + 'static>(
    host: &PluginHost,
    tab_id: SharedString,
    cx: &mut App,
    future: impl Future<Output = Result<T, RpcErrorPayload>> + Send + 'static,
    complete: impl FnOnce(&PluginHost, Result<T, RpcErrorPayload>, bool, &mut App) + 'static,
) {
    let host = host.clone();
    let retired = Rc::new(Cell::new(false));
    let events = host.services().events(cx);
    let retirement = cx.subscribe(&events, {
        let retired = retired.clone();
        let id = tab_id.clone();
        move |_, event, _| {
            if matches!(event, HostEvent::TabClosed { tab_id } if tab_id == &id) {
                retired.set(true);
            }
        }
    });
    host.services().begin_long_task(&tab_id, cx);
    let worker = host.services().tokio(cx).spawn(future);
    cx.spawn(async move |cx| {
        let result = worker.await.unwrap_or_else(|error| {
            Err(RpcErrorPayload::new(
                RpcErrorCode::Internal,
                error.to_string(),
                None,
            ))
        });
        cx.update(|cx| {
            complete(&host, result, !retired.get(), cx);
            host.services().end_long_task(&tab_id, cx);
        });
        drop(retirement);
    })
    .detach();
}
