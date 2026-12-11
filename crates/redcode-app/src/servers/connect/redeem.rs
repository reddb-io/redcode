//! 1:1 port of `packages/app/src/servers/connect/redeem.ts`.

use crate::runtime::i18n::language::LanguageContext;
use crate::runtime::platform::platform::PlatformKind;
use crate::servers::connect::browser::is_mixed_content;
use crate::servers::connect::pairing::{
    ConnectAttemptError, Pairing, PairingLink, Redeemed as PairingRedeemed, legacy_pairing_link,
    pairing_link, redeem_pairing_link,
};
use crate::ui::context::i18n::UiI18nParams;
use serde::{Deserialize, Serialize};
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex};

pub type BoxFuture<T> = Pin<Box<dyn Future<Output = T> + Send>>;
pub type RedeemLinkFn = Arc<dyn Fn(&PairingLink) -> BoxFuture<PairingRedeemed> + Send + Sync>;
pub type PageHrefFn = Arc<dyn Fn() -> String + Send + Sync>;

/// Result of redeeming a pairing link (`Redemption` in `redeem.ts`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Redemption {
    Pairing { pairing: Pairing },
    Error { error: String },
}

/// The code of the last link a form redeemed, and the token the server returned for it.
#[derive(Default)]
struct LastRedeemed {
    code: Option<String>,
    pairing: Option<Pairing>,
}

/// Host dependencies for [`use_redeem_pairing`].
pub struct RedeemPairingInput {
    pub language: LanguageContext,
    pub platform: PlatformKind,
    /// Current browser URL (`location.href`), used for mixed-content checks when `platform == Web`.
    pub page_href: Option<PageHrefFn>,
    /// Async pairing-link redemption transport (wrapping `redeemPairingLink`).
    pub redeem_link: RedeemLinkFn,
}

/// Builds a [`RedeemLinkFn`] adapter around the synchronous [`redeem_pairing_link`] helper.
pub fn redeem_link_with<C, H>(connect: C, check_health: H) -> RedeemLinkFn
where
    C: Fn(&str, &str) -> Result<String, ConnectAttemptError> + Send + Sync + 'static,
    H: Fn(&Pairing) -> bool + Send + Sync + 'static,
{
    let connect = Arc::new(connect);
    let check_health = Arc::new(check_health);
    Arc::new(move |link: &PairingLink| {
        let link = link.clone();
        let connect = Arc::clone(&connect);
        let check_health = Arc::clone(&check_health);
        Box::pin(async move {
            redeem_pairing_link(
                &link,
                |url, code| connect(url, code),
                |pairing| check_health(pairing),
            )
        })
    })
}

/// Redeems a pasted or scanned pairing link; resolves `None` when the value is not a pairing link at all.
///
/// Pasted and scanned links share one redeem path so every surface explains a failure the same way.
/// Each form keeps the last token it redeemed: the code is spent, so a retry after a failed connection
/// check reuses it, whichever form the link takes (a scanned QR payload, or the link the scanner then shows).
#[derive(Clone)]
pub struct RedeemPairing {
    language: LanguageContext,
    platform: PlatformKind,
    page_href: Option<PageHrefFn>,
    redeem_link: RedeemLinkFn,
    last: Arc<Mutex<LastRedeemed>>,
}

impl RedeemPairing {
    pub async fn redeem(&self, value: &str) -> Option<Redemption> {
        let Some(link) = pairing_link(value) else {
            return if legacy_pairing_link(value) {
                Some(Redemption::Error {
                    error: self.language.t("server.connect.link.legacy", None),
                })
            } else {
                None
            };
        };

        // The same code again: reuse its token. An address the user edited since (another forwarded
        // port, say) wins; the token works on every address of the server.
        {
            let guard = self.last.lock().unwrap();
            if let (Some(pairing), Some(code)) = (&guard.pairing, &guard.code)
                && code == &link.code
            {
                let url = if link.urls.contains(&pairing.url) {
                    pairing.url.clone()
                } else {
                    link.urls
                        .first()
                        .cloned()
                        .unwrap_or_else(|| pairing.url.clone())
                };

                return Some(Redemption::Pairing {
                    pairing: Pairing {
                        url,
                        password: pairing.password.clone(),
                    },
                });
            }
        }

        let result = (self.redeem_link)(&link).await;

        match result {
            PairingRedeemed::Paired { pairing } => {
                let mut guard = self.last.lock().unwrap();
                guard.code = Some(link.code);
                guard.pairing = Some(pairing.clone());

                Some(Redemption::Pairing { pairing })
            }
            PairingRedeemed::Expired => Some(Redemption::Error {
                error: self.language.t("server.connect.link.expired", None),
            }),
            PairingRedeemed::Unreachable => {
                // A QR code can carry several addresses; the HTTPS page can reach none of them only
                // when every one is plain HTTP.
                if self.platform == PlatformKind::Web {
                    let href = self.page_href.as_ref().map(|f| f()).unwrap_or_default();
                    if link.urls.iter().all(|url| is_mixed_content(&href, url)) {
                        return Some(Redemption::Error {
                            error: self.language.t("server.connect.mixedContent", None),
                        });
                    }
                }

                let mut params = UiI18nParams::new();
                params.insert("url".to_owned(), link.urls.join(", ").into());
                Some(Redemption::Error {
                    error: self
                        .language
                        .t("server.connect.link.unreachable", Some(&params)),
                })
            }
        }
    }
}

