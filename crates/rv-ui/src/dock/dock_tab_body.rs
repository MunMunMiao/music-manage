//! Mounts the current dock pane or the pane pinned in a popout.

use crate::plugins::PluginRegistry;
use crate::state::WorkbenchState;
#[cfg(any(test, feature = "test-support"))]
use gpui_kit::WindowId;
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyView, App, Context, Entity, IntoElement, ParentElement, Render, StyleRefinement,
    Subscription, Window, div,
};
use rv_core::TabRecord;
use rv_plugin_api::HostEvent;
#[cfg(any(test, feature = "test-support"))]
use std::{
    cell::RefCell,
    collections::HashMap,
    rc::{Rc, Weak},
};

/// The weak entries follow each dock body's mount, even if a caller retains the view entity.
#[cfg(any(test, feature = "test-support"))]
pub(crate) type MountedDockViews = Rc<RefCell<HashMap<(WindowId, String), Weak<AnyView>>>>;

#[cfg(any(test, feature = "test-support"))]
type MountedView = Rc<AnyView>;
#[cfg(not(any(test, feature = "test-support")))]
type MountedView = AnyView;

#[derive(Debug)]
pub(super) enum BodyTab {
    Group(String),
    Pinned(String),
}

/// Body of one dock group, or one pinned popout tab.
#[derive(Debug)]
pub(crate) struct DockTabBody {
    state: Entity<WorkbenchState>,
    tab: BodyTab,
    mounted: Option<(String, MountedView)>,
    _tabs: Subscription,
}

impl DockTabBody {
    pub(super) fn new(
        state: Entity<WorkbenchState>,
        tab: BodyTab,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let events = state.read(cx).plugin_host(None).services().events(cx);
        let tabs = cx.subscribe(&events, |body: &mut Self, _, event, cx| {
            if let HostEvent::TabClosed { tab_id } = event
                && body
                    .mounted
                    .as_ref()
                    .is_some_and(|(id, _)| id == tab_id.as_str())
            {
                body.mounted = None;
                cx.notify();
            }
        });
        let mut body = Self {
            state,
            tab,
            mounted: None,
            _tabs: tabs,
        };
        if let Some(tab) = body.current_tab(cx) {
            body.ensure(&tab, window, cx);
        }
        body
    }

    fn current_tab(&self, cx: &App) -> Option<TabRecord> {
        let state = self.state.read(cx);
        match &self.tab {
            BodyTab::Group(group) => state.active_tab_in_group(group),
            BodyTab::Pinned(id) => state.workspace().tabs.get(id),
        }
        .cloned()
    }

    #[cfg(test)]
    pub(crate) fn mounted_pane_for_test(&self) -> Option<gpui_kit::AnyWeakView> {
        self.mounted.as_ref().map(|(_, pane)| pane.downgrade())
    }

    fn ensure(&mut self, tab: &TabRecord, window: &mut Window, cx: &mut Context<Self>) {
        let id = tab.id.clone();
        if self
            .mounted
            .as_ref()
            .is_some_and(|(current, _)| current == &id)
        {
            return;
        }
        self.mounted = PluginRegistry::global(cx)
            .get(&tab.plugin)
            .cloned()
            .map(|plugin| {
                let host = self.state.read(cx).plugin_host(Some(id.clone().into()));
                let pane = plugin.create_view(id.clone().into(), host, window, cx);
                #[cfg(any(test, feature = "test-support"))]
                let pane = {
                    let pane = Rc::new(pane);
                    let mut views = self.state.read(cx).mounted_dock_views.borrow_mut();
                    views.retain(|_, view| view.strong_count() > 0);
                    views.insert(
                        (window.window_handle().window_id(), id.clone()),
                        Rc::downgrade(&pane),
                    );
                    pane
                };
                (id, pane)
            });
    }
}

impl Render for DockTabBody {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let Some(active) = self.current_tab(cx) else {
            self.mounted = None;
            return div().id("dock-tab-body-empty").size_full();
        };
        self.ensure(&active, window, cx);
        div().id("dock-tab-body").size_full().children(
            self.mounted.as_ref().map(|(_, pane)| {
                AnyView::clone(pane).cached(StyleRefinement::default().size_full())
            }),
        )
    }
}
