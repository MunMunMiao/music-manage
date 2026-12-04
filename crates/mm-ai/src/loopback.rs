//! Loopback HTTP clients that skip the system proxy.
//!
//! macOS SystemConfiguration can list `127.0.0.0/8` in `ExceptionsList`.
//! reqwest does not treat that IPv4 CIDR as a no-proxy match, so a client that
//! honors the system proxy sends `http://127.0.0.1` to the proxy. Callers that
//! already know the URL is loopback build with `ClientBuilder::no_proxy`.

use std::sync::OnceLock;
use std::time::Duration;

use url::Url;

const DEFAULT_CONNECT_TIMEOUT: Duration = Duration::from_secs(10);

/// `true` when `raw` is an absolute URL whose host passes [`mm_core::is_loopback_host`].
pub(crate) fn is_loopback_url(raw: &str) -> bool {
    let Ok(parsed) = Url::parse(raw.trim()) else {
        return false;
    };
    parsed.host_str().is_some_and(mm_core::is_loopback_host)
}

/// Client for `url`. Loopback hosts are built with `.no_proxy()`.
pub(crate) fn reqwest_client_for_url(
    url: &str,
    redirect: reqwest::redirect::Policy,
    timeout: Option<Duration>,
) -> reqwest::Client {
    build_http_client(is_loopback_url(url), redirect, timeout)
}

/// System-proxy client, or a `.no_proxy()` client when `loopback` is set.
/// Enables `tcp_nodelay` for low-latency SSE streaming and bounds TCP connect time.
pub(crate) fn build_http_client(
    loopback: bool,
    redirect: reqwest::redirect::Policy,
    timeout: Option<Duration>,
) -> reqwest::Client {
    let connect_timeout =
        timeout.map_or(DEFAULT_CONNECT_TIMEOUT, |t| t.min(DEFAULT_CONNECT_TIMEOUT));
    let mut builder = reqwest::Client::builder()
        .redirect(redirect)
        .tcp_nodelay(true)
        .connect_timeout(connect_timeout);
    if loopback {
        builder = builder.no_proxy();
    }
    if let Some(timeout) = timeout {
        builder = builder.timeout(timeout);
    }
    builder.build().unwrap_or_else(|_| reqwest::Client::new())
}

pub(crate) fn same_origin_redirects() -> reqwest::redirect::Policy {
    reqwest::redirect::Policy::custom(|attempt| {
        if attempt.previous().len() >= 10 {
            return attempt.error("too many redirects");
        }
        if attempt
            .previous()
            .first()
            .is_some_and(|url| url.origin() == attempt.url().origin())
        {
            attempt.follow()
        } else {
            attempt.stop()
        }
    })
}

/// Fire-and-forget GET that skips the system proxy.
///
/// Runs on the current Tokio runtime. Outside a runtime, a background thread
/// drives a current-thread runtime so desktop shells can follow loopback URLs.
pub fn spawn_loopback_get(url: &str) {
    let url = url.to_owned();
    let task = async move {
        let client = build_http_client(
            true,
            reqwest::redirect::Policy::limited(10),
            Some(Duration::from_secs(10)),
        );
        let _ = client.get(url).send().await;
    };
    if let Ok(handle) = tokio::runtime::Handle::try_current() {
        drop(handle.spawn(task));
    } else {
        std::thread::spawn(move || {
            if let Ok(runtime) = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
            {
                runtime.block_on(task);
            }
        });
    }
}

/// Process-wide `.no_proxy()` client for Rig providers aimed at loopback.
pub(crate) fn loopback_reqwest_client() -> reqwest::Client {
    static CLIENT: OnceLock<reqwest::Client> = OnceLock::new();
    CLIENT
        .get_or_init(|| build_http_client(true, reqwest::redirect::Policy::default(), None))
        .clone()
}