/// Creates a pairing-link redeemer matching `useRedeemPairing` in `redeem.ts`.
pub fn use_redeem_pairing(input: RedeemPairingInput) -> RedeemPairing {
    RedeemPairing {
        language: input.language,
        platform: input.platform,
        page_href: input.page_href,
        redeem_link: input.redeem_link,
        last: Arc::new(Mutex::new(LastRedeemed::default())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runtime::i18n::language::LanguageProviderProps;
    use serde_json::json;
    use std::sync::atomic::{AtomicUsize, Ordering};

    fn test_language() -> LanguageContext {
        let lang = LanguageContext::new(LanguageProviderProps::default());
        lang.insert_messages([
            (
                "server.connect.link.legacy",
                "This pairing link uses an older format",
            ),
            ("server.connect.link.expired", "This pairing link has expired"),
            (
                "server.connect.mixedContent",
                "Cannot connect to plain HTTP from HTTPS",
            ),
            (
                "server.connect.link.unreachable",
                "Could not reach {{url}}",
            ),
        ]);
        lang
    }

    #[tokio::test]
    async fn ignores_non_links_and_flags_legacy_pairing_links() {
        let calls = Arc::new(AtomicUsize::new(0));
        let calls_ref = Arc::clone(&calls);
        let redeemer = use_redeem_pairing(RedeemPairingInput {
            language: test_language(),
            platform: PlatformKind::Desktop,
            page_href: None,
            redeem_link: Arc::new(move |_| {
                calls_ref.fetch_add(1, Ordering::SeqCst);
                Box::pin(async { PairingRedeemed::Unreachable })
            }),
        });

        assert_eq!(redeemer.redeem("http://192.168.1.2:4096").await, None);
        assert_eq!(redeemer.redeem("not a link").await, None);

        assert_eq!(
            redeemer
                .redeem("http://192.168.1.2:4096/connect#eyJ0b2tlbiI6ImFiYyJ9")
                .await,
            Some(Redemption::Error {
                error: "This pairing link uses an older format".to_owned(),
            })
        );
        assert_eq!(
            redeemer
                .redeem("http://192.168.1.2:4096/connect?data=eyJ0b2tlbiI6ImFiYyJ9")
                .await,
            Some(Redemption::Error {
                error: "This pairing link uses an older format".to_owned(),
            })
        );
        assert_eq!(calls.load(Ordering::SeqCst), 0);
    }

    #[tokio::test]
    async fn caches_last_redeemed_token_and_honors_edited_address_on_retry() {
        let calls = Arc::new(AtomicUsize::new(0));
        let calls_ref = Arc::clone(&calls);
        let redeemer = use_redeem_pairing(RedeemPairingInput {
            language: test_language(),
            platform: PlatformKind::Desktop,
            page_href: None,
            redeem_link: Arc::new(move |link| {
                let count = calls_ref.fetch_add(1, Ordering::SeqCst) + 1;
                let url = link.urls.last().cloned().unwrap_or_default();
                Box::pin(async move {
                    PairingRedeemed::Paired {
                        pairing: Pairing {
                            url,
                            password: format!("tok_{count}"),
                        },
                    }
                })
            }),
        });

        // First redeem via QR payload picks the second URL returned by server.
        let qr = json!({
            "code": "code_1",
            "urls": ["http://192.168.1.2:4096", "http://100.64.0.3:4096"]
        })
        .to_string();
        assert_eq!(
            redeemer.redeem(&qr).await,
            Some(Redemption::Pairing {
                pairing: Pairing {
                    url: "http://100.64.0.3:4096".to_owned(),
                    password: "tok_1".to_owned(),
                },
            })
        );
        assert_eq!(calls.load(Ordering::SeqCst), 1);

        // Retrying with the QR payload (which includes the paired URL) reuses both URL and token.
        assert_eq!(
            redeemer.redeem(&qr).await,
            Some(Redemption::Pairing {
                pairing: Pairing {
                    url: "http://100.64.0.3:4096".to_owned(),
                    password: "tok_1".to_owned(),
                },
            })
        );
        assert_eq!(calls.load(Ordering::SeqCst), 1);

        // Retrying the same code after editing the address uses the new address with the cached token.
        assert_eq!(
            redeemer
                .redeem("http://127.0.0.1:5000/auth/connect/code_1")
                .await,
            Some(Redemption::Pairing {
                pairing: Pairing {
                    url: "http://127.0.0.1:5000".to_owned(),
                    password: "tok_1".to_owned(),
                },
            })
        );
        assert_eq!(calls.load(Ordering::SeqCst), 1);

        // A new code redeems fresh against the server and updates the cache.
        assert_eq!(
            redeemer
                .redeem("http://192.168.1.2:4096/auth/connect/code_2")
                .await,
            Some(Redemption::Pairing {
                pairing: Pairing {
                    url: "http://192.168.1.2:4096".to_owned(),
                    password: "tok_2".to_owned(),
                },
            })
        );
        assert_eq!(calls.load(Ordering::SeqCst), 2);
    }

    #[tokio::test]
    async fn reports_expired_mixed_content_on_web_and_unreachable_otherwise() {
        // Expired code.
        let expired = use_redeem_pairing(RedeemPairingInput {
            language: test_language(),
            platform: PlatformKind::Web,
            page_href: Some(Arc::new(|| "https://app.opencode.ai".to_owned())),
            redeem_link: Arc::new(|_| Box::pin(async { PairingRedeemed::Expired })),
        });
        assert_eq!(
            expired
                .redeem("http://192.168.1.2:4096/auth/connect/abc")
                .await,
            Some(Redemption::Error {
                error: "This pairing link has expired".to_owned(),
            })
        );

        // Web on HTTPS where every URL is plain non-loopback HTTP -> mixedContent.
        let web_unreachable = use_redeem_pairing(RedeemPairingInput {
            language: test_language(),
            platform: PlatformKind::Web,
            page_href: Some(Arc::new(|| "https://app.opencode.ai".to_owned())),
            redeem_link: Arc::new(|_| Box::pin(async { PairingRedeemed::Unreachable })),
        });
        let all_http_qr = json!({
            "code": "abc",
            "urls": ["http://192.168.1.2:4096", "http://10.0.0.2:4096"]
        })
        .to_string();
        assert_eq!(
            web_unreachable.redeem(&all_http_qr).await,
            Some(Redemption::Error {
                error: "Cannot connect to plain HTTP from HTTPS".to_owned(),
            })
        );

        // Web on HTTPS where at least one URL is HTTPS or loopback -> unreachable (not mixedContent).
        let mixed_qr = json!({
            "code": "abc",
            "urls": ["http://192.168.1.2:4096", "https://remote.example"]
        })
        .to_string();
        assert_eq!(
            web_unreachable.redeem(&mixed_qr).await,
            Some(Redemption::Error {
                error: "Could not reach http://192.168.1.2:4096, https://remote.example"
                    .to_owned(),
            })
        );

        // Desktop with plain HTTP unreachable URLs -> unreachable (never mixedContent).
        let desktop_unreachable = use_redeem_pairing(RedeemPairingInput {
            language: test_language(),
            platform: PlatformKind::Desktop,
            page_href: None,
            redeem_link: Arc::new(|_| Box::pin(async { PairingRedeemed::Unreachable })),
        });
        assert_eq!(
            desktop_unreachable.redeem(&all_http_qr).await,
            Some(Redemption::Error {
                error: "Could not reach http://192.168.1.2:4096, http://10.0.0.2:4096".to_owned(),
            })
        );
    }

    #[tokio::test]
    async fn redeem_link_with_bridges_sync_pairing_helper() {
        let redeemer = use_redeem_pairing(RedeemPairingInput {
            language: test_language(),
            platform: PlatformKind::Desktop,
            page_href: None,
            redeem_link: redeem_link_with(
                |url, code| {
                    if code == "valid_1" {
                        Ok(format!("secret_for_{url}"))
                    } else {
                        Err(ConnectAttemptError::Unauthorized)
                    }
                },
                |_| true,
            ),
        });

        assert_eq!(
            redeemer
                .redeem("http://192.168.1.2:4096/auth/connect/valid_1")
                .await,
            Some(Redemption::Pairing {
                pairing: Pairing {
                    url: "http://192.168.1.2:4096".to_owned(),
                    password: "secret_for_http://192.168.1.2:4096".to_owned(),
                },
            })
        );
        assert_eq!(
            redeemer
                .redeem("http://192.168.1.2:4096/auth/connect/spent_2")
                .await,
            Some(Redemption::Error {
                error: "This pairing link has expired".to_owned(),
            })
        );
    }
}
