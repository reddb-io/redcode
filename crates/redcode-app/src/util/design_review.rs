//! 1:1 port of `packages/util/src/design-review.ts`.

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::future::Future;
use url::Url;

/// What a notice means, so surfaces with their own copy can translate it; `message` stays the English fallback.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum NoticeCode {
    Unreachable,
    BrowserDisabled,
    AlreadyOpen,
    Pending,
    Opened,
    LaunchFailed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NoticeVariant {
    Info,
    Error,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Notice {
    pub variant: NoticeVariant,
    pub message: String,
    /// The review link, when the server gave one, so a surface can offer to open it by hand.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    /// The same review for another device on the network, when the server listens beyond loopback.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub network: Option<String>,
    /// What the notice means.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub code: Option<NoticeCode>,
    /// The variable forbidding browser launches, when `code` is `BrowserDisabled`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub variable: Option<String>,
}

/// Commands from the desktop chrome to the trusted review shell. The prototype remains sandboxed inside it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum DesignCanvasAction {
    Notes,
    Settings,
    Jobs,
    Annotate,
    Present,
    Approve,
    DeviceIos,
    DeviceAndroid,
    CanvasFit,
    CanvasActual,
}

pub const DESIGN_CANVAS_EVENT: &str = "redcode:design-canvas";
pub const DESIGN_CANVAS_TITLE: &str = "Design preview · Redcode";

#[derive(Clone, Copy, Debug, Default)]
pub struct DesignReviewUrlOptions {
    pub embed: bool,
    pub canvas: bool,
}

