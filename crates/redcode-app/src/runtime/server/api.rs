//! 1:1 port of `packages/app/src/runtime/server/api.ts`.

use crate::runtime::server::persistence::ServerHttpBase;
use crate::schema::client_presence;
use crate::util::base64::bytes_to_base64;
use std::collections::BTreeMap;

pub const MEDIA_URI_CAPABILITY: &str = "experimental-media-uri";
pub const CAPABILITIES_HEADER: &str = "X-OpenCode-Capabilities";

pub fn auth_token_from_credentials(password: &str) -> String {
    bytes_to_base64(format!("opencode:{password}").as_bytes())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ClientSurface {
    Desktop,
    Web,
}

impl ClientSurface {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Desktop => "desktop",
            Self::Web => "web",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ClientInfo {
    pub id: String,
    pub surface: ClientSurface,
    pub version: Option<String>,
}

/// Set `media_refs: Some(false)` for self-contained reads such as transcript export.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ServerRequestOptions {
    pub headers: BTreeMap<String, String>,
    pub media_refs: Option<bool>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ServerApi {
    pub base_url: String,
    pub base_headers: BTreeMap<String, String>,
}

impl ServerApi {
    /// Builds final headers for a standard (non-media-capability) request.
    pub fn request_headers(&self, options: Option<&ServerRequestOptions>) -> BTreeMap<String, String> {
        let mut headers = self.base_headers.clone();
        if let Some(opts) = options {
            for (k, v) in &opts.headers {
                headers.insert(k.clone(), v.clone());
            }
        }
        headers
    }

    /// Builds final headers for `message.list` and `session.message.get`, opting into
    /// `experimental-media-uri` unless `media_refs == Some(false)`.
    pub fn media_request_headers(
        &self,
        options: Option<&ServerRequestOptions>,
    ) -> BTreeMap<String, String> {
        let mut headers = self.request_headers(options);
        if options.and_then(|o| o.media_refs) != Some(false) {
            headers.insert(
                CAPABILITIES_HEADER.to_string(),
                MEDIA_URI_CAPABILITY.to_string(),
            );
        }
        headers
    }
}

pub fn create_api_for_server(server: &ServerHttpBase, client: Option<&ClientInfo>) -> ServerApi {
    let mut headers = BTreeMap::new();
    if let Some(ref password) = server.password
        && !password.is_empty()
    {
        headers.insert(
            "Authorization".to_string(),
            format!("Basic {}", auth_token_from_credentials(password)),
        );
    }
    if let Some(client) = client {
        headers.insert(
            client_presence::SURFACE_HEADER.to_string(),
            client.surface.as_str().to_string(),
        );
        headers.insert(
            client_presence::CLIENT_ID_HEADER.to_string(),
            client.id.clone(),
        );
        if let Some(ref version) = client.version
            && !version.is_empty()
        {
            headers.insert(client_presence::VERSION_HEADER.to_string(), version.clone());
        }
    }
    ServerApi {
        base_url: server.url.clone(),
        base_headers: headers,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn auth_token_ignores_legacy_username_and_encodes_opencode_prefix() {
        assert_eq!(
            auth_token_from_credentials("secret"),
            bytes_to_base64(b"opencode:secret")
        );
    }

    #[test]
    fn media_capability_opts_message_reads_in_and_respects_media_refs_false() {
        let api = create_api_for_server(
            &ServerHttpBase {
                url: "http://redcode.test".to_string(),
                password: None,
            },
            None,
        );

        let message_headers = api.media_request_headers(None);
        let info_headers = api.request_headers(None);
        assert_eq!(
            message_headers.get(CAPABILITIES_HEADER).map(String::as_str),
            Some(MEDIA_URI_CAPABILITY)
        );
        assert_eq!(info_headers.get(CAPABILITIES_HEADER), None);

        let export_headers = api.media_request_headers(Some(&ServerRequestOptions {
            headers: BTreeMap::new(),
            media_refs: Some(false),
        }));
        assert_eq!(export_headers.get(CAPABILITIES_HEADER), None);
    }

    #[test]
    fn identifies_desktop_or_web_client_on_every_server_request() {
        let api = create_api_for_server(
            &ServerHttpBase {
                url: "http://redcode.test".to_string(),
                password: Some("pw".to_string()),
            },
            Some(&ClientInfo {
                id: "window-one".to_string(),
                surface: ClientSurface::Desktop,
                version: Some("0.1.0".to_string()),
            }),
        );
        let headers = api.request_headers(None);
        assert_eq!(
            headers
                .get(client_presence::CLIENT_ID_HEADER)
                .map(String::as_str),
            Some("window-one")
        );
        assert_eq!(
            headers
                .get(client_presence::SURFACE_HEADER)
                .map(String::as_str),
            Some("desktop")
        );
        assert_eq!(
            headers
                .get(client_presence::VERSION_HEADER)
                .map(String::as_str),
            Some("0.1.0")
        );
        assert_eq!(
            headers.get("Authorization").map(String::as_str),
            Some("Basic b3BlbmNvZGU6cHc=")
        );
    }
}
