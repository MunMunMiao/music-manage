//! Provider presets, URL checks, and reasoning-effort preview.
//!
//! The tables match `src/components/settings/provider-helpers.ts`.

use rv_core::{
    Locale, ProviderKind, ProviderSummary, ReasoningEffort, RpcErrorCode, RpcErrorPayload,
    resolve_default_reasoning_effort, resolve_supported_reasoning_efforts,
};
use rv_i18n::{t, t_args};
/// Wire value stored in provider options under `"api"`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(
    not(feature = "test-support"),
    expect(
        unreachable_pub,
        reason = "Integration tests inspect settings behavior"
    )
)]
pub enum ApiDialect {
    /// Chat Completions.
    ChatCompletions,
    /// OpenAI Responses.
    Responses,
}

impl ApiDialect {
    /// Option value persisted on the provider.
    pub(super) const fn as_str(self) -> &'static str {
        match self {
            Self::ChatCompletions => "chat-completions",
            Self::Responses => "responses",
        }
    }

    pub(super) const fn label_key(self) -> &'static str {
        match self {
            Self::ChatCompletions => "providers.protocol.openai-chat",
            Self::Responses => "providers.protocol.openai-responses",
        }
    }
}

/// One quick-add preset.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(
    not(feature = "test-support"),
    expect(
        unreachable_pub,
        reason = "Integration tests inspect settings behavior"
    )
)]
pub struct ProviderPreset {
    /// Chip id suffix (`provider-preset-{id}`).
    pub id: &'static str,
    /// Chip label.
    pub label: &'static str,
    /// Provider kind created by the preset.
    pub kind: ProviderKind,
    /// Default display name.
    pub name: &'static str,
    /// Default base URL. Empty means "use the kind default".
    pub base_url: &'static str,
    /// Default model id.
    pub default_model: &'static str,
}

/// Quick presets shown above the provider list.
#[cfg_attr(
    not(feature = "test-support"),
    expect(
        unreachable_pub,
        reason = "Integration tests inspect settings behavior"
    )
)]
pub const PROVIDER_PRESETS: &[ProviderPreset] = &[
    ProviderPreset {
        id: "openai",
        label: "OpenAI",
        kind: ProviderKind::Openai,
        name: "OpenAI",
        base_url: "",
        default_model: "gpt-4o-mini",
    },
    ProviderPreset {
        id: "anthropic",
        label: "Anthropic",
        kind: ProviderKind::Anthropic,
        name: "Anthropic",
        base_url: "",
        default_model: "claude-sonnet-4-6",
    },
    ProviderPreset {
        id: "gemini",
        label: "Gemini",
        kind: ProviderKind::Gemini,
        name: "Gemini",
        base_url: "",
        default_model: "gemini-2.5-flash",
    },
    ProviderPreset {
        id: "deepseek",
        label: "DeepSeek",
        kind: ProviderKind::OpenaiCompatible,
        name: "DeepSeek",
        base_url: "https://api.deepseek.com/v1",
        default_model: "deepseek-chat",
    },
    ProviderPreset {
        id: "ollama",
        label: "Ollama",
        kind: ProviderKind::Ollama,
        name: "Ollama",
        base_url: "http://127.0.0.1:11434",
        default_model: "llama3.2",
    },
];

/// Suggested model ids per kind.
pub(super) fn model_suggestions(kind: ProviderKind) -> &'static [&'static str] {
    match kind {
        ProviderKind::Openai => &["gpt-4o-mini", "gpt-4o", "gpt-5.6-sol-pro", "gpt-6-sol"],
        ProviderKind::OpenaiCompatible => &[
            "deepseek-chat",
            "deepseek-reasoner",
            "qwen-plus",
            "gpt-4o-mini",
        ],
        ProviderKind::Anthropic => &[
            "claude-sonnet-4-6",
            "claude-opus-4-6",
            "claude-sonnet-4-5",
            "claude-haiku-4-5",
            "claude-sonnet-5-5",
            "claude-opus-5-5",
        ],
        ProviderKind::Gemini => &[
            "gemini-2.5-flash",
            "gemini-2.5-pro",
            "gemini-2.5-flash-lite",
            "gemini-3-flash-preview",
            "gemini-3.1-pro-preview",
        ],
        ProviderKind::Ollama => &["llama3.2", "qwen2.5:7b", "deepseek-r1:8b"],
    }
}

/// Default endpoint when the base URL is left empty.
pub(super) fn default_endpoint(kind: ProviderKind) -> Option<&'static str> {
    match kind {
        ProviderKind::Openai => Some("https://api.openai.com/v1"),
        ProviderKind::Anthropic => Some("https://api.anthropic.com"),
        ProviderKind::Gemini => Some("https://generativelanguage.googleapis.com"),
        ProviderKind::Ollama => Some("http://127.0.0.1:11434"),
        ProviderKind::OpenaiCompatible => None,
    }
}

pub(super) fn effective_endpoint(provider: &ProviderSummary) -> Option<&str> {
    let endpoint = provider.base_url.trim();
    if endpoint.is_empty() {
        default_endpoint(provider.kind)
    } else {
        Some(endpoint)
    }
}

#[cfg_attr(
    not(feature = "test-support"),
    expect(
        unreachable_pub,
        reason = "Integration tests inspect settings behavior"
    )
)]
pub fn base_url_placeholder(kind: ProviderKind, locale: Locale) -> &'static str {
    default_endpoint(kind).unwrap_or_else(|| t(locale, "providers.form.baseUrl.placeholder"))
}