#[derive(Clone, Debug, Default)]
pub struct ReviewEndpoint {
    pub url: String,
    pub headers: BTreeMap<String, String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReviewLink {
    pub url: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub network: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
enum ClaimOutcome {
    Claimed,
    Connected,
    Pending,
}

#[derive(Clone, Debug, Deserialize)]
struct ClaimReply {
    outcome: ClaimOutcome,
    token: Option<f64>,
    url: String,
    network: Option<String>,
}

#[derive(Clone, Debug)]
pub struct FetchRequest {
    pub method: String,
    pub url: Url,
    pub headers: BTreeMap<String, String>,
    pub body: Option<String>,
}

#[derive(Clone, Debug)]
pub struct FetchResponse {
    pub ok: bool,
    pub body: Option<Value>,
}

fn encode_uri_component(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for byte in input.bytes() {
        let unreserved = byte.is_ascii_alphanumeric()
            || matches!(
                byte,
                b'-' | b'_' | b'.' | b'!' | b'~' | b'*' | b'\'' | b'(' | b')'
            );
        if unreserved {
            out.push(byte as char);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

/// The stable address of a Session's Design review on the server at `origin`.
pub fn design_review_url(
    origin: &str,
    session_id: &str,
    options: Option<DesignReviewUrlOptions>,
) -> String {
    let base = Url::parse(origin).expect("valid review origin URL");
    let path = format!("/design/session/{}/review", encode_uri_component(session_id));
    let mut url = base.join(&path).expect("valid review path");
    if let Some(opts) = options {
        if opts.embed || opts.canvas {
            url.query_pairs_mut().append_pair("embed", "1");
        }
        if opts.canvas {
            url.query_pairs_mut().append_pair("canvas", "1");
        }
    }
    url.to_string()
}

fn use_public_review_origin(link_url: &str, endpoint: &str, session_id: &str) -> String {
    let Ok(mut target) = Url::parse(&design_review_url(endpoint, session_id, None)) else {
        return link_url.to_owned();
    };
    if target.scheme() != "https" {
        return link_url.to_owned();
    }
    let Ok(signed) = Url::parse(link_url) else {
        return link_url.to_owned();
    };
    if signed.scheme() != "http" || signed.path() != target.path() {
        return link_url.to_owned();
    }
    let Some(ticket) = signed
        .query_pairs()
        .find(|(k, _)| k == "ticket")
        .map(|(_, v)| v.into_owned())
        .filter(|t| !t.is_empty())
    else {
        return link_url.to_owned();
    };
    target.query_pairs_mut().append_pair("ticket", &ticket);
    target.to_string()
}

/// Read a signed review address, which any browser opens, without launching a browser.
pub async fn get_design_review_link<F, Fut>(
    session_id: &str,
    endpoint: &ReviewEndpoint,
    mut fetch: F,
) -> Option<ReviewLink>
where
    F: FnMut(FetchRequest) -> Fut,
    Fut: Future<Output = Result<FetchResponse, String>>,
{
    let base = Url::parse(&endpoint.url).ok()?;
    let url = base
        .join(&format!(
            "/design/session/{}/link",
            encode_uri_component(session_id)
        ))
        .ok()?;
    let response = fetch(FetchRequest {
        method: "GET".to_owned(),
        url,
        headers: endpoint.headers.clone(),
        body: None,
    })
    .await
    .ok()?;
    if !response.ok {
        return None;
    }
    let mut link: ReviewLink = serde_json::from_value(response.body?).ok()?;
    link.url = use_public_review_origin(&link.url, &endpoint.url, session_id);
    Some(link)
}

pub struct OpenDesignReviewInput<'a> {
    pub session_id: &'a str,
    pub endpoint: &'a ReviewEndpoint,
    pub explicit: bool,
    pub disabled_by: Option<&'a str>,
    pub report_opened: bool,
}

fn build_notice(
    variant: NoticeVariant,
    code: NoticeCode,
    message: String,
    url: &str,
    network: Option<&str>,
) -> Notice {
    let full_message = match network {
        Some(net) if !net.is_empty() => format!("{message}\nOn another device: {net}"),
        _ => message,
    };
    Notice {
        variant,
        code: Some(code),
        message: full_message,
        url: Some(url.to_owned()),
        network: network.filter(|n| !n.is_empty()).map(str::to_owned),
        variable: None,
    }
}

async fn post_json<F, FFut>(
    endpoint: &ReviewEndpoint,
    root: &str,
    path: &str,
    body: Value,
    fetch: &mut F,
) -> Result<FetchResponse, String>
where
    F: FnMut(FetchRequest) -> FFut,
    FFut: Future<Output = Result<FetchResponse, String>>,
{
    let mut headers = endpoint.headers.clone();
    headers.insert("content-type".to_owned(), "application/json".to_owned());
    let url = Url::parse(&endpoint.url)
        .and_then(|base| base.join(&format!("{root}{path}")))
        .map_err(|e| e.to_string())?;
    fetch(FetchRequest {
        method: "POST".to_owned(),
        url,
        headers,
        body: Some(body.to_string()),
    })
    .await
}

/// Opens a Session's Design review in a browser at most once per review, from any surface.
pub async fn open_design_review<F, FFut, L, LFut>(
    input: OpenDesignReviewInput<'_>,
    mut fetch: F,
    mut launch: L,
) -> Option<Notice>
where
    F: FnMut(FetchRequest) -> FFut,
    FFut: Future<Output = Result<FetchResponse, String>>,
    L: FnMut(String) -> LFut,
    LFut: Future<Output = Result<(), String>>,
{
    let root = format!("/design/session/{}", encode_uri_component(input.session_id));
    let unreachable = || Notice {
        variant: NoticeVariant::Error,
        code: Some(NoticeCode::Unreachable),
        message: "Could not ask the server for the Design review link.".to_owned(),
        url: None,
        network: None,
        variable: None,
    };
    let failed = |url: &str, network: Option<&str>| {
        build_notice(
            NoticeVariant::Error,
            NoticeCode::LaunchFailed,
            format!("Could not open a browser. Design review: {url}"),
            url,
            network,
        )
    };
    let opened = |url: &str, network: Option<&str>| {
        if input.report_opened {
            Some(build_notice(
                NoticeVariant::Info,
                NoticeCode::Opened,
                format!("Design review: {url}"),
                url,
                network,
            ))
        } else {
            None
        }
    };

    if let Some(disabled_by) = input.disabled_by.filter(|v| !v.is_empty()) {
        return match get_design_review_link(input.session_id, input.endpoint, &mut fetch).await {
            Some(review) => {
                let mut notice = build_notice(
                    NoticeVariant::Info,
                    NoticeCode::BrowserDisabled,
                    format!(
                        "Browser launch is disabled by {disabled_by}. Design review: {}",
                        review.url
                    ),
                    &review.url,
                    review.network.as_deref(),
                );
                notice.variable = Some(disabled_by.to_owned());
                Some(notice)
            }
            None => Some(unreachable()),
        };
    }

    let claim = match post_json(
        input.endpoint,
        &root,
        "/launch",
        json!({ "explicit": input.explicit }),
        &mut fetch,
    )
    .await
    {
        Ok(resp) if resp.ok => resp
            .body
            .and_then(|v| serde_json::from_value::<ClaimReply>(v).ok())
            .map(|mut c| {
                c.url = use_public_review_origin(&c.url, &input.endpoint.url, input.session_id);
                c
            }),
        _ => None,
    };

    let Some(claim) = claim else {
        let Some(review) =
            get_design_review_link(input.session_id, input.endpoint, &mut fetch).await
        else {
            return Some(unreachable());
        };
        return match launch(review.url.clone()).await {
            Ok(()) => opened(&review.url, review.network.as_deref()),
            Err(_) => Some(failed(&review.url, review.network.as_deref())),
        };
    };

    match claim.outcome {
        ClaimOutcome::Connected => {
            if input.explicit || input.report_opened {
                Some(build_notice(
                    NoticeVariant::Info,
                    NoticeCode::AlreadyOpen,
                    format!(
                        "The Design review is already open in a browser tab; switch to it there. {}",
                        claim.url
                    ),
                    &claim.url,
                    claim.network.as_deref(),
                ))
            } else {
                None
            }
        }
        ClaimOutcome::Pending => {
            if input.explicit || input.report_opened {
                Some(build_notice(
                    NoticeVariant::Info,
                    NoticeCode::Pending,
                    format!(
                        "A Design review tab was just requested, or a review page just closed; no new tab was opened. Design review: {}",
                        claim.url
                    ),
                    &claim.url,
                    claim.network.as_deref(),
                ))
            } else {
                None
            }
        }
        ClaimOutcome::Claimed => {
            if launch(claim.url.clone()).await.is_ok() {
                return opened(&claim.url, claim.network.as_deref());
            }
            if let Some(token) = claim.token {
                let token_json = if token.fract() == 0.0 {
                    json!({ "token": token as i64 })
                } else {
                    json!({ "token": token })
                };
                let _ = post_json(input.endpoint, &root, "/launch/release", token_json, &mut fetch).await;
            }
            Some(failed(&claim.url, claim.network.as_deref()))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::collections::VecDeque;
    use std::pin::Pin;
    use std::rc::Rc;
    use std::task::{Context, Poll, RawWaker, RawWakerVTable, Waker};

    const REVIEW: &str = "http://127.0.0.1:4096/design/session/ses_a/review?ticket=signed";

    fn endpoint() -> ReviewEndpoint {
        let mut headers = BTreeMap::new();
        headers.insert("authorization".into(), "Basic test".into());
        ReviewEndpoint {
            url: "http://127.0.0.1:4096".into(),
            headers,
        }
    }

    fn block_on<F: Future>(fut: F) -> F::Output {
        fn noop_clone(_: *const ()) -> RawWaker {
            RawWaker::new(std::ptr::null(), &VTABLE)
        }
        fn noop(_: *const ()) {}
        static VTABLE: RawWakerVTable = RawWakerVTable::new(noop_clone, noop, noop, noop);
        let waker = unsafe { Waker::from_raw(RawWaker::new(std::ptr::null(), &VTABLE)) };
        let mut cx = Context::from_waker(&waker);
        let mut fut = std::pin::pin!(fut);
        match Pin::as_mut(&mut fut).poll(&mut cx) {
            Poll::Ready(out) => out,
            Poll::Pending => panic!("unexpected pending future in test"),
        }
    }

    struct MockServer {
        calls: Rc<RefCell<Vec<String>>>,
        queue: Rc<RefCell<VecDeque<Value>>>,
    }

    impl MockServer {
        fn new(replies: Vec<Value>) -> Self {
            Self {
                calls: Rc::new(RefCell::new(Vec::new())),
                queue: Rc::new(RefCell::new(replies.into())),
            }
        }

        fn fetch(
            &self,
        ) -> impl FnMut(FetchRequest) -> Pin<Box<dyn Future<Output = Result<FetchResponse, String>>>>
        {
            let calls = Rc::clone(&self.calls);
            let queue = Rc::clone(&self.queue);
            move |req: FetchRequest| {
                let calls = Rc::clone(&calls);
                let queue = Rc::clone(&queue);
                Box::pin(async move {
                    let entry = format!(
                        "{} {} {}",
                        req.method,
                        req.url.path(),
                        req.body.as_deref().unwrap_or("")
                    )
                    .trim()
                    .to_owned();
                    calls.borrow_mut().push(entry);
                    if req.url.path() == "/design/session/ses_a/link" {
                        return Ok(FetchResponse {
                            ok: true,
                            body: Some(json!({ "url": REVIEW, "connected": 0 })),
                        });
                    }
                    let reply = if req.url.path() == "/design/session/ses_a/launch" {
                        queue.borrow_mut().pop_front()
                    } else {
                        Some(json!({ "released": true }))
                    };
                    Ok(match reply {
                        None => FetchResponse {
                            ok: false,
                            body: None,
                        },
                        Some(body) => FetchResponse {
                            ok: true,
                            body: Some(body),
                        },
                    })
                })
            }
        }

        fn calls(&self) -> Vec<String> {
            self.calls.borrow().clone()
        }
    }

    struct MockBrowser {
        opens: bool,
        launched: Rc<RefCell<Vec<String>>>,
    }

    impl MockBrowser {
        fn new(opens: bool) -> Self {
            Self {
                opens,
                launched: Rc::new(RefCell::new(Vec::new())),
            }
        }

        fn launch(
            &self,
        ) -> impl FnMut(String) -> Pin<Box<dyn Future<Output = Result<(), String>>>> {
            let opens = self.opens;
            let launched = Rc::clone(&self.launched);
            move |url: String| {
                let launched = Rc::clone(&launched);
                Box::pin(async move {
                    launched.borrow_mut().push(url);
                    if opens {
                        Ok(())
                    } else {
                        Err("no browser".into())
                    }
                })
            }
        }

        fn launched(&self) -> Vec<String> {
            self.launched.borrow().clone()
        }
    }

    #[test]
    fn uses_the_configured_https_origin_for_a_signed_review_behind_a_reverse_proxy() {
        let mut public_ep = endpoint();
        public_ep.url = "https://redcode.example:8443".into();
        let expected = "https://redcode.example:8443/design/session/ses_a/review?ticket=signed";
        let network = "http://192.168.1.10:4096/design/session/ses_a/review?ticket=signed";
        let remote = MockServer::new(vec![
            json!({ "outcome": "claimed", "token": 1, "url": REVIEW, "network": network }),
        ]);
        let opener = MockBrowser::new(true);

        let notice = block_on(open_design_review(
            OpenDesignReviewInput {
                session_id: "ses_a",
                endpoint: &public_ep,
                explicit: true,
                disabled_by: None,
                report_opened: true,
            },
            remote.fetch(),
            opener.launch(),
        ))
        .expect("opened notice");
        assert_eq!(notice.url.as_deref(), Some(expected));
        assert_eq!(notice.network.as_deref(), Some(network));
        assert_eq!(opener.launched(), vec![expected]);

        let link = block_on(get_design_review_link("ses_a", &public_ep, remote.fetch()));
        assert_eq!(
            link,
            Some(ReviewLink {
                url: expected.into(),
                network: None,
            })
        );
    }

    #[test]
    fn report_opened_returns_a_persistent_address_even_on_loopback_and_never_opens_twice() {
        let ep = endpoint();
        let remote = MockServer::new(vec![
            json!({ "outcome": "claimed", "token": 1, "url": REVIEW }),
            json!({ "outcome": "connected", "url": REVIEW }),
        ]);
        let opener = MockBrowser::new(true);

        let first = block_on(open_design_review(
            OpenDesignReviewInput {
                session_id: "ses_a",
                endpoint: &ep,
                explicit: false,
                disabled_by: None,
                report_opened: true,
            },
            remote.fetch(),
            opener.launch(),
        ));
        let second = block_on(open_design_review(
            OpenDesignReviewInput {
                session_id: "ses_a",
                endpoint: &ep,
                explicit: false,
                disabled_by: None,
                report_opened: true,
            },
            remote.fetch(),
            opener.launch(),
        ));
        assert_eq!(first.and_then(|n| n.url).as_deref(), Some(REVIEW));
        assert_eq!(second.and_then(|n| n.url).as_deref(), Some(REVIEW));
        assert_eq!(opener.launched(), vec![REVIEW]);
        assert_eq!(
            block_on(get_design_review_link("ses_a", &ep, remote.fetch())),
            Some(ReviewLink {
                url: REVIEW.into(),
                network: None,
            })
        );
        assert_eq!(opener.launched(), vec![REVIEW]);
    }

    #[test]
    fn a_granted_claim_opens_once_and_a_connected_page_is_reported_instead_of_a_second_tab() {
        let ep = endpoint();
        let remote = MockServer::new(vec![
            json!({ "outcome": "claimed", "token": 1, "url": REVIEW, "connected": 0 }),
            json!({ "outcome": "connected", "url": REVIEW, "connected": 1 }),
        ]);
        let opener = MockBrowser::new(true);

        let first = block_on(open_design_review(
            OpenDesignReviewInput {
                session_id: "ses_a",
                endpoint: &ep,
                explicit: true,
                disabled_by: None,
                report_opened: false,
            },
            remote.fetch(),
            opener.launch(),
        ));
        assert_eq!(first, None);

        let second = block_on(open_design_review(
            OpenDesignReviewInput {
                session_id: "ses_a",
                endpoint: &ep,
                explicit: true,
                disabled_by: None,
                report_opened: false,
            },
            remote.fetch(),
            opener.launch(),
        ));
        assert_eq!(
            second,
            Some(Notice {
                variant: NoticeVariant::Info,
                code: Some(NoticeCode::AlreadyOpen),
                message: format!(
                    "The Design review is already open in a browser tab; switch to it there. {REVIEW}"
                ),
                url: Some(REVIEW.into()),
                network: None,
                variable: None,
            })
        );
        assert_eq!(opener.launched(), vec![REVIEW]);
        assert_eq!(
            remote.calls(),
            vec![
                r#"POST /design/session/ses_a/launch {"explicit":true}"#,
                r#"POST /design/session/ses_a/launch {"explicit":true}"#,
            ]
        );
    }

    #[test]
    fn a_publish_stays_quiet_while_a_tab_was_just_requested() {
        let ep = endpoint();
        let remote = MockServer::new(vec![
            json!({ "outcome": "pending", "url": REVIEW, "connected": 0 }),
        ]);
        let opener = MockBrowser::new(true);
        let notice = block_on(open_design_review(
            OpenDesignReviewInput {
                session_id: "ses_a",
                endpoint: &ep,
                explicit: false,
                disabled_by: None,
                report_opened: false,
            },
            remote.fetch(),
            opener.launch(),
        ));
        assert_eq!(notice, None);
        assert!(opener.launched().is_empty());
        assert_eq!(
            remote.calls(),
            vec![r#"POST /design/session/ses_a/launch {"explicit":false}"#]
        );
    }

    #[test]
    fn a_failed_launch_gives_the_claim_back_and_shows_the_url() {
        let ep = endpoint();
        let remote = MockServer::new(vec![
            json!({ "outcome": "claimed", "token": 7, "url": REVIEW, "connected": 0 }),
        ]);
        let opener = MockBrowser::new(false);
        let notice = block_on(open_design_review(
            OpenDesignReviewInput {
                session_id: "ses_a",
                endpoint: &ep,
                explicit: false,
                disabled_by: None,
                report_opened: false,
            },
            remote.fetch(),
            opener.launch(),
        ));
        assert_eq!(
            notice,
            Some(Notice {
                variant: NoticeVariant::Error,
                code: Some(NoticeCode::LaunchFailed),
                message: format!("Could not open a browser. Design review: {REVIEW}"),
                url: Some(REVIEW.into()),
                network: None,
                variable: None,
            })
        );
        assert_eq!(
            remote.calls(),
            vec![
                r#"POST /design/session/ses_a/launch {"explicit":false}"#,
                r#"POST /design/session/ses_a/launch/release {"token":7}"#,
            ]
        );
    }

    #[test]
    fn with_launches_disabled_nothing_is_claimed_and_the_link_is_shown() {
        let ep = endpoint();
        let remote = MockServer::new(vec![]);
        let opener = MockBrowser::new(true);
        let notice = block_on(open_design_review(
            OpenDesignReviewInput {
                session_id: "ses_a",
                endpoint: &ep,
                explicit: false,
                disabled_by: Some("REDCODE_NO_BROWSER"),
                report_opened: false,
            },
            remote.fetch(),
            opener.launch(),
        ));
        assert_eq!(
            notice,
            Some(Notice {
                variant: NoticeVariant::Info,
                code: Some(NoticeCode::BrowserDisabled),
                message: format!(
                    "Browser launch is disabled by REDCODE_NO_BROWSER. Design review: {REVIEW}"
                ),
                url: Some(REVIEW.into()),
                network: None,
                variable: Some("REDCODE_NO_BROWSER".into()),
            })
        );
        assert!(opener.launched().is_empty());
        assert_eq!(remote.calls(), vec!["GET /design/session/ses_a/link"]);
    }

    #[test]
    fn a_server_without_launch_claims_opens_its_plain_link() {
        let ep = endpoint();
        let remote = MockServer::new(vec![]);
        let opener = MockBrowser::new(true);
        let notice = block_on(open_design_review(
            OpenDesignReviewInput {
                session_id: "ses_a",
                endpoint: &ep,
                explicit: true,
                disabled_by: None,
                report_opened: false,
            },
            remote.fetch(),
            opener.launch(),
        ));
        assert_eq!(notice, None);
        assert_eq!(opener.launched(), vec![REVIEW]);
    }

    #[test]
    fn a_refused_claim_falls_back_to_the_plain_link_and_a_failed_launch_shows_it() {
        let ep = endpoint();
        let remote = MockServer::new(vec![]);
        let opener = MockBrowser::new(false);
        let notice = block_on(open_design_review(
            OpenDesignReviewInput {
                session_id: "ses_a",
                endpoint: &ep,
                explicit: true,
                disabled_by: None,
                report_opened: false,
            },
            remote.fetch(),
            opener.launch(),
        ));
        assert_eq!(
            notice,
            Some(Notice {
                variant: NoticeVariant::Error,
                code: Some(NoticeCode::LaunchFailed),
                message: format!("Could not open a browser. Design review: {REVIEW}"),
                url: Some(REVIEW.into()),
                network: None,
                variable: None,
            })
        );
        assert_eq!(
            remote.calls(),
            vec![
                r#"POST /design/session/ses_a/launch {"explicit":true}"#,
                "GET /design/session/ses_a/link",
            ]
        );
    }

    #[test]
    fn a_review_with_a_network_address_names_it_after_an_announced_launch_and_in_every_notice() {
        let ep = endpoint();
        let network = "http://192.168.1.20:4096/design/session/ses_a/review?ticket=signed";
        let remote = MockServer::new(vec![
            json!({ "outcome": "claimed", "token": 1, "url": REVIEW, "network": network, "connected": 0 }),
            json!({ "outcome": "connected", "url": REVIEW, "network": network, "connected": 1 }),
        ]);
        let opener = MockBrowser::new(true);

        let first = block_on(open_design_review(
            OpenDesignReviewInput {
                session_id: "ses_a",
                endpoint: &ep,
                explicit: true,
                disabled_by: None,
                report_opened: true,
            },
            remote.fetch(),
            opener.launch(),
        ));
        assert_eq!(
            first,
            Some(Notice {
                variant: NoticeVariant::Info,
                code: Some(NoticeCode::Opened),
                message: format!("Design review: {REVIEW}\nOn another device: {network}"),
                url: Some(REVIEW.into()),
                network: Some(network.into()),
                variable: None,
            })
        );

        let second = block_on(open_design_review(
            OpenDesignReviewInput {
                session_id: "ses_a",
                endpoint: &ep,
                explicit: true,
                disabled_by: None,
                report_opened: true,
            },
            remote.fetch(),
            opener.launch(),
        ));
        assert_eq!(
            second,
            Some(Notice {
                variant: NoticeVariant::Info,
                code: Some(NoticeCode::AlreadyOpen),
                message: format!(
                    "The Design review is already open in a browser tab; switch to it there. {REVIEW}\nOn another device: {network}"
                ),
                url: Some(REVIEW.into()),
                network: Some(network.into()),
                variable: None,
            })
        );
    }

    #[test]
    fn an_announced_launch_names_its_loopback_address() {
        let ep = endpoint();
        let remote = MockServer::new(vec![
            json!({ "outcome": "claimed", "token": 1, "url": REVIEW, "connected": 0 }),
        ]);
        let opener = MockBrowser::new(true);
        let notice = block_on(open_design_review(
            OpenDesignReviewInput {
                session_id: "ses_a",
                endpoint: &ep,
                explicit: true,
                disabled_by: None,
                report_opened: true,
            },
            remote.fetch(),
            opener.launch(),
        ));
        assert_eq!(
            notice,
            Some(Notice {
                variant: NoticeVariant::Info,
                code: Some(NoticeCode::Opened),
                message: format!("Design review: {REVIEW}"),
                url: Some(REVIEW.into()),
                network: None,
                variable: None,
            })
        );
    }

    #[test]
    fn design_review_url_is_the_ticketless_review_route_optionally_simplified_for_embedding() {
        assert_eq!(
            design_review_url("http://127.0.0.1:4096", "ses_a", None),
            "http://127.0.0.1:4096/design/session/ses_a/review"
        );
        assert_eq!(
            design_review_url(
                "http://127.0.0.1:4096/",
                "ses_a",
                Some(DesignReviewUrlOptions {
                    embed: true,
                    canvas: false,
                })
            ),
            "http://127.0.0.1:4096/design/session/ses_a/review?embed=1"
        );
        assert!(!design_review_url("https://devbox.local:8443/base", "ses_a", None).contains("ticket"));
    }
}
