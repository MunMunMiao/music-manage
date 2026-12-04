//! Provider catalog and encrypted API keys.
//!
//! Behavior matches `electron/backend/ai/providers-repo.ts`. Plaintext keys
//! never appear on [`ProviderSummary`].

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

use mm_core::{
    CreateProviderInput, ProviderKind, ProviderSummary, ProviderTestResult, RpcErrorCode,
    UpdateProviderInput,
};
use mm_db::{LibraryDatabase, OptionalExtension};
use mm_secrets::SecretStore;
use reqwest::header::{HeaderMap, HeaderValue};
use serde_json::Value;
use url::Url;

use crate::error::{ServiceError, ServiceResult};
use crate::url_policy::{UrlProblem, provider_base_url_problem};

const SECRET_NAMESPACE: &str = "provider";

macro_rules! map_provider_row {
    ($row:expr) => {{
        let row = $row;
        Ok(ProviderRow {
            id: row.get(0)?,
            kind: row.get(1)?,
            name: row.get(2)?,
            base_url: row.get(3)?,
            default_model: row.get(4)?,
            visible_models: row.get(5)?,
            options: row.get(6)?,
            enabled: row.get::<_, i64>(7)? != 0,
            is_default: row.get::<_, i64>(8)? != 0,
            created_at: row.get(9)?,
        })
    }};
}

#[derive(Clone, Debug)]
pub struct ProbeRequest {
    pub url: String,
    pub headers: Vec<(String, String)>,
}

#[derive(Debug, Clone)]
pub struct ProvidersRepository {
    db: LibraryDatabase,
    secrets: SecretStore,
    /// Honors the user/system proxy for external providers (built lazily on first probe).
    http: Arc<OnceLock<reqwest::Client>>,
    /// `.no_proxy()` client (built lazily). macOS CIDR exceptions are not applied by reqwest.
    loopback_http: Arc<OnceLock<reqwest::Client>>,
}

impl ProvidersRepository {
    pub fn new(db: LibraryDatabase, secrets: SecretStore) -> Self {
        Self {
            db,
            secrets,
            http: Arc::new(OnceLock::new()),
            loopback_http: Arc::new(OnceLock::new()),
        }
    }

    fn http_client(&self) -> &reqwest::Client {
        self.http.get_or_init(|| {
            crate::loopback::build_http_client(false, reqwest::redirect::Policy::limited(10), None)
        })
    }

    fn loopback_http_client(&self) -> &reqwest::Client {
        self.loopback_http.get_or_init(|| {
            crate::loopback::build_http_client(true, reqwest::redirect::Policy::limited(10), None)
        })
    }

    pub fn database(&self) -> &LibraryDatabase {
        &self.db
    }

    pub fn secrets(&self) -> &SecretStore {
        &self.secrets
    }

    pub fn list_providers(&self) -> ServiceResult<Vec<ProviderSummary>> {
        let keyed = self.secrets.list_keys(SECRET_NAMESPACE)?;
        let keyed: BTreeSet<String> = keyed.into_iter().collect();
        let rows = self.db.with_conn(|conn| {
            let mut stmt = conn.prepare_cached(
                r#"SELECT "id", "kind", "name", "base_url", "default_model", "visible_models",
                          "options", "enabled", "is_default", "created_at"
                   FROM "providers" ORDER BY "id" ASC"#,
            )?;
            let rows = stmt
                .query_map([], |row| map_provider_row!(row))
                .map_err(mm_db::DatabaseError::from)?
                .collect::<Result<Vec<_>, _>>()
                .map_err(mm_db::DatabaseError::from)?;
            Ok(rows)
        })?;
        Ok(rows
            .into_iter()
            .map(|row| {
                let id = row.id.to_string();
                row.into_summary(keyed.contains(&id))
            })
            .collect())
    }

    pub fn get_provider(&self, id: i64) -> ServiceResult<ProviderSummary> {
        let row = self.fetch_row(id)?;
        let has_api_key = self.secrets.has_secret(SECRET_NAMESPACE, &id.to_string())?;
        Ok(row.into_summary(has_api_key))
    }

    /// Provider row plus the resolved credential used by adapters.
    /// Decryption failures surface as keyring errors and never as an empty key.
    pub fn get_provider_with_secret(&self, id: i64) -> ServiceResult<(ProviderSummary, String)> {
        let provider = self.get_provider(id)?;
        let api_key = self.resolve_api_key(&provider)?;
        Ok((provider, api_key))
    }

