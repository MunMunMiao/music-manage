//! Transient toasts and retry-toast timers.

use super::*;

pub(super) enum RetryToastTimer {
    Paused(Duration),
    Running { deadline: Instant, _task: Task<()> },
}

impl WorkbenchState {
    pub fn push_toast(&mut self, message: String, tone: ToastTone, cx: &mut Context<Self>) {
        self.push_toast_with_action(message, tone, None, cx);
    }

    pub(super) fn push_toast_with_action(
        &mut self,
        message: String,
        tone: ToastTone,
        action: Option<(String, ImportRetry)>,
        cx: &mut Context<Self>,
    ) {
        let id = self.next_toast_id;
        self.next_toast_id = self.next_toast_id.wrapping_add(1);
        let actionable = action.is_some();
        self.toasts.push(Toast {
            id,
            message,
            tone,
            action,
        });
        let duration = Duration::from_secs(4);
        if actionable {
            self.retry_toast_timers
                .insert(id, RetryToastTimer::Paused(duration));
        } else {
            Self::toast_expiry(id, duration, cx).detach();
        }
        cx.notify();
    }

    pub(super) fn sync_retry_toast_timers(&mut self, cx: &mut Context<Self>) {
        let allowed = !self.import_dialog.scanning && self.allows_modal(Modal::Import);
        let now = cx.background_executor().now();
        for (&id, timer) in &mut self.retry_toast_timers {
            match (allowed, &*timer) {
                (false, RetryToastTimer::Running { deadline, .. }) => {
                    *timer = RetryToastTimer::Paused(deadline.saturating_duration_since(now));
                }
                (true, RetryToastTimer::Paused(remaining)) => {
                    *timer = RetryToastTimer::Running {
                        deadline: now + *remaining,
                        _task: Self::toast_expiry(id, *remaining, cx),
                    };
                }
                _ => {}
            }
        }
    }

    fn toast_expiry(id: u64, duration: Duration, cx: &mut Context<Self>) -> Task<()> {
        let timer = cx.background_executor().timer(duration);
        cx.spawn(async move |this, cx| {
            timer.await;
            let _ = this.update(cx, |state, cx| state.dismiss_toast(id, cx));
        })
    }

    pub fn dismiss_toast(&mut self, id: u64, cx: &mut Context<Self>) {
        self.retry_toast_timers.remove(&id);
        let before = self.toasts.len();
        self.toasts.retain(|toast| toast.id != id);
        if self.toasts.len() != before {
            cx.notify();
        }
    }

    pub fn toasts(&self) -> &[Toast] {
        &self.toasts
    }
}
