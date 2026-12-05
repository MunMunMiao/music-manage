/// Every member of `worklist_id` in manual order, as full table rows (test assertions only).
pub(crate) fn worklist_rows(
    app: &rv_app::AppService,
    worklist_id: i64,
) -> Result<Vec<rv_core::TrackRow>, rv_core::RpcErrorPayload> {
    let ids = app.worklist_track_ids_blocking(worklist_id)?;
    let mut rows = app
        .get_tracks_with_options(
            &rv_core::TrackIdsParams { ids: ids.clone() },
            rv_db::TrackQueryOptions::table(),
        )?
        .into_iter()
        .map(|detail| (detail.row.id, detail.row))
        .collect::<std::collections::HashMap<_, _>>();
    Ok(ids.iter().filter_map(|id| rows.remove(id)).collect())
}

/// Member ids of `worklist_id` in manual order.
pub(crate) fn worklist_order(app: &rv_app::AppService, worklist_id: i64) -> Vec<i64> {
    app.worklist_track_ids_blocking(worklist_id)
        .expect("worklist order")
}
