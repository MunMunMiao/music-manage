//! Run plugin work on the application runtime and deliver results to live views.

use std::future::Future;

use gpui_kit::{App, Context, WeakEntity};
use tokio::task::{JoinError, JoinHandle};

use crate::PluginHost;

pub fn spawn_task<V: 'static, T: Send + 'static>(
    host: &PluginHost,
    cx: &mut Context<V>,
    future: impl Future<Output = T> + Send + 'static,
    then: impl FnOnce(&mut V, T, &mut Context<V>) + 'static,
) {
    let task = host.services().tokio(cx).spawn(future);
    deliver(cx, task, then);
}

pub fn spawn_blocking<V: 'static, T: Send + 'static>(
    host: &PluginHost,
    cx: &mut Context<V>,
    work: impl FnOnce() -> T + Send + 'static,
    then: impl FnOnce(&mut V, T, &mut Context<V>) + 'static,
) {
    let task = host.services().tokio(cx).spawn_blocking(work);
    deliver(cx, task, then);
}

/// Deliver the worker's result even if the originating view has been released.
pub fn spawn_blocking_with_app<V: 'static, T: Send + 'static>(
    host: &PluginHost,
    cx: &mut Context<V>,
    work: impl FnOnce() -> T + Send + 'static,
    then: impl FnOnce(WeakEntity<V>, Result<T, JoinError>, &mut App) + 'static,
) {
    let task = host.services().tokio(cx).spawn_blocking(work);
    deliver_with_app(cx, task, then);
}

/// Deliver a future's result even if the originating view has been released.
pub fn spawn_task_with_app<V: 'static, T: Send + 'static>(
    host: &PluginHost,
    cx: &mut Context<V>,
    future: impl Future<Output = T> + Send + 'static,
    then: impl FnOnce(WeakEntity<V>, Result<T, JoinError>, &mut App) + 'static,
) {
    let task = host.services().tokio(cx).spawn(future);
    deliver_with_app(cx, task, then);
}

fn deliver_with_app<V: 'static, T: Send + 'static>(
    cx: &mut Context<V>,
    task: JoinHandle<T>,
    then: impl FnOnce(WeakEntity<V>, Result<T, JoinError>, &mut App) + 'static,
) {
    cx.spawn(async move |view, cx| {
        let result = task.await;
        cx.update(|cx| then(view, result, cx));
    })
    .detach();
}

fn deliver<V: 'static, T: Send + 'static>(
    cx: &mut Context<V>,
    task: JoinHandle<T>,
    then: impl FnOnce(&mut V, T, &mut Context<V>) + 'static,
) {
    cx.spawn(async move |view: WeakEntity<V>, cx| match task.await {
        Ok(value) => {
            let _ = view.update(cx, |view, cx| then(view, value, cx));
        }
        Err(error) => tracing::warn!(%error, "plugin task failed to finish"),
    })
    .detach();
}
