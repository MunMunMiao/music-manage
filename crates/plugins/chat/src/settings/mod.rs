//! The chat plugin's provider, skill, and MCP settings pages.

mod mcp;
mod mcp_helpers;
mod provider_helpers;
mod providers;
mod skills;

use std::cell::Cell;
use std::future::Future;

use gpui_kit::component::input::{Enter, InputState};
use gpui_kit::{
    AnyView, App, AppContext, Context, Entity, EntityInputHandler, FocusHandle, Focusable,
    ScrollHandle, WeakEntity, Window,
};
use mm_core::{RpcErrorCode, RpcErrorPayload, SkillSourceKind};
use mm_plugin_api::settings::SettingsPage;
use mm_plugin_api::tasks::{spawn_blocking_with_app, spawn_task_with_app};
use mm_plugin_api::{PluginHost, SettingsSearchContribution};

use mcp::page::McpPage;
use providers::page::ProvidersPage;
use skills::page::SkillsPage;
use tokio::task::JoinError;

#[cfg(feature = "test-support")]
pub(crate) mod test_support {
    pub use super::mcp::{McpPane, page::McpPage, reload, status_of};
    pub use super::mcp_helpers::{
        client_id_placeholder, client_secret_placeholder, import_action, import_placeholder,
        import_title, parse_claude_cursor_mcp_json, validate_mcp_url_input,
    };
    pub use super::provider_helpers::{
        ApiDialect, PROVIDER_PRESETS, ProviderPreset, ReasoningPreview, base_url_placeholder,
        base_url_problem, reasoning_preview, validate_base_url_input,
    };
    pub use super::providers::{ProviderPane, page::ProvidersPage};
    pub use super::skills::{SkillFilter, SkillsPane, focus_skill, page::SkillsPage};
    pub use mm_ai::UrlProblem;
}

pub(crate) fn page(
    id: &str,
    host: PluginHost,
    window: &mut Window,
    cx: &mut App,
) -> Option<AnyView> {
    let focus = cx.focus_handle();
    let page: Entity<SettingsPage> = match id {
        "providers" => {
            let view = cx.new(|cx| ProvidersPage::new(host, focus.clone(), window, cx));
            cx.new(|cx| SettingsPage::new(view, focus, cx))
        }
        "skills" => {
            let view = cx.new(|cx| SkillsPage::new(host, focus.clone(), window, cx));
            cx.new(|cx| SettingsPage::new(view, focus, cx))
        }
        "mcp" => {
            let view = cx.new(|cx| McpPage::new(host, focus.clone(), window, cx));
            cx.new(|cx| SettingsPage::new(view, focus, cx))
        }
        _ => return None,
    };
    Some(page.into())
}

