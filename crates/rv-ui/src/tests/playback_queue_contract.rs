//! The playback queue holds track ids only, so building it runs one id query on the player
//! thread instead of paging every full table row.

use super::*;

fn op_calls(cx: &mut TestAppContext, state: &Entity<WorkbenchState>, name: &str) -> u64 {
    cx.update(|cx| {
        state
            .read(cx)
            .app()
            .telemetry_snapshot()
            .operation(name)
            .map_or(0, |op| op.call_count)
    })
}

#[gpui_kit::test]
fn playing_from_the_table_builds_the_queue_from_one_id_query(cx: &mut TestAppContext) {
    let Boot { state, .. } = boot_with(cx, BootOptions::NO_BRIDGES);
    let ids = seed_tracks(&state, cx);
    cx.update(|cx| state.update(cx, WorkbenchState::clear_filters));
    wait_until(cx, |cx| cx.update(|cx| !state.read(cx).tracks_loading()));
    settled_player(cx, &state);
    cx.update(|cx| state.read(cx).app().reset_telemetry());

    cx.update(|cx| state.update(cx, |state, cx| state.play_track(ids[1], cx)));
    let player = settled_player(cx, &state);

    assert_eq!(
        player.queue.iter().map(|item| item.id).collect::<Vec<_>>(),
        ids,
        "the queue is every track of the table query, in table order"
    );
    assert_eq!(player.track_id, Some(ids[1]));
    assert_eq!(op_calls(cx, &state, "db.query_track_ids"), 1);
    assert_eq!(
        op_calls(cx, &state, "db.query_tracks"),
        0,
        "no full table rows are loaded to build the queue"
    );
}
