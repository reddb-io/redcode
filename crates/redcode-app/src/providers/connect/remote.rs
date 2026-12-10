//! 1:1 port of `packages/app/src/providers/connect/remote.ts`.

use crate::runtime::server::registry::{ServerConnection, ServerConnectionAny, server_name};
use url::Url;

pub fn auth_server_name(server: &ServerConnectionAny) -> Option<String> {
    if ServerConnection::builtin(server) {
        return None;
    }

    if let ServerConnectionAny::Http(http_conn) = server
        && let Ok(parsed) = Url::parse(&http_conn.http.url)
        && let Some(host) = parsed.host_str()
        && matches!(host, "localhost" | "127.0.0.1" | "[::1]")
    {
        return None;
    }

    Some(server_name(Some(server), false))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runtime::server::persistence::{ServerHttp, ServerHttpBase};
    use crate::runtime::server::registry::{ServerExtension, ServerSidecar};

    fn contributed(key: &str, extension: &str, display_name: &str) -> ServerConnectionAny {
        ServerConnectionAny::Extension(ServerExtension {
            key: key.to_string(),
            extension: extension.to_string(),
            state: "ready".to_string(),
            connecting: false,
            authentication_required: false,
            managed: true,
            http: ServerHttpBase {
                url: "http://127.0.0.1:4096".to_string(),
                password: None,
            },
            display_name: Some(display_name.to_string()),
            label: None,
        })
    }

    fn http_server(url: &str) -> ServerConnectionAny {
        ServerConnectionAny::Http(ServerHttp {
            kind: "http".to_string(),
            http: ServerHttpBase {
                url: url.to_string(),
                password: None,
            },
            display_name: None,
            label: None,
        })
    }

    #[test]
    fn ssh_disclosure_uses_remote_identity_even_with_loopback_proxy() {
        let server = contributed("ssh:production", "ssh", "Production server");
        assert_eq!(auth_server_name(&server).as_deref(), Some("Production server"));
    }

    #[test]
    fn remote_disclosure_for_each_connection_kind() {
        let cases: Vec<(&str, ServerConnectionAny, Option<&str>)> = vec![
            (
                "local Desktop",
                ServerConnectionAny::Sidecar(ServerSidecar {
                    variant: "base".to_string(),
                    http: ServerHttpBase {
                        url: "http://127.0.0.1:4096".to_string(),
                        password: None,
                    },
                    display_name: None,
                    label: None,
                }),
                None,
            ),
            ("localhost HTTP", http_server("http://localhost:4096"), None),
            ("IPv4 loopback HTTP", http_server("http://127.0.0.1:4096"), None),
            ("IPv6 loopback HTTP", http_server("http://[::1]:4096"), None),
            ("WSL", contributed("wsl:Ubuntu", "wsl", "Ubuntu"), Some("Ubuntu")),
            (
                "remote HTTP",
                http_server("https://production.example"),
                Some("production.example"),
            ),
        ];

        for (name, server, expected) in cases {
            assert_eq!(auth_server_name(&server).as_deref(), expected, "case: {name}");
        }
    }
}
