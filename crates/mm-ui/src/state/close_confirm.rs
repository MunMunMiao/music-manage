//! Dirty tab close requests retain an exact snapshot of their targets.

use super::*;
use gpui_kit::App;
use mm_ui_kit::components::{ConfirmDialog, MonoButtonVariant};
use std::rc::Rc;

pub(super) struct PendingTabClose {
    targets: Vec<String>,
}

impl WorkbenchState {
    pub fn request_close_dock_tab(&mut self, tab_id: String, cx: &mut Context<Self>) {
        self.request_close_tabs(vec![tab_id], cx);
    }

    pub fn request_close_other_dock_tabs(&mut self, keep_tab_id: &str, cx: &mut Context<Self>) {
        self.request_close_tabs(self.other_tabs_in_group(keep_tab_id), cx);
    }

    pub(super) fn request_close_tabs(&mut self, targets: Vec<String>, cx: &mut Context<Self>) {
        if self.pending_tab_close.is_some() || !self.allows_modal(Modal::CloseDirtyTab) {
            return;
        }
        if targets.iter().any(|id| self.tab_dirty(id, cx)) {
            self.pending_tab_close = Some(PendingTabClose { targets });
            cx.notify();
        } else {
            for id in targets {
                self.close_dock_tab(&id, cx);
            }
        }
    }

    pub(crate) fn respond_tab_close(&mut self, confirm: bool, cx: &mut Context<Self>) {
        if let Some(pending) = self.pending_tab_close.take()
            && confirm
        {
            for id in pending.targets {
                self.close_dock_tab(&id, cx);
            }
        }
        cx.notify();
    }
}

pub(crate) fn dirty_tab_close_dialog(state: Entity<WorkbenchState>, cx: &App) -> ConfirmDialog {
    let snapshot = state.read(cx);
    let cancel_state = state.clone();
    ConfirmDialog {
        id: "dirty-tab-close-dialog",
        cancel_id: "dirty-tab-close-cancel",
        confirm_id: "dirty-tab-close-confirm",
        open: snapshot.pending_tab_close.is_some() && snapshot.allows_modal(Modal::CloseDirtyTab),
        title: snapshot.t("shell.dock.discardTitle"),
        description: snapshot.t("shell.dock.discardBody"),
        cancel_label: snapshot.t("shell.quit.cancel"),
        confirm_label: snapshot.t("shell.dock.discardConfirm"),
        confirm_variant: MonoButtonVariant::Danger,
        theme: snapshot.mono_theme(),
        on_cancel: Rc::new(move |_, cx| {
            cancel_state.update(cx, |state, cx| state.respond_tab_close(false, cx))
        }),
        on_confirm: Rc::new(move |_, cx| {
            state.update(cx, |state, cx| state.respond_tab_close(true, cx))
        }),
    }
}
