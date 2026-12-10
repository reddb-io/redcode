//! 1:1 port of `packages/app/src/runtime/platform/pwa.ts`.

use regex::Regex;
use serde::{Deserialize, Serialize};
use std::sync::LazyLock;
use url::Url;

pub const LAST_ROUTE_KEY: &str = "opencode.pwa.last-route";

static SESSION_ROUTE_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^/server/[^/]+/session/[^/]+$").unwrap());

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PwaInstallStatus {
    Installed,
    Insecure,
    Available,
    Manual,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PwaInstallation {
    pub has_prompt: bool,
    pub installed: bool,
    pub pending: bool,
    pub failed: bool,
    pub secure_context: bool,
}

impl PwaInstallation {
    pub fn status(&self) -> PwaInstallStatus {
        if self.installed {
            return PwaInstallStatus::Installed;
        }
        if !self.secure_context {
            return PwaInstallStatus::Insecure;
        }
        if self.has_prompt {
            PwaInstallStatus::Available
        } else {
            PwaInstallStatus::Manual
        }
    }

    pub fn on_before_install_prompt(&mut self) {
        self.has_prompt = true;
        self.failed = false;
    }

    pub fn on_app_installed(&mut self) {
        self.installed = true;
        self.has_prompt = false;
    }
}

pub fn create_pwa_installation(installed: bool, secure_context: bool) -> PwaInstallation {
    PwaInstallation {
        has_prompt: false,
        installed,
        pending: false,
        failed: false,
        secure_context,
    }
}

pub fn is_standalone(display_mode_standalone: bool, navigator_standalone: bool) -> bool {
    display_mode_standalone || navigator_standalone
}

/// Pure route-restoration check matching `restorePwaRoute()`.
/// Returns `Some(restored_route)` when the launch URL is `"/"` with no query/hash and `saved` is a
/// same-origin, non-auth-bearing allowlisted route (`"/"`, `"/new-session"`, or `"/server/:s/session/:id"`).
pub fn restore_pwa_route(
    current_origin: &str,
    current_pathname: &str,
    current_search: &str,
    current_hash: &str,
    saved: Option<&str>,
) -> Option<String> {
    if current_pathname != "/" || !current_search.is_empty() || !current_hash.is_empty() {
        return None;
    }

    let value = saved.filter(|v| !v.is_empty())?;
    let base = Url::parse(current_origin).ok()?;
    let url = base.join(value).ok()?;

    if url.origin() != base.origin() {
        return None;
    }
    if url.query_pairs().any(|(k, _)| k == "auth_token") {
        return None;
    }

    let pathname = url.path();
    if pathname != "/"
        && pathname != "/new-session"
        && !SESSION_ROUTE_RE.is_match(pathname)
    {
        return None;
    }

    let mut restored = pathname.to_string();
    if let Some(q) = url.query() {
        restored.push('?');
        restored.push_str(q);
    }
    if let Some(f) = url.fragment() {
        restored.push('#');
        restored.push_str(f);
    }
    Some(restored)
}

#[derive(Clone, Debug, Default)]
pub struct PwaRoutePersistence {
    pub last_route: Option<String>,
}

impl PwaRoutePersistence {
    pub fn record(&mut self, pathname: &str, search: &str, hash: &str) {
        self.last_route = Some(format!("{pathname}{search}{hash}"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normal_browser_windows_are_not_standalone() {
        assert!(!is_standalone(false, false));
    }

    #[test]
    fn detects_ios_home_screen_apps_when_standalone_media_query_does_not_match() {
        assert!(is_standalone(false, true));
        assert!(is_standalone(true, false));
    }

    #[test]
    fn restores_the_last_pwa_route_including_query_and_hash() {
        let restored = restore_pwa_route(
            "http://localhost",
            "/",
            "",
            "",
            Some("/server/local/session/session-1?view=files#file"),
        );
        assert_eq!(
            restored.as_deref(),
            Some("/server/local/session/session-1?view=files#file")
        );
    }

    #[test]
    fn preserves_explicit_launch_routes_queries_and_hashes() {
        let saved = Some("/server/local/session/saved");
        let explicit = [
            ("/server/local/session/linked", "", ""),
            ("/new-session", "?draftId=123", ""),
            ("/", "?launch=1", ""),
            ("/", "", "#launch"),
        ];
        for (path, search, hash) in explicit {
            assert_eq!(
                restore_pwa_route("http://localhost", path, search, hash, saved),
                None
            );
        }
    }

    #[test]
    fn ignores_missing_invalid_external_and_auth_bearing_saved_routes() {
        assert_eq!(restore_pwa_route("http://localhost", "/", "", "", None), None);

        for value in [
            "/removed-route",
            "https://example.com/new-session",
            "//example.com/new-session",
            "http://[",
            "/new-session?auth_token=secret",
        ] {
            assert_eq!(
                restore_pwa_route("http://localhost", "/", "", "", Some(value)),
                None,
                "route should be rejected: {value}"
            );
        }
    }

    #[test]
    fn persists_router_navigation_including_returning_home() {
        let mut persistence = PwaRoutePersistence::default();
        persistence.record("/new-session", "?draftId=123", "");
        assert_eq!(
            persistence.last_route.as_deref(),
            Some("/new-session?draftId=123")
        );

        persistence.record("/server/local/session/next", "", "#file");
        assert_eq!(
            persistence.last_route.as_deref(),
            Some("/server/local/session/next#file")
        );

        persistence.record("/", "", "");
        assert_eq!(persistence.last_route.as_deref(), Some("/"));
    }
}
