//! Which provider base URLs and MCP server URLs may be saved.
//!
//! The settings forms show these problems inline; [`crate::validate_provider_base_url`] and
//! [`crate::validate_mcp_url`] enforce the same rules when the service saves the value.

use rv_core::{ProviderKind, is_loopback_host};
use url::Url;

/// Why a provider base URL or MCP server URL cannot be saved.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UrlProblem {
    /// The URL is empty where one is required.
    Required,
    /// The text is not an absolute `http` or `https` URL.
    Invalid,
    /// Plain HTTP to a non-loopback host without `allowInsecureHttp`.
    Insecure,
}

/// `None` when `raw` can be saved as the base URL of a `kind` provider.
///
/// Surrounding whitespace and trailing `/` are ignored. An empty value is allowed except
/// for OpenAI-compatible providers, which have no default endpoint.
pub fn provider_base_url_problem(
    kind: ProviderKind,
    raw: &str,
    allow_insecure_http: bool,
) -> Option<UrlProblem> {
    let trimmed = raw.trim().trim_end_matches('/');
    if trimmed.is_empty() {
        return (kind == ProviderKind::OpenaiCompatible).then_some(UrlProblem::Required);
    }
    http_url_problem(trimmed, allow_insecure_http)
}

/// `None` when `raw` can be saved as an MCP server URL.
pub fn mcp_url_problem(raw: &str, allow_insecure_http: bool) -> Option<UrlProblem> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Some(UrlProblem::Required);
    }
    http_url_problem(trimmed, allow_insecure_http)
}

fn http_url_problem(trimmed: &str, allow_insecure_http: bool) -> Option<UrlProblem> {
    let Ok(parsed) = Url::parse(trimmed) else {
        return Some(UrlProblem::Invalid);
    };
    match parsed.scheme() {
        "https" => None,
        "http" if allow_insecure_http || parsed.host_str().is_some_and(is_loopback_host) => None,
        "http" => Some(UrlProblem::Insecure),
        _ => Some(UrlProblem::Invalid),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn provider_and_mcp_urls_reject_public_http_and_accept_loopback() {
        assert_eq!(
            provider_base_url_problem(ProviderKind::Openai, "", false),
            None
        );
        assert_eq!(
            provider_base_url_problem(ProviderKind::OpenaiCompatible, " / ", false),
            Some(UrlProblem::Required)
        );
        assert_eq!(
            provider_base_url_problem(ProviderKind::OpenaiCompatible, "notaurl", false),
            Some(UrlProblem::Invalid)
        );
        assert_eq!(
            provider_base_url_problem(ProviderKind::Ollama, "http://127.0.0.1:11434", false),
            None
        );
        assert_eq!(
            provider_base_url_problem(ProviderKind::Openai, "http://example.com/v1", false),
            Some(UrlProblem::Insecure)
        );
        assert_eq!(
            provider_base_url_problem(ProviderKind::Openai, "http://example.com/v1", true),
            None
        );
        assert_eq!(mcp_url_problem("http://localhost/mcp", false), None);
        assert_eq!(mcp_url_problem("http://[::1]:9/mcp", false), None);
        assert_eq!(
            mcp_url_problem("http://127.0.0.2/mcp", false),
            Some(UrlProblem::Insecure)
        );
        assert_eq!(
            mcp_url_problem("ftp://example.com", true),
            Some(UrlProblem::Invalid)
        );
        assert_eq!(mcp_url_problem("  ", true), Some(UrlProblem::Required));
    }
}
