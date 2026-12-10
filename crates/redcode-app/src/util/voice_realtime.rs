//! 1:1 port of `packages/util/src/voice-realtime.ts`.
//!
//! Single-use Scribe realtime transcription protocol client. The server's API key never enters
//! this client.

use crate::util::base64::bytes_to_base64;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use url::Url;

pub const REALTIME_SAMPLE_RATE: u32 = 16_000;
pub const REALTIME_AUTO_COMMIT_SAMPLES: usize = 80_000;
pub const REALTIME_MAX_BUFFERED_BYTES: usize = 1_000_000;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VoiceRealtimeAccess {
    pub token: String,
    pub url: String,
    pub language: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct VoiceRealtimeFinish {
    pub text: String,
    pub complete: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
}

/// Abstract WebSocket transport so native GPUI clients and in-process tests share the exact same
/// protocol state machine.
pub trait VoiceRealtimeSocket {
    fn is_open(&self) -> bool;
    fn buffered_amount(&self) -> usize;
    fn send_text(&mut self, payload: String) -> Result<(), String>;
    fn close(&mut self);
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RealtimeServerEvent {
    SessionStarted,
    PartialTranscript,
    CommittedTranscript,
    ProviderError,
    Ignored,
}

/// Builds the authenticated Scribe v2 realtime WebSocket URL.
pub fn build_realtime_url(access: &VoiceRealtimeAccess) -> Result<Url, String> {
    let mut url = Url::parse(&access.url).map_err(|e| e.to_string())?;
    {
        let mut pairs = url.query_pairs_mut();
        pairs.append_pair("model_id", "scribe_v2_realtime");
        pairs.append_pair("token", &access.token);
        pairs.append_pair("audio_format", "pcm_16000");
        pairs.append_pair("commit_strategy", "manual");
        if let Some(language) = access.language.as_deref().filter(|l| !l.is_empty()) {
            pairs.append_pair("language_code", language);
        }
    }
    Ok(url)
}

fn is_provider_error_type(message_type: &str) -> bool {
    message_type.contains("error")
        || message_type.contains("exceeded")
        || message_type.contains("rate_limited")
        || message_type.contains("queue_overflow")
}

fn sanitize_provider_event_type(message_type: &str) -> &str {
    if (1..=80).contains(&message_type.len())
        && message_type
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b == b'_')
    {
        message_type
    } else {
        "provider_error"
    }
}

/// Single-use Scribe connection.
pub struct VoiceRealtime<S: VoiceRealtimeSocket> {
    socket: Option<S>,
    endpoint_label: String,
    committed: Vec<String>,
    partial: String,
    ready: bool,
    broken: bool,
    pending_commit: bool,
    pending_failed: bool,
    samples: usize,
    failure: Option<String>,
    update: Box<dyn FnMut(&str)>,
}

impl<S: VoiceRealtimeSocket> VoiceRealtime<S> {
    pub fn new(update: impl FnMut(&str) + 'static) -> Self {
        Self {
            socket: None,
            endpoint_label: String::new(),
            committed: Vec::new(),
            partial: String::new(),
            ready: false,
            broken: false,
            pending_commit: false,
            pending_failed: false,
            samples: 0,
            failure: None,
            update: Box::new(update),
        }
    }

    pub fn text(&self) -> String {
        let mut parts: Vec<&str> = self
            .committed
            .iter()
            .map(String::as_str)
            .filter(|s| !s.is_empty())
            .collect();
        if !self.partial.is_empty() {
            parts.push(&self.partial);
        }
        parts.join(" ")
    }

    pub fn is_ready(&self) -> bool {
        self.ready
    }

    pub fn is_broken(&self) -> bool {
        self.broken
    }

    pub fn has_pending_commit(&self) -> bool {
        self.pending_commit
    }

    pub fn failure(&self) -> Option<&str> {
        self.failure.as_deref()
    }

    pub fn socket(&self) -> Option<&S> {
        self.socket.as_ref()
    }

    pub fn socket_mut(&mut self) -> Option<&mut S> {
        self.socket.as_mut()
    }

    /// Attaches an opened WebSocket created from [`build_realtime_url`].
    pub fn attach(
        &mut self,
        access: &VoiceRealtimeAccess,
        connect: impl FnOnce(Url) -> Result<S, String>,
    ) -> Result<(), String> {
        let url = build_realtime_url(access)?;
        let label = format!("{}{}", url.origin().ascii_serialization(), url.path());
        self.endpoint_label = label.clone();
        match connect(url) {
            Ok(socket) => {
                self.socket = Some(socket);
                Ok(())
            }
            Err(_) => Err(format!(
                "Could not open the realtime WebSocket at {label}. Check the endpoint and browser network policy."
            )),
        }
    }

    /// Processes an incoming JSON WebSocket text frame.
    pub fn on_message(&mut self, raw: &str) -> RealtimeServerEvent {
        let Ok(value) = serde_json::from_str::<Value>(raw) else {
            return RealtimeServerEvent::Ignored;
        };
        let Some(message_type) = value.get("message_type").and_then(Value::as_str) else {
            return RealtimeServerEvent::Ignored;
        };
        match message_type {
            "session_started" => {
                self.ready = true;
                RealtimeServerEvent::SessionStarted
            }
            "partial_transcript" => {
                self.partial = value
                    .get("text")
                    .and_then(Value::as_str)
                    .map(|s| s.trim().to_owned())
                    .unwrap_or_default();
                let current = self.text();
                (self.update)(&current);
                RealtimeServerEvent::PartialTranscript
            }
            "committed_transcript" => {
                let text = value
                    .get("text")
                    .and_then(Value::as_str)
                    .map(|s| s.trim().to_owned())
                    .unwrap_or_default();
                if !text.is_empty() {
                    self.committed.push(text);
                }
                self.partial.clear();
                let current = self.text();
                (self.update)(&current);
                self.pending_commit = false;
                RealtimeServerEvent::CommittedTranscript
            }
            other if is_provider_error_type(other) => {
                self.broken = true;
                let safe = sanitize_provider_event_type(other);
                self.failure = Some(format!(
                    "Realtime provider event: {safe}. Check API key permissions and quota."
                ));
                if self.pending_commit {
                    self.pending_commit = false;
                    self.pending_failed = true;
                }
                RealtimeServerEvent::ProviderError
            }
            _ => RealtimeServerEvent::Ignored,
        }
    }

    pub fn on_error(&mut self) {
        self.broken = true;
        self.failure = Some(format!(
            "WebSocket connection to {} failed. The browser does not expose handshake status; check browser network logs, proxy, firewall and TLS.",
            self.endpoint_label
        ));
        if self.pending_commit {
            self.pending_commit = false;
            self.pending_failed = true;
        }
    }

    pub fn on_close(&mut self, code: u16) {
        self.broken = true;
        if self.failure.is_none() {
            self.failure = Some(format!(
                "WebSocket closed (code {code}) at {}. Check network and provider access.",
                self.endpoint_label
            ));
        }
        if self.pending_commit {
            self.pending_commit = false;
            self.pending_failed = true;
        }
    }

    /// Streams raw 16 kHz PCM16-LE bytes as a base64 `input_audio_chunk`, triggering an
    /// automatic commit every 80,000 samples (5 seconds) when no commit is in flight.
    pub fn send(&mut self, pcm: &[u8]) {
        let Some(socket) = self.socket.as_mut() else {
            return;
        };
        if !socket.is_open() || self.broken {
            return;
        }
        if socket.buffered_amount() > REALTIME_MAX_BUFFERED_BYTES {
            self.broken = true;
            self.failure = Some("Realtime audio queue overflowed; check network throughput.".into());
            socket.close();
            return;
        }
        let payload = json!({
            "message_type": "input_audio_chunk",
            "audio_base_64": bytes_to_base64(pcm),
            "sample_rate": REALTIME_SAMPLE_RATE,
        })
        .to_string();
        if socket.send_text(payload).is_err() {
            self.broken = true;
            self.failure = Some("Realtime audio could not be sent over the WebSocket.".into());
            socket.close();
            return;
        }
        self.samples += pcm.len() / 2;
        if self.samples >= REALTIME_AUTO_COMMIT_SAMPLES && !self.pending_commit {
            self.samples = 0;
            if !self.send_commit_frame() {
                self.broken = true;
            }
        }
    }

    /// Sends a manual commit frame (`audio_base_64: ""`, `commit: true`).
    pub fn send_commit_frame(&mut self) -> bool {
        let Some(socket) = self.socket.as_mut() else {
            return false;
        };
        if !socket.is_open() || self.broken {
            return false;
        }
        let payload = json!({
            "message_type": "input_audio_chunk",
            "audio_base_64": "",
            "sample_rate": REALTIME_SAMPLE_RATE,
            "commit": true,
        })
        .to_string();
        if socket.send_text(payload).is_err() {
            self.pending_commit = false;
            return false;
        }
        self.pending_commit = true;
        true
    }

    /// Completes the session using a caller-supplied driver that drains incoming frames until a
    /// pending commit resolves (returning `true` on `committed_transcript`, `false` on timeout/failure).
    pub fn finish_with(
        &mut self,
        mut await_commit: impl FnMut(&mut Self) -> bool,
    ) -> VoiceRealtimeFinish {
        if self.pending_failed {
            let text = self.text();
            let detail = self
                .failure
                .clone()
                .unwrap_or_else(|| "Realtime segment confirmation timed out.".into());
            self.cancel();
            return VoiceRealtimeFinish {
                text,
                complete: false,
                detail: Some(detail),
            };
        }
        if self.pending_commit && !await_commit(self) {
            let text = self.text();
            let detail = self
                .failure
                .clone()
                .unwrap_or_else(|| "Realtime segment confirmation timed out.".into());
            self.cancel();
            return VoiceRealtimeFinish {
                text,
                complete: false,
                detail: Some(detail),
            };
        }
        let complete = self.send_commit_frame() && await_commit(self);
        let text = self.text();
        let detail = if complete {
            None
        } else {
            Some(
                self.failure
                    .clone()
                    .unwrap_or_else(|| "Realtime final confirmation timed out.".into()),
            )
        };
        self.cancel();
        VoiceRealtimeFinish {
            text,
            complete,
            detail,
        }
    }

    pub fn cancel(&mut self) {
        self.pending_commit = false;
        if let Some(mut socket) = self.socket.take() {
            socket.close();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::collections::VecDeque;
    use std::rc::Rc;

    type FrameHandler = Box<dyn FnMut(&Value, &mut VecDeque<String>)>;

    struct MockSocket {
        open: bool,
        sent: Vec<Value>,
        inbox: VecDeque<String>,
        on_frame: FrameHandler,
    }

    impl MockSocket {
        fn new(on_frame: impl FnMut(&Value, &mut VecDeque<String>) + 'static) -> Self {
            let mut inbox = VecDeque::new();
            inbox.push_back(json!({ "message_type": "session_started" }).to_string());
            Self {
                open: true,
                sent: Vec::new(),
                inbox,
                on_frame: Box::new(on_frame),
            }
        }

        fn pop_inbox(&mut self) -> Option<String> {
            self.inbox.pop_front()
        }
    }

    impl VoiceRealtimeSocket for MockSocket {
        fn is_open(&self) -> bool {
            self.open
        }
        fn buffered_amount(&self) -> usize {
            0
        }
        fn send_text(&mut self, payload: String) -> Result<(), String> {
            let frame: Value = serde_json::from_str(&payload).map_err(|e| e.to_string())?;
            (self.on_frame)(&frame, &mut self.inbox);
            self.sent.push(frame);
            Ok(())
        }
        fn close(&mut self) {
            self.open = false;
        }
    }

    fn drain_inbox(client: &mut VoiceRealtime<MockSocket>) {
        while let Some(msg) = client.socket_mut().and_then(MockSocket::pop_inbox) {
            client.on_message(&msg);
        }
    }

    #[test]
    fn streams_pcm_reports_partials_and_commits_the_final_transcript() {
        let updates: Rc<RefCell<Vec<String>>> = Rc::new(RefCell::new(Vec::new()));
        let updates_ref = Rc::clone(&updates);
        let mut client = VoiceRealtime::new(move |text| {
            updates_ref.borrow_mut().push(text.to_owned());
        });

        let captured_url: Rc<RefCell<Option<Url>>> = Rc::new(RefCell::new(None));
        let url_ref = Rc::clone(&captured_url);
        client
            .attach(
                &VoiceRealtimeAccess {
                    token: "single-use".into(),
                    url: "ws://127.0.0.1:9999/voice".into(),
                    language: Some("pt".into()),
                },
                move |url| {
                    *url_ref.borrow_mut() = Some(url);
                    Ok(MockSocket::new(|frame, inbox| {
                        if frame.get("commit").and_then(Value::as_bool) == Some(true) {
                            inbox.push_back(
                                json!({ "message_type": "committed_transcript", "text": "olá mundo" })
                                    .to_string(),
                            );
                        } else {
                            inbox.push_back(
                                json!({ "message_type": "partial_transcript", "text": "olá" })
                                    .to_string(),
                            );
                        }
                    }))
                },
            )
            .expect("attach");

        let url = captured_url.borrow().clone().expect("url");
        assert!(url.as_str().contains("model_id=scribe_v2_realtime"));
        assert!(url.as_str().contains("language_code=pt"));

        drain_inbox(&mut client);
        assert!(client.is_ready());

        client.send(&[1, 2, 3, 4]);
        drain_inbox(&mut client);
        assert!(updates.borrow().iter().any(|u| u == "olá"));

        let sent_before_close = Rc::new(RefCell::new(Vec::new()));
        let sent_ref = Rc::clone(&sent_before_close);
        let result = client.finish_with(|c| {
            drain_inbox(c);
            if let Some(sock) = c.socket() {
                *sent_ref.borrow_mut() = sock.sent.clone();
            }
            !c.has_pending_commit() && !c.is_broken()
        });

        assert_eq!(
            result,
            VoiceRealtimeFinish {
                text: "olá mundo".into(),
                complete: true,
                detail: None,
            }
        );
        assert_eq!(
            *sent_before_close.borrow(),
            vec![
                json!({ "message_type": "input_audio_chunk", "audio_base_64": "AQIDBA==", "sample_rate": 16000 }),
                json!({ "message_type": "input_audio_chunk", "audio_base_64": "", "sample_rate": 16000, "commit": true }),
            ]
        );
    }

    #[test]
    fn waits_for_an_earlier_segment_before_confirming_the_final_segment() {
        let commits: Rc<RefCell<usize>> = Rc::new(RefCell::new(0));
        let commits_ref = Rc::clone(&commits);
        let mut client = VoiceRealtime::new(|_| {});

        client
            .attach(
                &VoiceRealtimeAccess {
                    token: "one-use".into(),
                    url: "ws://127.0.0.1:9999/voice".into(),
                    language: None,
                },
                move |_| {
                    Ok(MockSocket::new(move |frame, inbox| {
                        if frame.get("commit").and_then(Value::as_bool) != Some(true) {
                            return;
                        }
                        let mut count = commits_ref.borrow_mut();
                        *count += 1;
                        let text = if *count == 1 {
                            "primeira parte"
                        } else {
                            "final"
                        };
                        inbox.push_back(
                            json!({ "message_type": "committed_transcript", "text": text })
                                .to_string(),
                        );
                    }))
                },
            )
            .expect("attach");
        drain_inbox(&mut client);

        client.send(&vec![0u8; 160_000]);
        assert!(client.has_pending_commit());
        client.send(&[1, 2]);

        let result = client.finish_with(|c| {
            drain_inbox(c);
            !c.has_pending_commit() && !c.is_broken()
        });
        assert_eq!(
            result,
            VoiceRealtimeFinish {
                text: "primeira parte final".into(),
                complete: true,
                detail: None,
            }
        );
        assert_eq!(*commits.borrow(), 2);
    }
}
