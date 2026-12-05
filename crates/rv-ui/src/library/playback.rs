use gpui_kit::Context;
use rv_audio::PlayerStatus;
use rv_ui_kit::components::ToastTone;

use crate::state::WorkbenchState;

pub(super) fn play_or_toggle_track_by_id(
    state: &mut WorkbenchState,
    track_id: i64,
    cx: &mut Context<WorkbenchState>,
) {
    let player = state.player_snapshot();
    if player.track_id == Some(track_id)
        && matches!(player.status, PlayerStatus::Playing | PlayerStatus::Paused)
    {
        state.toggle_play_pause(cx);
        return;
    }
    if state
        .track_by_id(track_id)
        .is_some_and(|row| row.missing || row.scan_error)
    {
        state.push_toast(
            state.t("library.status.playUnavailable"),
            ToastTone::Warn,
            cx,
        );
        return;
    }
    state.play_track(track_id, cx);
}
