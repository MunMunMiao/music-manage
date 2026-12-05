//! Synchronous library queries shared by reloads, locate, and playback queues.

use super::*;

pub(super) fn default_worklist_id(worklists: &[WorklistSummary]) -> Option<i64> {
    worklists
        .iter()
        .find(|worklist| worklist.is_default)
        .or_else(|| worklists.first())
        .map(|worklist| worklist.id)
}

pub(super) fn load_track_query(
    app: &AppService,
    mut query: LibraryQuery,
    plan: ReloadPlan,
) -> TrackReload {
    let ReloadPlan {
        reload_library,
        locate,
        playing_id,
        summarize,
        counts,
    } = plan;
    let planned_worklist = query.worklist_id;
    let worklists = if reload_library || locate.is_some() {
        app.list_worklists().ok()
    } else {
        None
    };
    if let Some(worklists) = &worklists
        && !worklists
            .iter()
            .any(|list| Some(list.id) == query.worklist_id)
    {
        query.worklist_id = default_worklist_id(worklists);
        query.offset = Some(0);
    }
    let page = if let Some(locate) = locate {
        let memberships = app
            .track_worklists(&rv_core::TrackWorklistsParams {
                track_id: locate.id,
            })
            .map(|result| result.worklist_ids)
            .unwrap_or_default();
        let worklist = locate
            .worklist_id
            .filter(|id| memberships.contains(id))
            .or_else(|| query.worklist_id.filter(|id| memberships.contains(id)))
            .or_else(|| memberships.first().copied());
        if worklist.is_some() && worklist != query.worklist_id {
            query.worklist_id = worklist;
            query.offset = Some(0);
        }
        query_located_track(app, &mut query, locate.id)
    } else {
        query_tracks_for_table(app, &query)
    };
    let selection = match (locate, summarize) {
        (Some(locate), _) => Some(
            app.selection_summary(&[locate.id])
                .unwrap_or_else(|_| empty_summary()),
        ),
        (None, Some(ids)) => Some(
            app.selection_summary(&ids)
                .unwrap_or_else(|_| empty_summary()),
        ),
        (None, None) => None,
    };
    let playing_track = reload_library
        .then(|| query_playing_track(app, playing_id, &page))
        .flatten();
    let (counts, overview) = if counts || query.worklist_id != planned_worklist {
        let params = WorklistIdParams {
            worklist_id: query.worklist_id,
        };
        (app.view_counts(&params).ok(), app.overview(&params).ok())
    } else {
        (None, None)
    };
    TrackReload {
        query,
        worklists,
        roots: reload_library.then(|| app.list_roots().ok()).flatten(),
        page: page.map(PreparedPage::new),
        playing_id,
        playing_track,
        counts,
        overview,
        selection,
    }
}

pub(super) fn query_playing_track(
    app: &AppService,
    playing_id: Option<i64>,
    page: &Result<LibraryPage, rv_core::RpcErrorPayload>,
) -> Option<TrackRow> {
    let id = playing_id?;
    page.as_ref()
        .ok()
        .and_then(|page| page.rows.iter().find(|row| row.id == id).cloned())
        .or_else(|| get_track_row(app, id))
}

pub(super) fn get_track_row(app: &AppService, id: i64) -> Option<TrackRow> {
    app.get_tracks_with_options(
        &TrackIdsParams { ids: vec![id] },
        TrackQueryOptions::table(),
    )
    .ok()?
    .pop()
    .map(|detail| detail.row)
}

pub(super) fn query_tracks_for_table(
    app: &AppService,
    query: &LibraryQuery,
) -> Result<LibraryPage, rv_core::RpcErrorPayload> {
    if query.offset.unwrap_or(0) > 0 || query.limit.is_some_and(|limit| limit < MAX_QUERY_LIMIT) {
        return app.query_tracks(query);
    }
    query_all_table_tracks(app, query)
}

pub(crate) fn query_all_table_tracks(
    app: &AppService,
    query: &LibraryQuery,
) -> Result<LibraryPage, rv_core::RpcErrorPayload> {
    let mut batch_query = query.clone();
    batch_query.limit = Some(MAX_TABLE_QUERY_LIMIT);
    batch_query.offset = Some(0);
    let first = app.query_tracks_table(&batch_query)?;
    if first.rows.is_empty()
        || first.rows.len() as i64 >= first.total
        || (first.rows.len() as i64) < MAX_TABLE_QUERY_LIMIT
    {
        return Ok(first);
    }
    let mut total = first.total;
    let cap = total.clamp(0, 1_000_000) as usize;
    let mut rows = Vec::with_capacity(cap);
    let mut seen = i64_set_with_capacity(cap);
    for row in first.rows {
        if seen.insert(row.id) {
            rows.push(row);
        }
    }
    let mut offset = rows.len() as i64;
    while (rows.len() as i64) < total {
        batch_query.offset = Some(offset);
        let page = app.query_tracks_table(&batch_query)?;
        total = page.total;
        if page.rows.is_empty() {
            break;
        }
        let batch_len = page.rows.len() as i64;
        let mut added = false;
        for row in page.rows {
            if seen.insert(row.id) {
                rows.push(row);
                added = true;
            }
        }
        offset += batch_len;
        if !added || batch_len < MAX_TABLE_QUERY_LIMIT {
            break;
        }
    }
    Ok(LibraryPage {
        rows,
        total: total.max(0),
    })
}

fn query_located_track(
    app: &AppService,
    query: &mut LibraryQuery,
    track_id: i64,
) -> Result<LibraryPage, rv_core::RpcErrorPayload> {
    let contains_track = |page: &LibraryPage| page.rows.iter().any(|row| row.id == track_id);
    let mut page = query_tracks_for_table(app, query)?;
    if !contains_track(&page)
        && (query.text.is_some()
            || query.filters.is_some()
            || query.view.is_some()
            || query.offset.unwrap_or(0) > 0)
    {
        query.text = None;
        query.filters = None;
        query.view = None;
        query.offset = Some(0);
        page = query_tracks_for_table(app, query)?;
    }
    if !contains_track(&page)
        && page.total > page.rows.len() as i64
        && let Ok(details) = app.get_tracks_with_options(
            &TrackIdsParams {
                ids: vec![track_id],
            },
            TrackQueryOptions::table(),
        )
        && let Some(detail) = details.first()
    {
        let term = detail
            .row
            .title
            .as_deref()
            .map(str::trim)
            .filter(|title| !title.is_empty())
            .map(str::to_owned)
            .or_else(|| {
                Path::new(&detail.row.path)
                    .file_name()
                    .map(|name| name.to_string_lossy().into_owned())
            });
        if let Some(term) = term {
            query.text = Some(term);
            query.offset = Some(0);
            page = query_tracks_for_table(app, query)?;
        }
    }
    Ok(page)
}

pub(super) fn empty_summary() -> SelectionSummary {
    SelectionSummary {
        count: 0,
        total_duration_ms: 0,
        by_container: std::collections::BTreeMap::new(),
        cover: rv_core::SelectionCoverSummary {
            kind: rv_core::SelectionCoverKind::None,
            sample_track_id: None,
            preview_url: None,
        },
        shared_fields: std::collections::BTreeMap::new(),
    }
}

pub(super) fn empty_overview() -> Overview {
    Overview {
        total_tracks: 0,
        by_format: Vec::new(),
        missing: rv_core::MissingCounts {
            title: 0,
            artist: 0,
            album: 0,
            album_artist: 0,
            genre: 0,
            year: 0,
            track_no: 0,
            cover: 0,
        },
        total_duration_ms: 0,
        total_size: 0,
        last_scan_at: None,
    }
}
