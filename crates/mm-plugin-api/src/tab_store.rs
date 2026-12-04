//! Transient per-tab data that survives dock view remounts.

use std::collections::HashMap;
use std::fmt;

use gpui_kit::{App, AppContext, Context, Entity, Global, SharedString, Subscription};

use crate::{HostEvent, PluginHost};

pub struct TabStore<T> {
    pub entries: HashMap<SharedString, T>,
    _tabs: Subscription,
}

impl<T> fmt::Debug for TabStore<T> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("TabStore")
            .field("len", &self.entries.len())
            .finish_non_exhaustive()
    }
}

struct GlobalStore<T>(Entity<TabStore<T>>);

impl<T: 'static> Global for GlobalStore<T> {}

/// The store for `T` if a view has created it; looking never creates one.
pub fn existing_tab_store<T: 'static>(cx: &App) -> Option<Entity<TabStore<T>>> {
    cx.try_global::<GlobalStore<T>>()
        .map(|store| store.0.clone())
}

pub fn tab_store<T: 'static>(host: &PluginHost, cx: &mut App) -> Entity<TabStore<T>> {
    if let Some(store) = existing_tab_store(cx) {
        return store;
    }
    let events = host.services().events(cx);
    let store = cx.new(|cx: &mut Context<TabStore<T>>| TabStore {
        entries: HashMap::new(),
        _tabs: cx.subscribe(&events, |store, _, event, cx| {
            if let HostEvent::TabClosed { tab_id } = event
                && store.entries.remove(tab_id).is_some()
            {
                cx.notify();
            }
        }),
    });
    cx.set_global(GlobalStore(store.clone()));
    store
}
