/// Every member of `worklist_id` in manual order, as full table rows (test assertions only).
pub(crate) fn worklist_rows(
    app: &mm_app::AppService,
    worklist_id: i64,
) -> Result<Vec<mm_core::TrackRow>, mm_core::RpcErrorPayload> {
    let ids = app.worklist_track_ids_blocking(worklist_id)?;
    let mut rows = app
        .get_tracks_with_options(
            &mm_core::TrackIdsParams { ids: ids.clone() },
            mm_db::TrackQueryOptions::table(),
        )?
        .into_iter()
        .map(|detail| (detail.row.id, detail.row))
        .collect::<std::collections::HashMap<_, _>>();
    Ok(ids.iter().filter_map(|id| rows.remove(id)).collect())
}

/// Member ids of `worklist_id` in manual order.
pub(crate) fn worklist_order(app: &mm_app::AppService, worklist_id: i64) -> Vec<i64> {
    app.worklist_track_ids_blocking(worklist_id)
        .expect("worklist order")
}
