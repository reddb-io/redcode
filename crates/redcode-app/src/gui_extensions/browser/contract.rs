//! 1:1 port of `packages/gui-extensions/src/browser/contract.ts`.

use crate::gui_extensions::sdk::context::SessionRef;
use crate::gui_extensions::sdk::core::Contract;
use crate::util::design_review::DesignCanvasAction;
use serde::{Deserialize, Serialize};
use std::sync::{Arc, LazyLock};

/// Contract identifier for [`Browser`] (`Contract.define<Browser, "browser">("browser")`).
pub const BROWSER_CONTRACT_ID: &str = "browser";

/// State of the session-owned design canvas tab mounted in the desktop browser host.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CanvasTab {
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub embed: Option<String>,
    pub loading: bool,
    pub failed: bool,
    pub controls: bool,
}

/// A session-owned canvas mounted in the existing browser host, outside its workbench strip
/// (`Browser.design` in `browser/contract.ts`).
pub trait BrowserDesign: Send + Sync {
    fn open(&self, session: &SessionRef);
    fn tab(&self, session: &SessionRef) -> Option<CanvasTab>;
    fn load(&self, session: &SessionRef, id: &str);
    fn action(&self, session: &SessionRef, action: DesignCanvasAction);
}

/// The browser extension provides this on desktop. Inactive on web or while the extension is off.
pub trait Browser: Send + Sync {
    /// The desktop browser pane exists for this session (the session is attached to a pane).
    fn attached(&self, session: &SessionRef) -> bool;

    /// A workspace file (relative path) or http(s) URL can open in the pane for this session.
    fn can_open(&self, session: &SessionRef, path: Option<&str>) -> bool;

    /// Opens a URL (http(s) or file://) in the session's side panel, reusing a tab already at that URL.
    fn open(&self, session: &SessionRef, url: &str);

    /// Opens a workspace file (relative path) as a file:// browser tab. Check `can_open(session, Some(path))` first.
    fn open_file(&self, session: &SessionRef, path: &str);

    /// A session-owned canvas mounted in the existing browser host, outside its workbench strip.
    fn design(&self) -> Option<&dyn BrowserDesign> {
        None
    }
}

/// Typed contract token matching `export const Browser = Contract.define<Browser, "browser">("browser")`.
pub static BROWSER_CONTRACT: LazyLock<Contract<Arc<dyn Browser>>> =
    LazyLock::new(|| Contract::define(BROWSER_CONTRACT_ID));