    pub fn resolve_default_provider(&self) -> ServiceResult<Option<ProviderSummary>> {
        let all = self.list_providers()?;
        Ok(all
            .iter()
            .find(|provider| provider.is_default && provider.enabled)
            .cloned()
            .or_else(|| all.into_iter().find(|provider| provider.enabled)))
    }

    pub fn create_provider(&self, input: CreateProviderInput) -> ServiceResult<ProviderSummary> {
        let name = input.name.trim().to_owned();
        let model = input.default_model.trim().to_owned();
        if name.is_empty() || model.is_empty() {
            return Err(ServiceError::new(
                RpcErrorCode::InvalidArgument,
                "Provider name and default model must be non-empty",
            ));
        }
        if self.name_taken(&name, None)? {
            return Err(ServiceError::new(
                RpcErrorCode::AlreadyExists,
                format!("Provider \"{name}\" already exists"),
            ));
        }
        let options = input.options.clone().unwrap_or_default();
        let allow_insecure =
            options.get("allowInsecureHttp").and_then(Value::as_bool) == Some(true);
        let base_url = validate_provider_base_url(
            input.kind,
            input.base_url.as_deref().unwrap_or(""),
            allow_insecure,
        )?;
        let count = self.db.with_conn(|conn| {
            conn.prepare_cached(r#"SELECT COUNT("id") FROM "providers""#)?
                .query_row([], |row| row.get::<_, i64>(0))
                .map_err(mm_db::DatabaseError::from)
        })?;
        let should_default = input.is_default == Some(true) || count == 0;
        let enabled = input.enabled.unwrap_or(true);
        let visible = input
            .visible_models
            .clone()
            .unwrap_or_else(|| vec![model.clone()]);
        let now = mm_core::now_iso();
        if should_default {
            self.db.with_conn(|conn| {
                conn.prepare_cached(r#"UPDATE "providers" SET "is_default" = 0"#)?
                    .execute([])
                    .map_err(mm_db::DatabaseError::from)?;
                Ok(())
            })?;
        }
        let id = self.db.with_conn(|conn| {
            conn.prepare_cached(
                r#"INSERT INTO "providers"
                   ("kind", "name", "base_url", "default_model", "options", "visible_models", "enabled", "is_default", "created_at")
                   VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)"#,
            )?
            .execute((
                input.kind.as_str(),
                &name,
                &base_url,
                &model,
                serde_json::to_string(&options).unwrap_or_else(|_| "{}".to_owned()),
                serde_json::to_string(&visible).unwrap_or_else(|_| "[]".to_owned()),
                i64::from(enabled),
                i64::from(should_default),
                &now,
            ))
            .map_err(mm_db::DatabaseError::from)?;
            Ok(conn.last_insert_rowid())
        })?;
        if let Some(trimmed) = input
            .api_key
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
            && let Err(error) = self
                .secrets
                .set_secret(SECRET_NAMESPACE, &id.to_string(), trimmed)
        {
            let _ = self.db.with_conn(|conn| {
                conn.prepare_cached(r#"DELETE FROM "providers" WHERE "id" = ?1"#)?
                    .execute([id])
                    .map_err(mm_db::DatabaseError::from)?;
                Ok(())
            });
            return Err(error.into());
        }
        self.get_provider(id)
    }

    pub fn update_provider(&self, input: UpdateProviderInput) -> ServiceResult<ProviderSummary> {
        let current = self.get_provider(input.id)?;
        let next_name = input
            .name
            .as_deref()
            .map(str::trim)
            .unwrap_or(current.name.as_str())
            .to_owned();
        let next_model = input
            .default_model
            .as_deref()
            .map(str::trim)
            .unwrap_or(current.default_model.as_str())
            .to_owned();
        if next_name.is_empty() || next_model.is_empty() {
            return Err(ServiceError::new(
                RpcErrorCode::InvalidArgument,
                "Provider name and default model must be non-empty",
            ));
        }
        if next_name != current.name && self.name_taken(&next_name, Some(input.id))? {
            return Err(ServiceError::new(
                RpcErrorCode::AlreadyExists,
                format!("Provider \"{next_name}\" already exists"),
            ));
        }
        let next_options = input.options.clone().unwrap_or(current.options.clone());
        let allow_insecure = next_options
            .get("allowInsecureHttp")
            .and_then(Value::as_bool)
            == Some(true);
        let next_base = if input.base_url.is_some() || input.options.is_some() {
            validate_provider_base_url(
                current.kind,
                input.base_url.as_deref().unwrap_or(&current.base_url),
                allow_insecure,
            )?
        } else {
            current.base_url.clone()
        };
        let visible = input
            .visible_models
            .clone()
            .unwrap_or(current.visible_models.clone());
        let enabled = input.enabled.unwrap_or(current.enabled);
        self.db.with_conn(|conn| {
            conn.prepare_cached(
                r#"UPDATE "providers"
                   SET "name" = ?1, "base_url" = ?2, "default_model" = ?3, "options" = ?4,
                       "visible_models" = ?5, "enabled" = ?6
                   WHERE "id" = ?7"#,
            )?
            .execute((
                &next_name,
                &next_base,
                &next_model,
                serde_json::to_string(&next_options).unwrap_or_else(|_| "{}".to_owned()),
                serde_json::to_string(&visible).unwrap_or_else(|_| "[]".to_owned()),
                i64::from(enabled),
                input.id,
            ))
            .map_err(mm_db::DatabaseError::from)?;
            Ok(())
        })?;
        self.get_provider(input.id)
    }

    pub fn set_default_provider(&self, id: i64) -> ServiceResult<ProviderSummary> {
        let target = self.get_provider(id)?;
        if !target.enabled {
            return Err(ServiceError::new(
                RpcErrorCode::Conflict,
                format!(
                    "Disabled provider \"{}\" cannot be set as default",
                    target.name
                ),
            ));
        }
        self.db.with_conn(|conn| {
            conn.prepare_cached(r#"UPDATE "providers" SET "is_default" = 0"#)?
                .execute([])
                .map_err(mm_db::DatabaseError::from)?;
            conn.prepare_cached(r#"UPDATE "providers" SET "is_default" = 1 WHERE "id" = ?1"#)?
                .execute([id])
                .map_err(mm_db::DatabaseError::from)?;
            Ok(())
        })?;
        self.get_provider(id)
    }

    pub fn delete_provider(&self, id: i64) -> ServiceResult<()> {
        let target = self.get_provider(id)?;
        self.db.with_conn(|conn| {
            conn.prepare_cached(r#"DELETE FROM "providers" WHERE "id" = ?1"#)?
                .execute([id])
                .map_err(mm_db::DatabaseError::from)?;
            Ok(())
        })?;
        self.secrets
            .delete_secret(SECRET_NAMESPACE, &id.to_string())?;
        if target.is_default {
            let next = self.db.with_conn(|conn| {
                conn.prepare_cached(
                    r#"SELECT "id" FROM "providers" WHERE "enabled" = 1 ORDER BY "id" ASC LIMIT 1"#,
                )?
                .query_row([], |row| row.get::<_, i64>(0))
                .optional()
                .map_err(mm_db::DatabaseError::from)
            })?;
            if let Some(next_id) = next {
                self.db.with_conn(|conn| {
                    conn.prepare_cached(
                        r#"UPDATE "providers" SET "is_default" = 1 WHERE "id" = ?1"#,
                    )?
                    .execute([next_id])
                    .map_err(mm_db::DatabaseError::from)?;
                    Ok(())
                })?;
            }
        }
        Ok(())
    }

    pub fn set_api_key(&self, id: i64, api_key: &str) -> ServiceResult<()> {
        self.get_provider(id)?;
        let trimmed = api_key.trim();
        if trimmed.is_empty() {
            return Err(ServiceError::new(
                RpcErrorCode::InvalidArgument,
                "API key must be non-empty",
            ));
        }
        self.secrets
            .set_secret(SECRET_NAMESPACE, &id.to_string(), trimmed)?;
        Ok(())
    }

    pub fn clear_api_key(&self, id: i64) -> ServiceResult<()> {
        self.get_provider(id)?;
        self.secrets
            .delete_secret(SECRET_NAMESPACE, &id.to_string())?;
        Ok(())
    }

    pub fn resolve_api_key(&self, provider: &ProviderSummary) -> ServiceResult<String> {
        let key = provider.id.to_string();
        match provider.kind {
            ProviderKind::Ollama => Ok(self
                .secrets
                .get_secret(SECRET_NAMESPACE, &key)?
                .unwrap_or_default()),
            ProviderKind::OpenaiCompatible => Ok(self
                .secrets
                .get_secret(SECRET_NAMESPACE, &key)?
                .unwrap_or_else(|| "local".to_owned())),
            _ => self
                .secrets
                .require_secret(SECRET_NAMESPACE, &key)
                .map_err(Into::into),
        }
    }

    pub async fn list_models(&self, id: i64, timeout: Duration) -> ServiceResult<Vec<String>> {
        let provider = self.get_provider(id)?;
        let api_key = self.resolve_api_key(&provider)?;
        let probe = build_models_probe_request(&provider, &api_key);
        let mut headers = HeaderMap::new();
        for (name, value) in &probe.headers {
            if let (Ok(name), Ok(value)) = (
                reqwest::header::HeaderName::from_bytes(name.as_bytes()),
                HeaderValue::from_str(value),
            ) {
                headers.insert(name, value);
            }
        }
        let http = if crate::loopback::is_loopback_url(&probe.url) {
            self.loopback_http_client()
        } else {
            self.http_client()
        };
        let response = http
            .get(&probe.url)
            .headers(headers)
            .timeout(timeout)
            .send()
            .await
            .map_err(|error| classify_transport_error(&error, &provider.name))?;
        let status = response.status();
        if !status.is_success() {
            let body = response.text().await.unwrap_or_default();
            return Err(classify_http_status(status.as_u16(), &body, &provider.name));
        }
        let body = response.text().await.unwrap_or_default();
        Ok(parse_model_ids(&body, &provider.default_model))
    }

    pub async fn test_connection(&self, id: i64) -> ServiceResult<ProviderTestResult> {
        let started = Instant::now();
        let models = self.list_models(id, Duration::from_secs(10)).await?;
        let latency_ms = (started.elapsed().as_secs_f64() * 1000.0).round().max(1.0);
        Ok(ProviderTestResult {
            ok: true,
            latency_ms,
            model_count: models.len() as i64,
        })
    }

    fn fetch_row(&self, id: i64) -> ServiceResult<ProviderRow> {
        let row = self.db.with_conn(|conn| {
            let mut stmt = conn.prepare_cached(
                r#"SELECT "id", "kind", "name", "base_url", "default_model", "visible_models",
                          "options", "enabled", "is_default", "created_at"
                   FROM "providers" WHERE "id" = ?1"#,
            )?;
            stmt.query_row([id], |row| map_provider_row!(row))
                .optional()
                .map_err(mm_db::DatabaseError::from)
        })?;
        row.ok_or_else(|| {
            ServiceError::new(
                RpcErrorCode::NotFound,
                format!("Provider {id} was not found"),
            )
        })
    }

    fn name_taken(&self, name: &str, exclude: Option<i64>) -> ServiceResult<bool> {
        self.db
            .with_conn(|conn| {
                let found = if let Some(exclude) = exclude {
                    conn.prepare_cached(
                        r#"SELECT "id" FROM "providers" WHERE "name" = ?1 AND "id" != ?2"#,
                    )?
                    .query_row((name, exclude), |row| row.get::<_, i64>(0))
                    .optional()?
                } else {
                    conn.prepare_cached(r#"SELECT "id" FROM "providers" WHERE "name" = ?1"#)?
                        .query_row([name], |row| row.get::<_, i64>(0))
                        .optional()?
                };
                Ok(found.is_some())
            })
            .map_err(Into::into)
    }
}

#[derive(Clone)]
struct ProviderRow {
    id: i64,
    kind: String,
    name: String,
    base_url: String,
    default_model: String,
    visible_models: String,
    options: String,
    enabled: bool,
    is_default: bool,
    created_at: Option<String>,
}

impl ProviderRow {
    fn into_summary(self, has_api_key: bool) -> ProviderSummary {
        ProviderSummary {
            id: self.id,
            kind: parse_kind(&self.kind),
            name: self.name,
            base_url: self.base_url,
            default_model: self.default_model,
            visible_models: parse_string_array(&self.visible_models),
            options: parse_object(&self.options),
            enabled: self.enabled,
            is_default: self.is_default,
            has_api_key,
            created_at: self.created_at,
        }
    }
}

fn parse_kind(raw: &str) -> ProviderKind {
    match raw {
        "openai" => ProviderKind::Openai,
        "anthropic" => ProviderKind::Anthropic,
        "gemini" => ProviderKind::Gemini,
        "ollama" => ProviderKind::Ollama,
        _ => ProviderKind::OpenaiCompatible,
    }
}

fn parse_object(raw: &str) -> BTreeMap<String, Value> {
    serde_json::from_str::<BTreeMap<String, Value>>(raw).unwrap_or_default()
}

fn parse_string_array(raw: &str) -> Vec<String> {
    serde_json::from_str::<Vec<String>>(raw).unwrap_or_default()
}

/// The saved form of `raw_base_url`, or why [`provider_base_url_problem`] rejects it.
pub fn validate_provider_base_url(
    kind: ProviderKind,
    raw_base_url: &str,
    allow_insecure_http: bool,
) -> ServiceResult<String> {
    let trimmed = raw_base_url.trim().trim_end_matches('/').to_owned();
    let invalid = |message: String| ServiceError::new(RpcErrorCode::InvalidArgument, message);
    match provider_base_url_problem(kind, raw_base_url, allow_insecure_http) {
        Some(UrlProblem::Required) => Err(invalid(
            "OpenAI-compatible providers require a base URL".to_owned(),
        )),
        Some(UrlProblem::Invalid) => Err(invalid(format!("Invalid provider base URL: {trimmed}"))),
        Some(UrlProblem::Insecure) => {
            let host = Url::parse(&trimmed)
                .ok()
                .and_then(|parsed| parsed.host_str().map(str::to_owned))
                .unwrap_or_default();
            Err(invalid(format!(
                "Insecure HTTP base URL rejected for non-loopback host \"{host}\""
            )))
        }
        None if trimmed.is_empty() => Ok(if kind == ProviderKind::Ollama {
            "http://127.0.0.1:11434".to_owned()
        } else {
            String::new()
        }),
        None => Ok(trimmed),
    }
}

pub fn build_models_probe_request(provider: &ProviderSummary, api_key: &str) -> ProbeRequest {
    let configured = provider.base_url.trim().trim_end_matches('/').to_owned();
    if provider.kind == ProviderKind::Anthropic {
        let base = if configured.is_empty() {
            "https://api.anthropic.com".to_owned()
        } else {
            configured
        };
        let url = if base.ends_with("/models") {
            base
        } else if base.ends_with("/v1") {
            format!("{base}/models")
        } else {
            format!("{base}/v1/models")
        };
        return ProbeRequest {
            url,
            headers: vec![
                ("x-api-key".to_owned(), api_key.to_owned()),
                ("anthropic-version".to_owned(), "2023-06-01".to_owned()),
            ],
        };
    }
    if provider.kind == ProviderKind::Gemini {
        let base = if configured.is_empty() {
            "https://generativelanguage.googleapis.com".to_owned()
        } else {
            configured
        };
        let url = if base.ends_with("/models") {
            base
        } else if base.ends_with("/v1beta") || base.ends_with("/v1") {
            format!("{base}/models")
        } else {
            format!("{base}/v1beta/models")
        };
        return ProbeRequest {
            url,
            headers: vec![("x-goog-api-key".to_owned(), api_key.to_owned())],
        };
    }
    if provider.kind == ProviderKind::Ollama {
        let base = if configured.is_empty() {
            "http://127.0.0.1:11434".to_owned()
        } else {
            configured
        };
        let url = if base.ends_with("/api/tags") {
            base
        } else if base.ends_with("/api") {
            format!("{base}/tags")
        } else {
            format!("{base}/api/tags")
        };
        return ProbeRequest {
            url,
            headers: bearer_headers(api_key),
        };
    }
    let base = if configured.is_empty() {
        "https://api.openai.com/v1".to_owned()
    } else {
        configured
    };
    let url = if base.ends_with("/models") {
        base
    } else {
        format!("{base}/models")
    };
    ProbeRequest {
        url,
        headers: bearer_headers(api_key),
    }
}

fn bearer_headers(api_key: &str) -> Vec<(String, String)> {
    if api_key.is_empty() {
        Vec::new()
    } else {
        vec![("Authorization".to_owned(), format!("Bearer {api_key}"))]
    }
}

fn parse_model_ids(body: &str, default_model: &str) -> Vec<String> {
    let Ok(value) = serde_json::from_str::<Value>(body) else {
        return vec![default_model.to_owned()];
    };
    let Some(object) = value.as_object() else {
        return vec![default_model.to_owned()];
    };
    let mut ids = Vec::new();
    let mut push = |id: &str| {
        if !ids.iter().any(|existing: &String| existing == id) {
            ids.push(id.to_owned());
        }
    };
    if let Some(data) = object.get("data") {
        let Some(data) = data.as_array() else {
            return vec![default_model.to_owned()];
        };
        for entry in data {
            let Some(id) = entry.get("id").and_then(Value::as_str) else {
                return vec![default_model.to_owned()];
            };
            if !id.trim().is_empty() {
                push(id);
            }
        }
    }
    if let Some(models) = object.get("models") {
        let Some(models) = models.as_array() else {
            return vec![default_model.to_owned()];
        };
        for entry in models {
            let Some(entry) = entry.as_object() else {
                return vec![default_model.to_owned()];
            };
            if ["id", "name"]
                .iter()
                .any(|key| entry.get(*key).is_some_and(|value| !value.is_string()))
            {
                return vec![default_model.to_owned()];
            }
            let raw = entry
                .get("id")
                .and_then(Value::as_str)
                .or_else(|| entry.get("name").and_then(Value::as_str))
                .unwrap_or("");
            let clean = raw.strip_prefix("models/").unwrap_or(raw);
            if !clean.is_empty() {
                push(clean);
            }
        }
    }
    if ids.is_empty() {
        vec![default_model.to_owned()]
    } else {
        ids
    }
}

fn classify_http_status(status: u16, body: &str, provider_name: &str) -> ServiceError {
    let snippet = mm_secrets::redact_sensitive_text(&body.chars().take(240).collect::<String>());
    if status == 401 || status == 403 {
        return ServiceError::new(
            RpcErrorCode::AuthFailed,
            format!("Authentication failed for \"{provider_name}\" ({status}): {snippet}"),
        );
    }
    if status == 429 {
        return ServiceError::new(
            RpcErrorCode::RateLimited,
            format!("Rate limited by \"{provider_name}\" (429): {snippet}"),
        );
    }
    if status >= 500 {
        return ServiceError::new(
            RpcErrorCode::ProviderError,
            format!("Provider \"{provider_name}\" returned {status}: {snippet}"),
        );
    }
    ServiceError::new(
        RpcErrorCode::ProviderError,
        format!("Provider \"{provider_name}\" failed with status {status}: {snippet}"),
    )
}

fn classify_transport_error(error: &reqwest::Error, provider_name: &str) -> ServiceError {
    let message = mm_secrets::redact_sensitive_text(&error.to_string());
    if error.is_timeout() {
        return ServiceError::new(
            RpcErrorCode::Timeout,
            format!("Timed out connecting to \"{provider_name}\""),
        );
    }
    ServiceError::new(
        RpcErrorCode::NetworkError,
        format!("Network error connecting to \"{provider_name}\": {message}"),
    )
}

pub(crate) fn compat_api(options: &BTreeMap<String, Value>) -> &'static str {
    let responses = if let Some(api) = options.get("api") {
        api.as_str() == Some("responses")
    } else {
        ["apiStyle", "wireApi"]
            .iter()
            .any(|key| options.get(*key).and_then(Value::as_str) == Some("responses"))
    };
    if responses {
        "responses"
    } else {
        "chat-completions"
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mm_secrets::AesGcmCipher;

    #[test]
    fn providers_repository_defers_http_client_construction_until_used() {
        let db = LibraryDatabase::open_in_memory().unwrap();
        let secrets = SecretStore::new(db.connection().clone(), Arc::new(AesGcmCipher::generate()));
        let repo = ProvidersRepository::new(db, secrets);
        assert!(repo.http.get().is_none());
        assert!(repo.loopback_http.get().is_none());

        let cloned = repo.clone();
        let _ = cloned.loopback_http_client();
        assert!(repo.loopback_http.get().is_some());
        assert!(repo.http.get().is_none());

        let _ = repo.http_client();
        assert!(cloned.http.get().is_some());
    }
}
