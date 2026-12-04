//! Background operations and guarded UI completion.

use super::*;
use crate::settings::blocking_rpc;
use mm_plugin_api::tasks::spawn_task;

pub(in crate::settings) fn reload(view: &mut ProvidersPage, cx: &mut Context<ProvidersPage>) {
    let app = view.host.services().app(cx);
    view.providers.list_generation += 1;
    let generation = view.providers.list_generation;
    view.providers.loading = true;
    blocking_rpc(
        &view.host,
        cx,
        false,
        move || app.providers_list(),
        move |view, result, cx| {
            if view.providers.list_generation != generation {
                return;
            }
            view.providers.loading = false;
            match result {
                Ok(items) => {
                    view.providers.items = items;
                    view.providers.list_error = None;
                }
                Err(error) => view.providers.list_error = Some(provider_error(view, &error, cx)),
            }
            cx.notify();
        },
    );
}

pub(in crate::settings) fn update_provider(
    view: &mut ProvidersPage,
    input: UpdateProviderInput,
    cx: &mut Context<ProvidersPage>,
) {
    if view.providers.busy() || view.providers.probes.contains_key(&input.id) {
        return;
    }
    let app = view.host.services().app(cx);
    run_action(view, move || app.providers_update(input), cx);
}

pub(in crate::settings) fn run_action<T: Send + 'static>(
    view: &mut ProvidersPage,
    work: impl FnOnce() -> Result<T, RpcErrorPayload> + Send + 'static,
    cx: &mut Context<ProvidersPage>,
) {
    if view.providers.busy() {
        return;
    }
    view.providers.saving = true;
    let generation = view.providers.generation;
    blocking_rpc(&view.host, cx, true, work, move |view, result, cx| {
        view.providers.saving = false;
        if result.is_ok() {
            view.host.services().bump_ai_catalog(cx);
            reload(view, cx);
        }
        if view.providers.generation == generation {
            view.providers.error = result.err().map(|error| provider_error(view, &error, cx));
        }
        cx.notify();
    });
    cx.notify();
}

pub(in crate::settings) fn save_provider(
    view: &mut ProvidersPage,
    state: &PluginHost,
    window: &mut Window,
    cx: &mut Context<ProvidersPage>,
) {
    if !view.providers.adding || view.providers.busy() {
        return;
    }
    let locale = state.services().locale(cx);
    let text = move |key: &str| mm_i18n::t(locale, key).to_owned();
    let name = text_of(&view.providers.add_name, cx).trim().to_owned();
    let model = text_of(&view.providers.add_model, cx).trim().to_owned();
    let url = text_of(&view.providers.add_url, cx);
    let key = text_of(&view.providers.add_key, cx);
    view.providers.error = None;
    view.providers.add_errors[0] = name
        .is_empty()
        .then(|| text("providers.form.name.required"));
    view.providers.add_errors[2] = model
        .is_empty()
        .then(|| text("providers.form.model.required"));
    validate_add_url(view, cx);
    if view.providers.add_errors.iter().any(Option::is_some) {
        cx.notify();
        return;
    }
    let options = with_options(
        &BTreeMap::new(),
        view.providers.kind,
        view.providers.dialect,
        view.providers.allow_insecure,
    );
    let input = CreateProviderInput {
        kind: view.providers.kind,
        name,
        base_url: if url.trim().is_empty() {
            None
        } else {
            Some(url.trim().to_owned())
        },
        default_model: model.clone(),
        visible_models: Some(vec![model]),
        options: Some(options),
        enabled: Some(true),
        is_default: Some(view.providers.make_default),
        api_key: {
            let trimmed = key.trim();
            if trimmed.is_empty() {
                None
            } else {
                Some(trimmed.to_owned())
            }
        },
    };
    let app = view.host.services().app(cx);
    let state = view.host.clone();
    let generation = view.providers.generation;
    view.providers.saving = true;
    crate::settings::blocking_rpc_in(
        &view.host,
        window,
        cx,
        move || app.providers_create(input),
        move |view, result, window, cx| {
            view.providers.saving = false;
            if view.providers.generation != generation {
                if result.is_ok() {
                    view.host.services().bump_ai_catalog(cx);
                    reload(view, cx);
                }
                cx.notify();
                return;
            }
            match result {
                Ok(created) => {
                    set_text(&view.providers.add_key, "", window, cx);
                    set_text(&view.providers.key, "", window, cx);
                    view.providers.adding = false;
                    view.providers.reset_view();
                    view.providers.selected = Some(created.id);
                    view.navigation.focus.focus(window, cx);
                    reload(view, cx);
                    let message = state.t("providers.saved", cx);
                    state.services().bump_ai_catalog(cx);
                    state.services().push_toast(message, ToastTone::Ok, cx);
                }
                Err(error) => {
                    view.providers.error = Some(provider_error(view, &error, cx));
                }
            }
            cx.notify();
        },
    );
    cx.notify();
}

