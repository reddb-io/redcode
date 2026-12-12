//! Real interactive WebSocket PTY stream (`POST /api/pty/:id/connect-token` -> `WS /api/pty/:id/connect`).

use crate::client::ClientError;
use crate::service::Endpoint;
use futures_util::{SinkExt, StreamExt};
use tokio::sync::mpsc;
use tokio_tungstenite::{connect_async, tungstenite::Message};

/// Strip basic ANSI escape sequences so PTY output renders cleanly in monospace terminal views.
pub fn strip_ansi_escapes(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut chars = input.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\x1b' {
            if let Some(&next) = chars.peek() {
                if next == '[' {
                    chars.next();
                    for ch in chars.by_ref() {
                        if ('@'..='~').contains(&ch) {
                            break;
                        }
                    }
                    continue;
                } else if next == ']' {
                    chars.next();
                    while let Some(ch) = chars.next() {
                        if ch == '\x07' {
                            break;
                        }
                        if ch == '\x1b' && chars.peek() == Some(&'\\') {
                            chars.next();
                            break;
                        }
                    }
                    continue;
                }
            }
            continue;
        }
        if c == '\r' {
            continue;
        }
        out.push(c);
    }
    out
}

/// Converts an HTTP(S) endpoint URL and PTY ticket into a WebSocket PTY connect URL.
pub fn build_pty_ws_url(endpoint: &Endpoint, pty_id: &str, ticket: &str, directory: &str) -> String {
    let base = if let Some(rest) = endpoint.url.strip_prefix("https://") {
        format!("wss://{rest}")
    } else if let Some(rest) = endpoint.url.strip_prefix("http://") {
        format!("ws://{rest}")
    } else {
        endpoint.url.clone()
    };
    let encoded_dir = url_encode_component(directory);
    let encoded_ticket = url_encode_component(ticket);
    format!(
        "{}/api/pty/{pty_id}/connect?location%5Bdirectory%5D={encoded_dir}&ticket={encoded_ticket}",
        base.trim_end_matches('/')
    )
}

fn url_encode_component(input: &str) -> String {
    let mut out = String::with_capacity(input.len() + 8);
    for b in input.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char);
            }
            other => {
                out.push('%');
                out.push(HEX[(other >> 4) as usize] as char);
                out.push(HEX[(other & 0x0f) as usize] as char);
            }
        }
    }
    out
}

const HEX: &[u8; 16] = b"0123456789ABCDEF";

/// Opens a bidirectional PTY WebSocket stream: write stdin to `stdin_rx`, read output chunks on `stdout_tx`.
pub async fn run_pty_websocket(
    ws_url: String,
    mut stdin_rx: mpsc::UnboundedReceiver<String>,
    stdout_tx: mpsc::UnboundedSender<String>,
) -> Result<(), ClientError> {
    let (ws_stream, _) = connect_async(&ws_url).await.map_err(|err| ClientError::Status {
        status: 502,
        body: format!("PTY WebSocket handshake failed: {err}"),
    })?;
    let (mut write, mut read) = ws_stream.split();
    let mut keepalive = tokio::time::interval(std::time::Duration::from_secs(25));
    keepalive.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    // Consume immediate first tick so first ping fires after 25s.
    keepalive.tick().await;

    loop {
        tokio::select! {
            _ = keepalive.tick() => {
                if write.send(Message::Ping(Vec::new().into())).await.is_err() {
                    break;
                }
            }
            Some(input) = stdin_rx.recv() => {
                if write.send(Message::Text(input.into())).await.is_err() {
                    break;
                }
            }
            next = read.next() => {
                match next {
                    Some(Ok(Message::Text(text))) => {
                        if text.trim() == r#"{"type":"ping"}"# {
                            continue;
                        }
                        if !text.is_empty() && stdout_tx.send(text.to_string()).is_err() {
                            break;
                        }
                    }
                    Some(Ok(Message::Binary(bytes))) => {
                        let text = String::from_utf8_lossy(&bytes).into_owned();
                        if !text.is_empty() && stdout_tx.send(text).is_err() {
                            break;
                        }
                    }
                    Some(Ok(Message::Ping(payload))) => {
                        let _ = write.send(Message::Pong(payload)).await;
                    }
                    Some(Ok(Message::Close(_))) | None => break,
                    Some(Ok(_)) => {}
                    Some(Err(_)) => break,
                }
            }
        }
    }
    Ok(())
}