/// Returns the typed [`Contract`] token for [`Browser`].
pub fn browser_contract() -> Contract<Arc<dyn Browser>> {
    BROWSER_CONTRACT.clone()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::sync::Mutex;

    struct MockDesign {
        tabs: Mutex<Vec<(String, CanvasTab)>>,
        actions: Mutex<Vec<(String, DesignCanvasAction)>>,
        loaded: Mutex<Vec<(String, String)>>,
    }

    impl MockDesign {
        fn new() -> Self {
            Self {
                tabs: Mutex::new(Vec::new()),
                actions: Mutex::new(Vec::new()),
                loaded: Mutex::new(Vec::new()),
            }
        }
    }

    impl BrowserDesign for MockDesign {
        fn open(&self, session: &SessionRef) {
            self.tabs.lock().unwrap().push((
                session.key.clone(),
                CanvasTab {
                    id: "canvas-1".to_owned(),
                    embed: Some("embed-1".to_owned()),
                    loading: false,
                    failed: false,
                    controls: true,
                },
            ));
        }

        fn tab(&self, session: &SessionRef) -> Option<CanvasTab> {
            self.tabs
                .lock()
                .unwrap()
                .iter()
                .find(|(key, _)| key == &session.key)
                .map(|(_, tab)| tab.clone())
        }

        fn load(&self, session: &SessionRef, id: &str) {
            self.loaded
                .lock()
                .unwrap()
                .push((session.key.clone(), id.to_owned()));
        }

        fn action(&self, session: &SessionRef, action: DesignCanvasAction) {
            self.actions
                .lock()
                .unwrap()
                .push((session.key.clone(), action));
        }
    }

    struct MockBrowser {
        attached_key: String,
        opened_urls: Mutex<Vec<(String, String)>>,
        opened_files: Mutex<Vec<(String, String)>>,
        design: MockDesign,
    }

    impl Browser for MockBrowser {
        fn attached(&self, session: &SessionRef) -> bool {
            session.key == self.attached_key
        }

        fn can_open(&self, session: &SessionRef, path: Option<&str>) -> bool {
            self.attached(session) && path.is_none_or(|p| !p.is_empty())
        }

        fn open(&self, session: &SessionRef, url: &str) {
            self.opened_urls
                .lock()
                .unwrap()
                .push((session.key.clone(), url.to_owned()));
        }

        fn open_file(&self, session: &SessionRef, path: &str) {
            self.opened_files
                .lock()
                .unwrap()
                .push((session.key.clone(), path.to_owned()));
        }

        fn design(&self) -> Option<&dyn BrowserDesign> {
            Some(&self.design)
        }
    }

    #[test]
    fn canvas_tab_round_trips_json_and_omits_absent_embed() {
        let minimal = CanvasTab {
            id: "tab-1".to_owned(),
            embed: None,
            loading: true,
            failed: false,
            controls: false,
        };
        let encoded = serde_json::to_value(&minimal).unwrap();
        assert_eq!(
            encoded,
            json!({
                "id": "tab-1",
                "loading": true,
                "failed": false,
                "controls": false,
            })
        );
        assert_eq!(serde_json::from_value::<CanvasTab>(encoded).unwrap(), minimal);

        let full = CanvasTab {
            id: "tab-2".to_owned(),
            embed: Some("emb-9".to_owned()),
            loading: false,
            failed: true,
            controls: true,
        };
        let encoded_full = serde_json::to_value(&full).unwrap();
        assert_eq!(encoded_full["embed"], json!("emb-9"));
        assert_eq!(serde_json::from_value::<CanvasTab>(encoded_full).unwrap(), full);
    }

    #[test]
    fn browser_contract_token_and_methods_match_spec() {
        let token = browser_contract();
        assert_eq!(token.kind, "contract");
        assert_eq!(token.id, "browser");
        assert_eq!(token.into_token().id(), BROWSER_CONTRACT_ID);

        let session = SessionRef {
            key: "sidecar\nses_1".to_owned(),
            id: "ses_1".to_owned(),
            ..SessionRef::default()
        };
        let browser = MockBrowser {
            attached_key: session.key.clone(),
            opened_urls: Mutex::new(Vec::new()),
            opened_files: Mutex::new(Vec::new()),
            design: MockDesign::new(),
        };

        assert!(browser.attached(&session));
        assert!(browser.can_open(&session, None));
        assert!(browser.can_open(&session, Some("index.html")));
        assert!(!browser.can_open(&session, Some("")));

        browser.open(&session, "https://example.com");
        browser.open_file(&session, "docs/preview.html");
        assert_eq!(
            *browser.opened_urls.lock().unwrap(),
            vec![("sidecar\nses_1".to_owned(), "https://example.com".to_owned())]
        );
        assert_eq!(
            *browser.opened_files.lock().unwrap(),
            vec![("sidecar\nses_1".to_owned(), "docs/preview.html".to_owned())]
        );

        let design = browser.design().expect("design surface");
        assert!(design.tab(&session).is_none());
        design.open(&session);
        assert_eq!(design.tab(&session).unwrap().id, "canvas-1");
        design.load(&session, "rev-42");
        design.action(&session, DesignCanvasAction::CanvasFit);
        assert_eq!(
            *browser.design.loaded.lock().unwrap(),
            vec![("sidecar\nses_1".to_owned(), "rev-42".to_owned())]
        );
        assert_eq!(
            *browser.design.actions.lock().unwrap(),
            vec![("sidecar\nses_1".to_owned(), DesignCanvasAction::CanvasFit)]
        );
    }
}
