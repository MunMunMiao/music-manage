//! Loopback host policy shared by provider, MCP, OAuth and shell URL checks.

/// `true` only for `localhost`, `127.0.0.1`, `::1` and `[::1]` (ASCII case-insensitive).
///
/// Pass the host exactly as `url::Url::host_str` returns it: IPv4 is already canonical
/// (`127.1` becomes `127.0.0.1`) and IPv6 keeps its brackets. This is deliberately the
/// strictest policy any caller used: other `127.0.0.0/8` addresses, `0.0.0.0`, a
/// trailing-dot `localhost.`, and hosts with surrounding whitespace are not loopback.
pub fn is_loopback_host(host: &str) -> bool {
    ["localhost", "127.0.0.1", "::1", "[::1]"]
        .iter()
        .any(|candidate| host.eq_ignore_ascii_case(candidate))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loopback_policy_table() {
        for (host, loopback) in [
            ("localhost", true),
            ("LOCALHOST", true),
            ("LocalHost", true),
            ("127.0.0.1", true),
            ("::1", true),
            ("[::1]", true),
            ("localhost.", false),
            ("127.0.0.2", false),
            ("127.1", false),
            ("0.0.0.0", false),
            ("[::]", false),
            ("[0:0:0:0:0:0:0:1]", false),
            ("[::ffff:127.0.0.1]", false),
            (" localhost", false),
            ("localhost.example.com", false),
            ("example.com", false),
            ("", false),
        ] {
            assert_eq!(is_loopback_host(host), loopback, "{host:?}");
        }
    }
}