pub(in crate::settings) fn save_edit(
    view: &mut ProvidersPage,
    state: &PluginHost,
    id: i64,
    kind: ProviderKind,
    cx: &mut Context<ProvidersPage>,
) {
    if !view.providers.editing || view.providers.selected != Some(id) || view.providers.busy() {
        return;
    }
    let locale = state.services().locale(cx);
    let text = move |key: &str| mm_i18n::t(locale, key).to_owned();
    let name = text_of(&view.providers.edit_name, cx).trim().to_owned();
    let url = text_of(&view.providers.edit_url, cx);
    let model = text_of(&view.providers.edit_model, cx).trim().to_owned();
    if name.is_empty() {
        view.providers.error = Some(text("providers.form.name.required"));
        cx.notify();
        return;
    }
    if model.is_empty() {
        view.providers.error = Some(text("providers.form.model.required"));
        cx.notify();
        return;
    }
    if let Some(error) = validate_base_url_input(kind, &url, view.providers.allow_insecure, text) {
        view.providers.error = Some(error);
        cx.notify();
        return;
    }
    let mut visible = view.providers.edit_visible.clone();
    if !visible.iter().any(|item| item == &model) {
        visible.insert(0, model.clone());
    }
    let base = provider_by_id(&view.providers.items, id)
        .map(|item| item.options.clone())
        .unwrap_or_default();
    let options = with_options(
        &base,
        kind,
        view.providers.dialect,
        view.providers.allow_insecure,
    );
    let app = view.host.services().app(cx);
    let state = view.host.clone();
    let generation = view.providers.generation;
    view.providers.saving = true;
    blocking_rpc(
        &view.host,
        cx,
        true,
        move || {
            app.providers_update(UpdateProviderInput {
                id,
                name: Some(name),
                base_url: Some(url.trim().to_owned()),
                default_model: Some(model),
                visible_models: Some(visible),
                options: Some(options),
                enabled: None,
            })
        },
        move |view, result, cx| {
            view.providers.saving = false;
            if view.providers.generation != generation {
                if result.is_ok() {
                    view.host.services().bump_ai_catalog(cx);
                    reload(view, cx);
                }
                cx.notify();
                return;
            }
            match result {
                Ok(_) => {
                    view.providers.editing = false;
                    view.providers.error = None;
                    reload(view, cx);
                    let message = state.t("providers.saved", cx);
                    state.services().bump_ai_catalog(cx);
                    state.services().push_toast(message, ToastTone::Ok, cx);
                }
                Err(error) => {
                    view.providers.error = Some(provider_error(view, &error, cx));
                }
            }
            cx.notify();
        },
    );
    cx.notify();
}

pub(in crate::settings) fn save_api_key(
    view: &mut ProvidersPage,
    id: i64,
    window: &mut Window,
    cx: &mut Context<ProvidersPage>,
) {
    let api_key = text_of(&view.providers.key, cx).trim().to_owned();
    if view.providers.selected != Some(id) || view.providers.busy() || api_key.is_empty() {
        return;
    }
    let app = view.host.services().app(cx);
    let state = view.host.clone();
    let generation = view.providers.generation;
    view.providers.saving = true;
    crate::settings::blocking_rpc_in(
        &view.host,
        window,
        cx,
        move || app.providers_set_api_key(&SetApiKeyParams { id, api_key }),
        move |view, result, window, cx| {
            view.providers.saving = false;
            if view.providers.generation != generation {
                if result.is_ok() {
                    view.host.services().bump_ai_catalog(cx);
                    reload(view, cx);
                }
                cx.notify();
                return;
            }
            match result {
                Ok(_) => {
                    view.providers.error = None;
                    view.providers.clear_key_armed = false;
                    view.providers.key.update(cx, |input, cx| {
                        input.set_value("", window, cx);
                        input.set_masked(true, window, cx);
                    });
                    reload(view, cx);
                    let message = state.t("providers.keySaved", cx);
                    state.services().bump_ai_catalog(cx);
                    state.services().push_toast(message, ToastTone::Ok, cx);
                }
                Err(error) => view.providers.error = Some(provider_error(view, &error, cx)),
            }
            cx.notify();
        },
    );
    cx.notify();
}