pub(crate) fn search_entries(
    host: &PluginHost,
    views: &[(&'static str, AnyView)],
    cx: &App,
) -> Vec<SettingsSearchContribution> {
    let mut entries = [
        (
            "providers",
            "providers.section",
            "providers.description",
            &["ai", "model", "api", "keychain"][..],
        ),
        (
            "skills",
            "skills.section",
            "skills.description",
            &["extensions", "tools", "skill"][..],
        ),
        (
            "mcp",
            "mcp.section",
            "mcp.description",
            &["server", "extensions", "oauth"][..],
        ),
    ]
    .into_iter()
    .map(
        |(page_id, title, description, keywords)| SettingsSearchContribution {
            page_id,
            item_id: page_id.to_owned(),
            title: host.t(title, cx),
            subtitle: Some(host.t(description, cx)),
            keywords: keywords.iter().map(|word| (*word).to_owned()).collect(),
        },
    )
    .collect::<Vec<_>>();
    let page = |id| {
        views
            .iter()
            .find_map(|(page, view)| (*page == id).then_some(view))
    };
    if let Some(view) =
        page("providers").and_then(|view| view.clone().downcast::<ProvidersPage>().ok())
    {
        entries.extend(view.read(cx).providers.items.iter().map(|provider| {
            SettingsSearchContribution {
                page_id: "providers",
                item_id: format!("provider-{}", provider.id),
                title: provider.name.clone(),
                subtitle: Some(format!(
                    "{} {} {}",
                    provider_helpers::kind_label(provider.kind, host.services().locale(cx)),
                    provider.default_model,
                    provider_helpers::effective_endpoint(provider).unwrap_or(""),
                )),
                keywords: vec!["provider".to_owned(), provider.kind.as_str().to_owned()],
            }
        }));
    }
    if let Some(view) = page("skills").and_then(|view| view.clone().downcast::<SkillsPage>().ok()) {
        entries.extend(view.read(cx).skills.items.iter().map(|skill| {
            let source = skills::source_slug(skill.source);
            SettingsSearchContribution {
                page_id: "skills",
                item_id: format!("skill-{source}-{}", skill.name),
                title: skill.name.clone(),
                subtitle: Some(skill.description.clone()),
                keywords: vec!["skill".to_owned(), source.to_owned()],
            }
        }));
    }
    if let Some(view) = page("mcp").and_then(|view| view.clone().downcast::<McpPage>().ok()) {
        entries.extend(
            view.read(cx)
                .mcp
                .servers
                .iter()
                .map(|server| SettingsSearchContribution {
                    page_id: "mcp",
                    item_id: format!("mcp-{}", server.id),
                    title: server.name.clone(),
                    subtitle: Some(server.url.clone()),
                    keywords: vec!["mcp".to_owned(), "server".to_owned()],
                }),
        );
    }
    entries
}

struct Navigation {
    focus: FocusHandle,
    scroll: ScrollHandle,
    pending_reveal: Cell<bool>,
    narrow: bool,
}

impl Navigation {
    fn new(focus: FocusHandle) -> Self {
        Self {
            focus,
            scroll: ScrollHandle::new(),
            pending_reveal: Cell::new(false),
            narrow: false,
        }
    }

    fn reset(&self) {
        self.clear_reveal();
        self.scroll.set_offset(gpui_kit::Point::default());
    }

    fn clear_reveal(&self) {
        self.pending_reveal.set(false);
    }

    fn reveal_row(&self, selected: bool, index: usize) {
        if selected && self.pending_reveal.replace(false) {
            self.scroll.scroll_to_item(index);
        }
    }
}

fn focused_input<'a>(
    inputs: impl IntoIterator<Item = &'a Entity<InputState>>,
    window: &Window,
    cx: &App,
) -> Option<Entity<InputState>> {
    inputs
        .into_iter()
        .find(|input| input.read(cx).focus_handle(cx).is_focused(window))
        .cloned()
}

fn submit_on_enter(
    action: &Enter,
    input: Option<Entity<InputState>>,
    window: &mut Window,
    cx: &mut App,
) -> bool {
    !action.shift
        && !action.secondary
        && input.is_some_and(|input| {
            input.update(cx, |input, cx| {
                input.marked_text_range(window, cx).is_none()
            })
        })
}

fn focus_skill_item(item: &str) -> Option<(SkillSourceKind, &str)> {
    if let Some(name) = item.strip_prefix("skill-builtin-") {
        Some((SkillSourceKind::Builtin, name))
    } else {
        item.strip_prefix("skill-user-")
            .map(|name| (SkillSourceKind::User, name))
    }
}

fn blocking_rpc<V: 'static, T: Send + 'static>(
    host: &PluginHost,
    cx: &mut Context<V>,
    writes_catalog: bool,
    work: impl FnOnce() -> Result<T, RpcErrorPayload> + Send + 'static,
    then: impl FnOnce(&mut V, Result<T, RpcErrorPayload>, &mut Context<V>) + 'static,
) {
    spawn_blocking_with_app(host, cx, work, rpc_completion(host, writes_catalog, then));
}

fn catalog_task<V: 'static, T: Send + 'static>(
    host: &PluginHost,
    cx: &mut Context<V>,
    future: impl Future<Output = Result<T, RpcErrorPayload>> + Send + 'static,
    then: impl FnOnce(&mut V, Result<T, RpcErrorPayload>, &mut Context<V>) + 'static,
) {
    spawn_task_with_app(host, cx, future, rpc_completion(host, true, then));
}

fn rpc_completion<V: 'static, T: 'static>(
    host: &PluginHost,
    writes_catalog: bool,
    then: impl FnOnce(&mut V, Result<T, RpcErrorPayload>, &mut Context<V>) + 'static,
) -> impl FnOnce(WeakEntity<V>, Result<Result<T, RpcErrorPayload>, JoinError>, &mut App) + 'static {
    let host = host.clone();
    move |view, result, cx| {
        let result = result.unwrap_or_else(|error| {
            Err(RpcErrorPayload::new(
                RpcErrorCode::Internal,
                error.to_string(),
                None,
            ))
        });
        let changed = writes_catalog && result.is_ok();
        if view.update(cx, |view, cx| then(view, result, cx)).is_err() && changed {
            // A write can commit after the settings session has discarded the originating view.
            host.services().bump_ai_catalog(cx);
        }
    }
}

fn blocking_rpc_in<V: 'static, T: Send + 'static>(
    host: &PluginHost,
    window: &Window,
    cx: &mut Context<V>,
    work: impl FnOnce() -> Result<T, RpcErrorPayload> + Send + 'static,
    then: impl FnOnce(&mut V, Result<T, RpcErrorPayload>, &mut Window, &mut Context<V>) + 'static,
) {
    let window = window.window_handle();
    let completion_host = host.clone();
    blocking_rpc(host, cx, true, work, move |_, result, cx| {
        let view = cx.weak_entity();
        cx.defer(move |cx| {
            let changed = result.is_ok();
            let delivered = window.update(cx, |_, window, cx| {
                view.update(cx, |view, cx| then(view, result, window, cx))
                    .is_ok()
            });
            if changed && !delivered.unwrap_or(false) {
                completion_host.services().bump_ai_catalog(cx);
            }
        });
    });
}