pub(super) fn kind_label(kind: ProviderKind, locale: Locale) -> &'static str {
    match kind {
        ProviderKind::Openai => "OpenAI",
        ProviderKind::OpenaiCompatible => t(locale, "providers.protocol.openaiCompatible"),
        ProviderKind::Anthropic => t(locale, "providers.protocol.anthropic"),
        ProviderKind::Gemini => "Gemini",
        ProviderKind::Ollama => "Ollama",
    }
}

pub(super) fn model_count_label(locale: Locale, count: impl ToString) -> String {
    t_args(
        locale,
        "providers.models.count",
        &[("count", &count.to_string())],
    )
}

/// Read the stored API dialect. Anything other than `"responses"` is chat completions.
pub(super) fn pick_api_dialect(raw: Option<&str>) -> ApiDialect {
    if raw == Some("responses") {
        ApiDialect::Responses
    } else {
        ApiDialect::ChatCompletions
    }
}

/// OpenAI and OpenAI-compatible providers choose a dialect.
pub(super) fn supports_api_dialect(kind: ProviderKind) -> bool {
    matches!(kind, ProviderKind::Openai | ProviderKind::OpenaiCompatible)
}

pub(super) use rv_ai::UrlProblem;

/// Validate a provider base URL with the service's rules. `None` means it can be saved.
#[cfg_attr(
    not(feature = "test-support"),
    expect(
        unreachable_pub,
        reason = "Integration tests inspect settings behavior"
    )
)]
pub fn base_url_problem(
    kind: ProviderKind,
    raw_url: &str,
    allow_insecure_http: bool,
) -> Option<UrlProblem> {
    rv_ai::provider_base_url_problem(kind, raw_url, allow_insecure_http)
}

/// Localized provider base-URL error. `text` resolves a catalog key.
#[cfg_attr(
    not(feature = "test-support"),
    expect(
        unreachable_pub,
        reason = "Integration tests inspect settings behavior"
    )
)]
pub fn validate_base_url_input(
    kind: ProviderKind,
    raw_url: &str,
    allow_insecure_http: bool,
    text: impl Fn(&str) -> String,
) -> Option<String> {
    let problem = base_url_problem(kind, raw_url, allow_insecure_http)?;
    let key = match problem {
        UrlProblem::Required => "providers.form.baseUrl.required",
        UrlProblem::Invalid => "providers.form.baseUrl.invalid",
        UrlProblem::Insecure => "providers.form.baseUrl.insecure",
    };
    Some(text(key))
}

/// Localized RPC failure for provider operations.
pub(super) fn format_provider_error(
    error: &RpcErrorPayload,
    text: impl Fn(&str) -> String,
) -> String {
    let key = match error.code {
        RpcErrorCode::AlreadyExists => "providers.error.already-exists",
        RpcErrorCode::KeyringError => "providers.error.keyring-error",
        RpcErrorCode::SecretMissing => "providers.error.secret-missing",
        RpcErrorCode::AuthFailed => "providers.error.auth-failed",
        RpcErrorCode::RateLimited => "providers.error.rate-limited",
        RpcErrorCode::ProviderError => "providers.error.provider-error",
        RpcErrorCode::NetworkError => "providers.error.network-error",
        RpcErrorCode::Timeout => "providers.error.timeout",
        RpcErrorCode::InvalidArgument => "providers.error.invalid-argument",
        RpcErrorCode::NotFound => "providers.error.not-found",
        RpcErrorCode::Internal => "providers.error.internal",
        _ => "providers.error.unknown",
    };
    let localized = text(key);
    let message = error.message.trim();
    let detail = error.detail.as_deref().unwrap_or("").trim();
    let details = [message, detail]
        .into_iter()
        .filter(|part| !part.is_empty() && *part != localized)
        .collect::<Vec<_>>();
    if details.is_empty() {
        localized
    } else {
        format!("{localized} ({})", details.join(" · "))
    }
}

/// Key badge copy: configured, keyless (Ollama), or missing.
pub(super) fn key_badge_key(provider: &ProviderSummary) -> &'static str {
    if provider.has_api_key {
        "providers.key.configured"
    } else if provider.kind == ProviderKind::Ollama {
        "providers.key.noneBadge"
    } else {
        "providers.key.missing"
    }
}

/// Supported efforts for `(kind, model)` plus the highlighted default.
#[cfg_attr(
    not(feature = "test-support"),
    expect(
        unreachable_pub,
        reason = "Integration tests inspect settings behavior"
    )
)]
#[derive(Debug)]
pub struct ReasoningPreview {
    /// Efforts the model accepts. Empty means no reasoning support.
    pub supported: &'static [ReasoningEffort],
    /// Effort highlighted as the default, when the model supports any.
    pub default_effort: Option<ReasoningEffort>,
}

/// Preview reasoning rules for the provider kind and its current default model.
#[cfg_attr(
    not(feature = "test-support"),
    expect(
        unreachable_pub,
        reason = "Integration tests inspect settings behavior"
    )
)]
pub fn reasoning_preview(kind: ProviderKind, model: &str) -> ReasoningPreview {
    let supported = resolve_supported_reasoning_efforts(kind, model);
    ReasoningPreview {
        supported,
        default_effort: resolve_default_reasoning_effort(kind, model),
    }
}