pub(in crate::settings) fn delete_provider(
    view: &mut ProvidersPage,
    id: i64,
    window: &mut Window,
    cx: &mut Context<ProvidersPage>,
) {
    if view.providers.busy() || !view.providers.delete_armed || view.providers.selected != Some(id)
    {
        return;
    }
    let app = view.host.services().app(cx);
    let state = view.host.clone();
    let generation = view.providers.generation;
    view.providers.saving = true;
    crate::settings::blocking_rpc_in(
        &view.host,
        window,
        cx,
        move || app.providers_delete(&IdParams { id }),
        move |view, result, window, cx| {
            view.providers.saving = false;
            if view.providers.generation != generation {
                if result.is_ok() {
                    view.host.services().bump_ai_catalog(cx);
                    reload(view, cx);
                }
                cx.notify();
                return;
            }
            match result {
                Ok(_) => {
                    view.providers.selected = None;
                    view.providers.reset_view();
                    view.providers.editing = false;
                    set_text(&view.providers.key, "", window, cx);
                    view.navigation.focus.focus(window, cx);
                    reload(view, cx);
                    let message = state.t("providers.deleted", cx);
                    state.services().bump_ai_catalog(cx);
                    state.services().push_toast(message, ToastTone::Ok, cx);
                }
                Err(error) => view.providers.error = Some(provider_error(view, &error, cx)),
            }
            cx.notify();
        },
    );
    cx.notify();
}

pub(in crate::settings) fn test_connection(
    view: &mut ProvidersPage,
    id: i64,
    cx: &mut Context<ProvidersPage>,
) {
    if view.providers.selected != Some(id) || view.providers.busy() {
        return;
    }
    let generation = view.providers.generation;
    let app = view.host.services().app(cx);
    view.providers
        .probes
        .insert(id, (generation, ProviderProbe::TestConnection));
    view.providers.error = None;
    view.providers.test_message = None;
    spawn_task(
        &view.host,
        cx,
        async move { app.providers_test_connection(&IdParams { id }).await },
        move |view, result, cx| {
            let current = view.providers.finish_probe(id, generation);
            if !current {
                cx.notify();
                return;
            }
            let state = &view.host;
            view.providers.test_message = Some(match result {
                Ok(ok) => Ok(format!(
                    "{} {:.0} ms · {}",
                    state.t("providers.test.success", cx),
                    ok.latency_ms,
                    model_count_label(state.services().locale(cx), ok.model_count)
                )),
                Err(error) => Err(format!(
                    "{} {}",
                    state.t("providers.test.failure", cx),
                    provider_error(view, &error, cx)
                )),
            });
            cx.notify();
        },
    );
    cx.notify();
}

pub(in crate::settings) fn fetch_models(
    view: &mut ProvidersPage,
    id: i64,
    cx: &mut Context<ProvidersPage>,
) {
    if view.providers.selected != Some(id) || view.providers.busy() {
        return;
    }
    let generation = view.providers.generation;
    view.providers
        .probes
        .insert(id, (generation, ProviderProbe::FetchModels));
    view.providers.error = None;
    if matches!(view.providers.test_message, Some(Err(_))) {
        view.providers.test_message = None;
    }
    view.providers.fetched_empty = false;
    let app = view.host.services().app(cx);
    spawn_task(
        &view.host,
        cx,
        async move { app.providers_list_models(&IdParams { id }).await },
        move |view, result, cx| {
            let current = view.providers.finish_probe(id, generation);
            if !current {
                cx.notify();
                return;
            }
            match result {
                Ok(models) => {
                    view.providers.fetched_empty = models.is_empty();
                    view.providers.discovered = models;
                    view.providers.error = None;
                }
                Err(error) => {
                    view.providers.fetched_empty = false;
                    view.providers.error = Some(provider_error(view, &error, cx));
                }
            }
            cx.notify();
        },
    );
    cx.notify();
}
