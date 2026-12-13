//! Waves 4 & 5 — Deep Settings, 5-Flow Provider Auth + Multi-Account, S1/S2 Dual-Reasoning Config,
//! HTTPS Remote Access Tunnel (`opentunnel.xyz`), Project Settings, Agent Tools Install/Probe,
//! Agents Hub Worktree Integration + Harness Run Launcher, and Native WSL/SSH/Updater Bridges.

use crate::app::{AbortOnDrop, RedcodeDesktop};
use crate::composer::ReasoningMode;
use crate::icons::RcIcon;
use crate::state::{ConnectionState, InspectorTab, Page, SettingsSection, directory_basename};
use redcode_app::composer::reasoning::options::{REASONING_CHOICES, reasoning_choice_key};
use redcode_app::gui_extensions::pairing::routes::{PairingRoute, RouteKind, pairing_routes};
use redcode_app::gui_extensions::ssh::target::{ConnectionTargetInput, connection_target};
use redcode_app::settings::providers::accounts::{
    ConnectionInfo, IntegrationInfo, ProviderAccount, active_provider_account, provider_accounts,
};
use redcode_app::util::integration_order::provider_rank;
use redcode_app::util::redact::{contains_secret, redact, redact_deep, redact_url};
use reddb_design_system_gpui::{
    Appearance, ControlSize, TextRole,
    app::{PropertyPanel, SettingsRow},
    base::{
        Badge, Button, ButtonVariant, Card, CodeBlock, Divider, Eyebrow, Heading, StatusIndicator,
        Switch, Text, Tone,
    },
    gpui::{prelude::FluentBuilder as _, *},
};
use serde_json::{Value, json};
use std::time::Duration;

/// Redacts recognized secrets, tokens, and URL credentials from diagnostic/error strings.
fn redact_diagnostic_text(text: &str) -> String {
    redact(text)
}

/// Deep-redacts a JSON payload and pretty-prints it up to `max_chars`.
/// Returns `(redacted_pretty_json, secrets_were_redacted)`.
fn redact_json_preview(value: &Value, max_chars: usize) -> (String, bool) {
    let raw = serde_json::to_string_pretty(value).unwrap_or_default();
    let redacted_value = redact_deep(value);
    let safe = redact(&serde_json::to_string_pretty(&redacted_value).unwrap_or_default());
    let had_secret = safe != raw || contains_secret(&raw);
    let truncated: String = safe.chars().take(max_chars).collect();
    (truncated, had_secret)
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct AccountDisplayRow {
    id: String,
    label: String,
    provider: String,
    method: String,
    active: bool,
}

/// Resolves multi-account provider credentials through `redcode_app::settings::providers::accounts`
/// (preserving active-first order and filtering out environment-only connections).
fn resolve_provider_account_rows(
    integrations: Option<&Value>,
    credentials: &[redcode_client::CredentialInfo],
) -> Vec<AccountDisplayRow> {
    if let Some(val) = integrations {
        let arr = val.get("data").unwrap_or(val);
        if let Ok(parsed) = serde_json::from_value::<Vec<IntegrationInfo>>(arr.clone()) {
            let mut rows = Vec::new();
            for integration in &parsed {
                let active_id = active_provider_account(Some(integration)).map(|a| a.id);
                for account in provider_accounts(Some(integration)) {
                    let is_active = active_id.as_deref() == Some(account.id.as_str());
                    rows.push(AccountDisplayRow {
                        id: account.id,
                        label: redact_diagnostic_text(&account.label),
                        provider: if integration.name.is_empty() {
                            integration.id.clone()
                        } else {
                            integration.name.clone()
                        },
                        method: account.method,
                        active: is_active,
                    });
                }
            }
            if !rows.is_empty() {
                return rows;
            }
        }
    }

    // Fallback: project flat `CredentialInfo` records through `IntegrationInfo` + `provider_accounts`.
    let mut ordered_creds: Vec<&redcode_client::CredentialInfo> = credentials.iter().collect();
    ordered_creds.sort_by_key(|c| u8::from(!c.active.unwrap_or(false)));

    let connections: Vec<ConnectionInfo> = ordered_creds
        .iter()
        .map(|cred| {
            let label = cred
                .label
                .clone()
                .or_else(|| cred.name.clone())
                .unwrap_or_else(|| cred.id.clone());
            let provider = cred
                .provider
                .clone()
                .or_else(|| cred.integration_id.clone())
                .unwrap_or_else(|| "provider".to_owned());
            ConnectionInfo::Credential(ProviderAccount {
                id: cred.id.clone(),
                label,
                method: provider,
            })
        })
        .collect();

    let synthetic = IntegrationInfo {
        id: "credentials".to_owned(),
        name: "Credentials".to_owned(),
        methods: Vec::new(),
        connections,
    };

    let active_first_id = active_provider_account(Some(&synthetic)).map(|a| a.id);
    provider_accounts(Some(&synthetic))
        .into_iter()
        .map(|account| {
            let explicit_active = credentials
                .iter()
                .find(|c| c.id == account.id)
                .and_then(|c| c.active);
            let is_active =
                explicit_active.unwrap_or_else(|| active_first_id.as_deref() == Some(account.id.as_str()));
            AccountDisplayRow {
                id: account.id,
                label: redact_diagnostic_text(&account.label),
                provider: account.method,
                method: "credential".to_owned(),
                active: is_active,
            }
        })
        .collect()
}

fn route_kind_badge(kind: RouteKind) -> (&'static str, Tone) {
    match kind {
        RouteKind::Custom => ("Custom", Tone::Info),
        RouteKind::Local => ("Local LAN", Tone::Success),
        RouteKind::Vpn => ("Mesh VPN", Tone::Warning),
        RouteKind::Other => ("Public", Tone::Neutral),
    }
}

/// Resolves the scannable QR payload and descriptive caption for the Pairing / HTTPS Access card.
/// Prioritizes an active one-time pairing code (composed as `{base}/auth/connect/{code}` when not
/// already a full URL or JSON payload), then the active HTTPS tunnel URL, then the top reachable
/// route, and finally the active daemon server URL as a fallback preview.
fn resolve_pairing_qr_target(
    pairing_code: Option<&str>,
    tunnel_url: Option<&str>,
    routes: &[PairingRoute],
    endpoint_url: &str,
) -> Option<(String, &'static str)> {
    let base_url = tunnel_url
        .map(str::trim)
        .filter(|u| !u.is_empty())
        .or_else(|| routes.first().map(|r| r.url.as_str()))
        .or_else(|| {
            let trimmed = endpoint_url.trim();
            (!trimmed.is_empty()).then_some(trimmed)
        });

    if let Some(code) = pairing_code.map(str::trim).filter(|c| !c.is_empty()) {
        if code.starts_with("http://") || code.starts_with("https://") || code.starts_with('{') {
            return Some((
                code.to_owned(),
                "Scan with RedCode mobile or another device to pair.",
            ));
        }
        if let Some(base) = base_url {
            let trimmed_base = base.trim_end_matches('/');
            return Some((
                format!("{trimmed_base}/auth/connect/{code}"),
                "Scan to pair via one-time connect link.",
            ));
        }
    }

    if let Some(tunnel) = tunnel_url.map(str::trim).filter(|u| !u.is_empty()) {
        return Some((
            tunnel.to_owned(),
            "HTTPS tunnel URL preview · generate a pairing link to embed a one-time code.",
        ));
    }

    if let Some(route) = routes.first() {
        return Some((
            route.url.clone(),
            "Reachable server route preview · generate a pairing link to embed a one-time code.",
        ));
    }

    let trimmed = endpoint_url.trim();
    if !trimmed.is_empty() {
        return Some((
            trimmed.to_owned(),
            "Active server endpoint preview · enable tunnel or generate a pairing link for remote devices.",
        ));
    }

    None
}

/// Builds a shell-free SSH connection target preview via `redcode_app::gui_extensions::ssh::target`.
fn build_ssh_bridge_preview(host: &str, user: &str, port: &str) -> String {
    let cmd = connection_target(&ConnectionTargetInput {
        target: host.to_owned(),
        user: user.to_owned(),
        port: port.to_owned(),
        identity: String::new(),
    });
    redact_diagnostic_text(&cmd)
}

fn first_non_empty_str<'a>(val: &'a Value, keys: &[&str]) -> Option<&'a str> {
    for key in keys {
        if let Some(s) = val
            .get(*key)
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            return Some(s);
        }
    }
    if let Some(data) = val.get("data") {
        for key in keys {
            if let Some(s) = data
                .get(*key)
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                return Some(s);
            }
        }
    }
    None
}

/// Extracts an OAuth / CLI auth attempt identifier from top-level or nested `data` fields.
pub fn extract_auth_attempt_id(val: &Value) -> Option<String> {
    first_non_empty_str(val, &["attemptID", "attemptId", "id"]).map(str::to_owned)
}

/// Extracts the lowercased status/state of an auth attempt (defaulting to `"pending"`).
pub fn extract_auth_status(val: &Value) -> String {
    first_non_empty_str(val, &["status", "state"])
        .map(str::to_ascii_lowercase)
        .unwrap_or_else(|| "pending".to_owned())
}

/// Returns `true` when an auth attempt status represents a terminal state.
pub fn is_terminal_auth_status(status: &str) -> bool {
    matches!(
        status.trim().to_ascii_lowercase().as_str(),
        "completed"
            | "complete"
            | "succeeded"
            | "success"
            | "connected"
            | "failed"
            | "error"
            | "cancelled"
            | "canceled"
            | "expired"
    )
}

/// Returns `true` when an auth attempt status indicates successful completion.
pub fn is_success_auth_status(status: &str) -> bool {
    matches!(
        status.trim().to_ascii_lowercase().as_str(),
        "completed" | "complete" | "succeeded" | "success" | "connected"
    )
}

/// Extracts and redacts textual output, stdout/stderr, message, or error text from an auth payload.
pub fn extract_auth_output(val: &Value) -> Option<String> {
    fn extract_from_obj(obj: &Value) -> Option<String> {
        if let Some(out) = obj
            .get("output")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            return Some(out.to_owned());
        }
        let stdout = obj
            .get("stdout")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty());
        let stderr = obj
            .get("stderr")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty());
        match (stdout, stderr) {
            (Some(o), Some(e)) => return Some(format!("{o}\n{e}")),
            (Some(o), None) => return Some(o.to_owned()),
            (None, Some(e)) => return Some(e.to_owned()),
            (None, None) => {}
        }
        if let Some(msg) = obj
            .get("message")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            return Some(msg.to_owned());
        }
        if let Some(err) = obj.get("error").and_then(|e| {
            e.as_str()
                .or_else(|| e.get("message").and_then(Value::as_str))
        }) {
            let trimmed = err.trim();
            if !trimmed.is_empty() {
                return Some(trimmed.to_owned());
            }
        }
        None
    }

    extract_from_obj(val)
        .or_else(|| val.get("data").and_then(extract_from_obj))
        .map(|text| redact_diagnostic_text(&text))
}

/// Returns `true` when an active OAuth attempt requires or accepts a manual authorization code.
pub fn auth_needs_manual_code(val: &Value) -> bool {
    let status = extract_auth_status(val);
    if is_terminal_auth_status(&status) {
        return false;
    }
    if let Some(method) = first_non_empty_str(val, &["method", "mode", "kind"])
        && matches!(
            method.to_ascii_lowercase().as_str(),
            "code" | "manual" | "pkce"
        )
    {
        return true;
    }
    let flag_true = |key: &str| {
        val.get(key).and_then(Value::as_bool) == Some(true)
            || val
                .get("data")
                .and_then(|d| d.get(key))
                .and_then(Value::as_bool)
                == Some(true)
    };
    if flag_true("needsCode") || flag_true("codeRequired") {
        return true;
    }
    let has_url = first_non_empty_str(val, &["authorizationUrl", "url"]).is_some();
    has_url && status == "pending"
}

impl RedcodeDesktop {
    // ---------- Wave 4: 5-Flow Provider Auth & Multi-Account Manager ----------
    pub fn render_provider_auth_deep(&self, a: &Appearance, cx: &mut Context<Self>) -> AnyElement {
        let s = a.spatial();
        let mut popular: Vec<(&str, &str)> = vec![
            ("red-router", "RedRouter (Recommended)"),
            ("anthropic", "Anthropic"),
            ("openai", "OpenAI / ChatGPT"),
            ("google", "Google Gemini"),
            ("github-copilot", "GitHub Copilot"),
            ("openrouter", "OpenRouter"),
            ("openai-compatible", "OpenAI-Compatible Custom"),
        ];
        popular.sort_by_key(|&(id, _)| provider_rank(id));

        let mut oauth_btns = div().flex().flex_wrap().gap(px(4.));
        for &(id, label) in &popular {
            let pid = id.to_owned();
            oauth_btns = oauth_btns.child(
                Button::new(
                    a,
                    SharedString::from(format!("auth-oauth-{id}")),
                    format!("OAuth · {label}"),
                )
                .variant(ButtonVariant::Secondary)
                .size(ControlSize::Sm)
                .on_click(cx.listener(move |app, _, window, cx| {
                    app.start_oauth_connect(pid.clone(), window, cx);
                })),
            );
        }

        let mut cli_btns = div().flex().flex_wrap().gap(px(4.));
        for &(id, label) in &[
            ("anthropic", "Claude CLI"),
            ("openai", "Codex CLI"),
            ("google", "Gemini CLI"),
        ] {
            let pid = id.to_owned();
            cli_btns = cli_btns.child(
                Button::new(
                    a,
                    SharedString::from(format!("auth-cli-{id}")),
                    format!("CLI Login · {label}"),
                )
                .variant(ButtonVariant::Ghost)
                .size(ControlSize::Sm)
                .on_click(cx.listener(move |app, _, window, cx| {
                    app.start_command_auth(pid.clone(), window, cx);
                })),
            );
        }

        let mut card = Card::new(a)
            .child(Heading::new(a, "OAuth / Device Flow & CLI Login").level(4))
            .child(
                Text::new(
                    a,
                    "Connect via browser OAuth/Device code or server CLI login in addition to API keys.",
                )
                .role(TextRole::Caption)
                .muted(true),
            )
            .child(Divider::new(a, "auth-methods-div"))
            .child(
                SettingsRow::new(a, "Browser OAuth / Device Flow")
                    .description("Sign in through a provider browser session or device code.")
                    .control(oauth_btns),
            )
            .child(
                SettingsRow::new(a, "Server CLI Login")
                    .description("Authenticate using an installed local CLI session on the daemon host.")
                    .control(cli_btns),
            );

        if let Some(ref attempt) = self.active_auth_attempt {
            let (pretty, had_secret) = redact_json_preview(attempt, 1500);
            let status = extract_auth_status(attempt);
            let terminal = is_terminal_auth_status(&status);
            let succeeded = is_success_auth_status(&status);
            let is_command_flow = self
                .auth_attempt_meta
                .as_ref()
                .is_some_and(|(_, _, is_cmd)| *is_cmd);
            let is_polling = self.auth_poll_task.is_some();
            let needs_manual_code = auth_needs_manual_code(attempt);
            let auth_output = extract_auth_output(attempt);
            let auth_url = first_non_empty_str(attempt, &["url", "authorizationUrl"])
                .map(str::to_owned);
            let user_code = first_non_empty_str(attempt, &["userCode", "code"])
                .map(str::to_owned);

            let (status_label, status_tone) = if succeeded {
                ("Connected".to_owned(), Tone::Success)
            } else if matches!(status.as_str(), "cancelled" | "canceled" | "expired") {
                (format!("Ended ({status})"), Tone::Warning)
            } else if terminal {
                ("Failed".to_owned(), Tone::Danger)
            } else if is_polling && is_command_flow {
                ("Polling CLI login…".to_owned(), Tone::Info)
            } else if is_polling {
                ("Polling OAuth sign-in…".to_owned(), Tone::Info)
            } else {
                (format!("Waiting ({status})"), Tone::Warning)
            };

            card = card
                .child(Divider::new(a, "auth-active-attempt-div"))
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .justify_between()
                        .gap(s.gap_sm())
                        .child(
                            div()
                                .flex()
                                .flex_wrap()
                                .items_center()
                                .gap(px(6.))
                                .child(Eyebrow::new(a, "Active Auth Attempt"))
                                .child(StatusIndicator::new(a, status_label).tone(status_tone))
                                .when(had_secret, |row| {
                                    row.child(
                                        Badge::new(a, "auth-attempt-redacted", "Secrets redacted")
                                            .tone(Tone::Warning),
                                    )
                                }),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(4.))
                                .child(
                                    Button::new(a, "btn-poll-auth-status", "Poll Status")
                                        .variant(ButtonVariant::Secondary)
                                        .size(ControlSize::Sm)
                                        .disabled(self.auth_attempt_meta.is_none())
                                        .on_click(cx.listener(|app, _, window, cx| {
                                            app.poll_auth_attempt_once(window, cx);
                                        })),
                                )
                                .child(
                                    Button::new(a, "btn-cancel-auth-attempt", "Cancel")
                                        .variant(ButtonVariant::Ghost)
                                        .size(ControlSize::Sm)
                                        .on_click(cx.listener(|app, _, window, cx| {
                                            app.cancel_auth_attempt(window, cx);
                                        })),
                                ),
                        ),
                )
                .when_some(user_code, |c, code| {
                    let cp = code.clone();
                    c.child(
                        div()
                            .flex()
                            .items_center()
                            .gap(s.gap_sm())
                            .child(
                                Badge::new(a, "auth-device-code", format!("Code: {code}"))
                                    .tone(Tone::Info),
                            )
                            .child(
                                Button::new(a, "btn-copy-auth-code", "Copy Code")
                                    .variant(ButtonVariant::Secondary)
                                    .size(ControlSize::Sm)
                                    .on_click(cx.listener(move |app, _, _, cx| {
                                        app.copy_text(cp.clone(), "Device code", cx);
                                    })),
                            ),
                    )
                })
                .when_some(auth_url, |c, url| {
                    c.child(
                        Button::new(a, "btn-open-auth-url", "Open Sign-In URL in Browser")
                            .variant(ButtonVariant::Primary)
                            .size(ControlSize::Sm)
                            .on_click(move |_, _, cx| {
                                cx.open_url(&url);
                            }),
                    )
                })
                .when(!terminal && !is_command_flow, |c| {
                    let hint = if needs_manual_code {
                        "Paste the authorization code or callback token returned by the provider."
                    } else {
                        "If automatic browser callback does not finish, paste the authorization code below."
                    };
                    c.child(Text::new(a, hint).role(TextRole::Caption).muted(true))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(s.gap_sm())
                                .child(div().flex_1().min_w_0().child(a.field(
                                    "oauth-manual-code",
                                    &self.oauth_code_input,
                                    "Paste authorization code or callback token…",
                                )))
                                .child(
                                    Button::new(a, "btn-submit-oauth-code", "Submit Code")
                                        .variant(ButtonVariant::Primary)
                                        .size(ControlSize::Sm)
                                        .on_click(cx.listener(|app, _, window, cx| {
                                            app.complete_oauth_attempt(window, cx);
                                        })),
                                ),
                        )
                })
                .when_some(auth_output, |c, output| {
                    c.child(Eyebrow::new(a, "Auth Output"))
                        .child(CodeBlock::new(a, "auth-attempt-output", output))
                })
                .child(CodeBlock::new(a, "auth-attempt-json", pretty));
        }

        // Multi-Account Credential Management via `redcode_app::settings::providers::accounts`
        let account_rows =
            resolve_provider_account_rows(self.integrations.as_ref(), &self.credentials);
        let mut creds_card = Card::new(a)
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(Heading::new(a, "Multi-Account Credentials").level(4))
                    .child(
                        Badge::new(
                            a,
                            "creds-count-badge",
                            format!("{} account(s)", account_rows.len()),
                        )
                        .tone(Tone::Neutral),
                    ),
            )
            .child(Divider::new(a, "creds-list-div"));
        if account_rows.is_empty() {
            creds_card = creds_card.child(
                Text::new(a, "No saved credentials loaded yet.")
                    .role(TextRole::Caption)
                    .muted(true),
            );
        } else {
            for (idx, row) in account_rows.into_iter().enumerate() {
                let cid_act = row.id.clone();
                let cid_rm = row.id.clone();
                let cid_ren = row.id.clone();
                let cur_label = row.label.clone();
                let is_active = row.active;
                let renaming = self.renaming_cred_id.as_deref() == Some(row.id.as_str());
                creds_card = creds_card.child(
                    SettingsRow::new(a, row.label)
                        .description(format!("{} · {}", row.provider, row.method))
                        .control(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(6.))
                                .when(is_active, |r| {
                                    r.child(
                                        Badge::new(
                                            a,
                                            SharedString::from(format!("cred-act-b-{idx}")),
                                            "Active",
                                        )
                                        .tone(Tone::Success),
                                    )
                                })
                                .when(!is_active, |r| {
                                    r.child(
                                        Button::new(
                                            a,
                                            SharedString::from(format!("cred-activate-{idx}")),
                                            "Activate",
                                        )
                                        .variant(ButtonVariant::Secondary)
                                        .size(ControlSize::Sm)
                                        .on_click(cx.listener(move |app, _, window, cx| {
                                            let client = app.client.clone();
                                            let id = cid_act.clone();
                                            app.runtime.spawn(async move {
                                                let _ = client.activate_credential(&id).await;
                                            });
                                            app.status_banner =
                                                Some("Activated account credential.".into());
                                            app.load_settings_section_data(
                                                crate::state::SettingsSection::Providers,
                                                window,
                                                cx,
                                            );
                                        })),
                                    )
                                })
                                .child(
                                    Button::new(
                                        a,
                                        SharedString::from(format!("cred-rename-{idx}")),
                                        if renaming { "Cancel" } else { "Rename" },
                                    )
                                    .variant(ButtonVariant::Ghost)
                                    .size(ControlSize::Sm)
                                    .on_click(cx.listener(move |app, _, window, cx| {
                                        if app.renaming_cred_id.as_deref() == Some(cid_ren.as_str())
                                        {
                                            app.renaming_cred_id = None;
                                        } else {
                                            app.renaming_cred_id = Some(cid_ren.clone());
                                            app.cred_rename_input.update(cx, |st, cx| {
                                                st.set_value(cur_label.clone(), window, cx);
                                                st.focus(window, cx);
                                            });
                                        }
                                        cx.notify();
                                    })),
                                )
                                .child(
                                    Button::new(
                                        a,
                                        SharedString::from(format!("cred-remove-{idx}")),
                                        "Remove",
                                    )
                                    .variant(ButtonVariant::Ghost)
                                    .size(ControlSize::Sm)
                                    .on_click(cx.listener(move |app, _, window, cx| {
                                        let client = app.client.clone();
                                        let id = cid_rm.clone();
                                        app.runtime.spawn(async move {
                                            let _ = client.remove_credential(&id).await;
                                        });
                                        app.status_banner = Some("Removed credential.".into());
                                        app.load_settings_section_data(
                                            crate::state::SettingsSection::Providers,
                                            window,
                                            cx,
                                        );
                                    })),
                                ),
                        ),
                );
                if renaming {
                    creds_card = creds_card.child(
                        div()
                            .flex()
                            .items_center()
                            .gap(s.gap_sm())
                            .child(div().flex_1().min_w_0().child(a.field(
                                SharedString::from(format!("cred-ren-in-{idx}")),
                                &self.cred_rename_input,
                                "Credential label",
                            )))
                            .child(
                                Button::new(
                                    a,
                                    SharedString::from(format!("cred-ren-save-{idx}")),
                                    "Save",
                                )
                                .variant(ButtonVariant::Primary)
                                .size(ControlSize::Sm)
                                .on_click(cx.listener(|app, _, window, cx| {
                                    app.commit_rename_credential(window, cx);
                                })),
                            ),
                    );
                }
            }
        }

        div()
            .flex()
            .flex_col()
            .gap(s.gap_md())
            .child(card)
            .child(creds_card)
            .into_any_element()
    }

    pub fn start_oauth_connect(
        &mut self,
        integration_id: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.auth_poll_task = None;
        self.auth_attempt_meta = None;
        let client = self.client.clone();
        let generation = self.generation;
        let integration_id_for_poll = integration_id.clone();
        let task = self
            .runtime
            .spawn(async move { client.oauth_connect(&integration_id, json!({})).await });
        cx.spawn_in(window, async move |owner, cx| {
            let res = task.await;
            let _ = owner.update_in(cx, |app, window, cx| {
                if app.generation != generation {
                    return;
                }
                match res {
                    Ok(Ok(val)) => {
                        if let Some(url) = first_non_empty_str(&val, &["url", "authorizationUrl"]) {
                            cx.open_url(url);
                        }
                        let attempt_id = extract_auth_attempt_id(&val);
                        app.active_auth_attempt = Some(val);
                        if let Some(aid) = attempt_id {
                            app.auth_attempt_meta = Some((integration_id_for_poll, aid, false));
                            app.status_banner = Some(
                                "Started OAuth / Device flow. Polling for completion…".into(),
                            );
                            app.start_auth_attempt_polling(window, cx);
                        } else {
                            app.status_banner = Some("Started OAuth / Device flow.".into());
                        }
                    }
                    Ok(Err(e)) => {
                        app.status_banner = Some(format!(
                            "OAuth failed: {}",
                            redact_diagnostic_text(&e.to_string())
                        ));
                    }
                    Err(e) => {
                        app.status_banner = Some(format!(
                            "OAuth task error: {}",
                            redact_diagnostic_text(&e.to_string())
                        ));
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn start_command_auth(
        &mut self,
        integration_id: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.auth_poll_task = None;
        self.auth_attempt_meta = None;
        let client = self.client.clone();
        let generation = self.generation;
        let integration_id_for_poll = integration_id.clone();
        let task = self
            .runtime
            .spawn(async move { client.command_auth_connect(&integration_id, json!({})).await });
        cx.spawn_in(window, async move |owner, cx| {
            let res = task.await;
            let _ = owner.update_in(cx, |app, window, cx| {
                if app.generation != generation {
                    return;
                }
                match res {
                    Ok(Ok(val)) => {
                        let attempt_id = extract_auth_attempt_id(&val);
                        app.active_auth_attempt = Some(val);
                        if let Some(aid) = attempt_id {
                            app.auth_attempt_meta = Some((integration_id_for_poll, aid, true));
                            app.status_banner =
                                Some("Started CLI login flow. Polling status…".into());
                            app.start_auth_attempt_polling(window, cx);
                        } else {
                            app.status_banner = Some("Started CLI login flow.".into());
                        }
                    }
                    Ok(Err(e)) => {
                        app.status_banner = Some(format!(
                            "CLI login failed: {}",
                            redact_diagnostic_text(&e.to_string())
                        ));
                    }
                    Err(e) => {
                        app.status_banner = Some(format!(
                            "CLI login error: {}",
                            redact_diagnostic_text(&e.to_string())
                        ));
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn start_auth_attempt_polling(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.auth_poll_task = None;
        let Some((integration_id, attempt_id, is_command_flow)) = self.auth_attempt_meta.clone()
        else {
            return;
        };
        let client = self.client.clone();
        let generation = self.generation;
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<Result<Value, String>>();
        let attempt_id_task = attempt_id.clone();

        let poller = self.runtime.spawn(async move {
            let mut consecutive_errors: u8 = 0;
            for _ in 0..120 {
                tokio::time::sleep(Duration::from_millis(1500)).await;
                let res = if is_command_flow {
                    client
                        .command_auth_status(&integration_id, &attempt_id_task)
                        .await
                } else {
                    client.oauth_status(&integration_id, &attempt_id_task).await
                };
                match res {
                    Ok(val) => {
                        consecutive_errors = 0;
                        let terminal = is_terminal_auth_status(&extract_auth_status(&val));
                        if tx.send(Ok(val)).is_err() || terminal {
                            break;
                        }
                    }
                    Err(err) => {
                        consecutive_errors = consecutive_errors.saturating_add(1);
                        let msg = redact_diagnostic_text(&err.to_string());
                        if tx.send(Err(msg)).is_err() || consecutive_errors >= 3 {
                            break;
                        }
                    }
                }
            }
        });
        self.auth_poll_task = Some(AbortOnDrop(poller.abort_handle()));

        cx.spawn_in(window, async move |owner, cx| {
            let mut consecutive_errors: u8 = 0;
            let mut saw_terminal = false;
            while let Some(update) = rx.recv().await {
                let keep_going = owner.update_in(cx, |app, window, cx| {
                    if app.generation != generation {
                        return false;
                    }
                    if app
                        .auth_attempt_meta
                        .as_ref()
                        .map(|(_, id, _)| id.as_str())
                        != Some(attempt_id.as_str())
                    {
                        return false;
                    }
                    match update {
                        Ok(val) => {
                            consecutive_errors = 0;
                            let status = extract_auth_status(&val);
                            let terminal = is_terminal_auth_status(&status);
                            app.active_auth_attempt = Some(val);
                            if terminal {
                                saw_terminal = true;
                                app.auth_poll_task = None;
                                if is_success_auth_status(&status) {
                                    app.status_banner = Some(if is_command_flow {
                                        "CLI login succeeded!".into()
                                    } else {
                                        "Provider connected via OAuth!".into()
                                    });
                                    app.load_settings_section_data(
                                        SettingsSection::Providers,
                                        window,
                                        cx,
                                    );
                                    app.load_settings_section_data(
                                        SettingsSection::AgentTools,
                                        window,
                                        cx,
                                    );
                                } else {
                                    app.status_banner =
                                        Some(format!("Auth flow ended: {status}"));
                                }
                                cx.notify();
                                false
                            } else {
                                cx.notify();
                                true
                            }
                        }
                        Err(err_msg) => {
                            consecutive_errors = consecutive_errors.saturating_add(1);
                            if consecutive_errors >= 3 {
                                app.auth_poll_task = None;
                                app.status_banner =
                                    Some(format!("Auth status polling stopped: {err_msg}"));
                                cx.notify();
                                false
                            } else {
                                app.status_banner = Some(format!(
                                    "Auth poll warning ({consecutive_errors}/3): {err_msg}"
                                ));
                                cx.notify();
                                true
                            }
                        }
                    }
                });
                if !matches!(keep_going, Ok(true)) {
                    break;
                }
            }

            if !saw_terminal && consecutive_errors < 3 {
                let _ = owner.update_in(cx, |app, _, cx| {
                    if app.generation == generation
                        && app.auth_poll_task.is_some()
                        && app
                            .auth_attempt_meta
                            .as_ref()
                            .map(|(_, id, _)| id.as_str())
                            == Some(attempt_id.as_str())
                    {
                        app.auth_poll_task = None;
                        app.status_banner = Some(
                            "Auth polling timed out. Click Poll Status to check again.".into(),
                        );
                        cx.notify();
                    }
                });
            }
        })
        .detach();
    }

    pub fn poll_auth_attempt_once(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some((integration_id, attempt_id, is_command_flow)) = self.auth_attempt_meta.clone()
        else {
            self.status_banner = Some("No active auth attempt to poll.".into());
            cx.notify();
            return;
        };
        let client = self.client.clone();
        let generation = self.generation;
        let task = self.runtime.spawn(async move {
            if is_command_flow {
                client
                    .command_auth_status(&integration_id, &attempt_id)
                    .await
            } else {
                client.oauth_status(&integration_id, &attempt_id).await
            }
        });
        cx.spawn_in(window, async move |owner, cx| {
            let res = task.await;
            let _ = owner.update_in(cx, |app, window, cx| {
                if app.generation != generation {
                    return;
                }
                match res {
                    Ok(Ok(val)) => {
                        let status = extract_auth_status(&val);
                        app.active_auth_attempt = Some(val);
                        if is_terminal_auth_status(&status) {
                            app.auth_poll_task = None;
                            if is_success_auth_status(&status) {
                                app.status_banner = Some(if is_command_flow {
                                    "CLI login succeeded!".into()
                                } else {
                                    "Provider connected via OAuth!".into()
                                });
                                app.load_settings_section_data(
                                    SettingsSection::Providers,
                                    window,
                                    cx,
                                );
                                app.load_settings_section_data(
                                    SettingsSection::AgentTools,
                                    window,
                                    cx,
                                );
                            } else {
                                app.status_banner = Some(format!("Auth flow ended: {status}"));
                            }
                        } else {
                            app.status_banner = Some(format!("Auth status: {status}"));
                        }
                    }
                    Ok(Err(e)) => {
                        app.status_banner = Some(format!(
                            "Auth status check failed: {}",
                            redact_diagnostic_text(&e.to_string())
                        ));
                    }
                    Err(e) => {
                        app.status_banner = Some(format!(
                            "Auth status task error: {}",
                            redact_diagnostic_text(&e.to_string())
                        ));
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn complete_oauth_attempt(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let code = self.oauth_code_input.read(cx).value().trim().to_owned();
        if code.is_empty() {
            self.status_banner = Some("Paste an authorization code or callback token first.".into());
            cx.notify();
            return;
        }
        let Some((integration_id, attempt_id, is_command_flow)) = self.auth_attempt_meta.clone()
        else {
            self.status_banner = Some("No active OAuth attempt to complete.".into());
            cx.notify();
            return;
        };
        if is_command_flow {
            self.status_banner =
                Some("CLI login attempts do not accept manual OAuth codes.".into());
            cx.notify();
            return;
        }

        self.oauth_code_input
            .update(cx, |field, cx| field.set_value("", window, cx));
        self.auth_poll_task = None;
        self.status_banner = Some("Submitting OAuth authorization code…".into());
        cx.notify();

        let client = self.client.clone();
        let generation = self.generation;
        let task = self.runtime.spawn(async move {
            client
                .oauth_complete(&integration_id, &attempt_id, &code)
                .await
        });
        cx.spawn_in(window, async move |owner, cx| {
            let res = task.await;
            let _ = owner.update_in(cx, |app, window, cx| {
                if app.generation != generation {
                    return;
                }
                match res {
                    Ok(Ok(val)) => {
                        let status = extract_auth_status(&val);
                        app.active_auth_attempt = Some(val);
                        app.auth_poll_task = None;
                        if is_terminal_auth_status(&status) && !is_success_auth_status(&status) {
                            app.status_banner = Some(format!("OAuth flow ended: {status}"));
                        } else {
                            app.status_banner = Some("Provider connected via OAuth!".into());
                            app.load_settings_section_data(SettingsSection::Providers, window, cx);
                            app.load_settings_section_data(SettingsSection::AgentTools, window, cx);
                        }
                    }
                    Ok(Err(e)) => {
                        app.status_banner = Some(format!(
                            "OAuth completion failed: {}",
                            redact_diagnostic_text(&e.to_string())
                        ));
                    }
                    Err(e) => {
                        app.status_banner = Some(format!(
                            "OAuth completion error: {}",
                            redact_diagnostic_text(&e.to_string())
                        ));
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn cancel_auth_attempt(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.auth_poll_task = None;
        let meta = self.auth_attempt_meta.take();
        self.active_auth_attempt = None;
        self.oauth_code_input
            .update(cx, |field, cx| field.set_value("", window, cx));

        if let Some((integration_id, attempt_id, is_cmd)) = meta {
            let client = self.client.clone();
            self.runtime.spawn(async move {
                if is_cmd {
                    let _ = client.cancel_command_auth(&integration_id, &attempt_id).await;
                } else {
                    let _ = client.oauth_cancel(&integration_id, &attempt_id).await;
                }
            });
            self.status_banner = Some(if is_cmd {
                "Cancelled CLI login attempt.".into()
            } else {
                "Cancelled OAuth sign-in attempt.".into()
            });
        } else {
            self.status_banner = Some("Cancelled auth attempt.".into());
        }
        cx.notify();
    }

    // ---------- Wave 4: S1/S2 Dual-Reasoning Config & Probe in Settings -> Models ----------
    pub fn render_s1s2_models_config(&self, a: &Appearance, cx: &mut Context<Self>) -> AnyElement {
        let s = a.spatial();
        let active_key = reasoning_choice_key(self.reasoning_mode.into_choice());
        let intel_preview = self
            .intelligence_status
            .as_ref()
            .map(|status| redact_json_preview(status, 1500));

        Card::new(a)
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(s.gap_sm())
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.))
                            .child(RcIcon::Brain.render(px(15.)))
                            .child(
                                Heading::new(a, "Dual-Model / System 1 & System 2 Reasoning")
                                    .level(4),
                            ),
                    )
                    .child(
                        Button::new(a, "btn-refresh-models-dev", "Refresh models.dev Catalog")
                            .variant(ButtonVariant::Ghost)
                            .size(ControlSize::Sm)
                            .on_click(cx.listener(|app, _, window, cx| {
                                let client = app.client.clone();
                                app.runtime.spawn(async move {
                                    let _ = client.refresh_model_catalog().await;
                                });
                                app.status_banner = Some("Refreshed models.dev catalog.".into());
                                app.refresh_all(window, cx);
                            })),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .child(
                        Badge::new(a, "s1s2-active-mode", self.reasoning_mode.short_label())
                            .tone(Tone::Info),
                    )
                    .child(
                        Text::new(a, format!("Canonical option: {active_key}"))
                            .role(TextRole::Caption)
                            .muted(true),
                    ),
            )
            .child(
                SettingsRow::new(a, "Reasoning Mode")
                    .description(self.reasoning_mode.menu_label())
                    .control({
                        let current_label = match self.reasoning_mode {
                            ReasoningMode::Default => "Default",
                            ReasoningMode::Single => "Single",
                            ReasoningMode::Observe => "Observe",
                            ReasoningMode::Dual => "Dual",
                        };
                        let weak_s1s2 = cx.entity().downgrade();
                        crate::settings::settings_select(
                            a,
                            "set-s1s2-mode",
                            current_label,
                            REASONING_CHOICES
                                .iter()
                                .copied()
                                .map(|choice| {
                                    let mode = ReasoningMode::from_choice(choice);
                                    let label = match mode {
                                        ReasoningMode::Default => "Default",
                                        ReasoningMode::Single => "Single",
                                        ReasoningMode::Observe => "Observe",
                                        ReasoningMode::Dual => "Dual",
                                    };
                                    (mode.api_value().to_owned(), label.to_owned())
                                })
                                .collect(),
                            move |val, window, cx| {
                                let _ = weak_s1s2.update(cx, |app, cx| {
                                    let mode = ReasoningMode::from_api(val.as_str());
                                    app.set_reasoning_mode(mode, window, cx);
                                });
                            },
                        )
                    }),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap(s.gap_sm())
                    .child(
                        Button::new(a, "btn-s1s2-save-probe", "Save & Verify (Probe)")
                            .variant(ButtonVariant::Primary)
                            .size(ControlSize::Sm)
                            .on_click(cx.listener(|app, _, window, cx| {
                                let mode = app.reasoning_mode.api_value().to_owned();
                                let client = app.client.clone();
                                let generation = app.generation;
                                let task = app.runtime.spawn(async move {
                                    let _ = client.save_intelligence(json!({ "mode": mode })).await;
                                    client.probe_intelligence(json!({})).await
                                });
                                cx.spawn_in(window, async move |owner, cx| {
                                    let res = task.await;
                                    let _ = owner.update_in(cx, |app, _, cx| {
                                        if app.generation == generation {
                                            match res {
                                                Ok(Ok(val)) => {
                                                    app.intelligence_status = Some(val);
                                                    app.status_banner = Some(
                                                        "S1/S2 dual-reasoning verified & saved."
                                                            .into(),
                                                    );
                                                }
                                                Ok(Err(e)) => {
                                                    app.status_banner = Some(format!(
                                                        "S1/S2 probe warning: {}",
                                                        redact_diagnostic_text(&e.to_string())
                                                    ));
                                                }
                                                Err(e) => {
                                                    app.status_banner = Some(format!(
                                                        "Probe error: {}",
                                                        redact_diagnostic_text(&e.to_string())
                                                    ));
                                                }
                                            }
                                            cx.notify();
                                        }
                                    });
                                })
                                .detach();
                            })),
                    )
                    .child(
                        Button::new(a, "btn-s1s2-discover", "Discover Evaluators")
                            .variant(ButtonVariant::Secondary)
                            .size(ControlSize::Sm)
                            .on_click(cx.listener(|app, _, window, cx| {
                                app.discover_evaluator_models_action(window, cx);
                            })),
                    )
                    .child(
                        Button::new(a, "btn-s1s2-inspect", "Open Evaluations Log")
                            .variant(ButtonVariant::Secondary)
                            .size(ControlSize::Sm)
                            .on_click(cx.listener(|app, _, window, cx| {
                                app.open_intelligence_dialog(window, cx);
                            })),
                    ),
            )
            .when(!self.discovered_eval_models.is_empty(), |card| {
                let mut chips = div().flex().flex_wrap().gap(px(4.));
                for (ei, mid) in self.discovered_eval_models.iter().take(16).enumerate() {
                    chips = chips.child(
                        Badge::new(a, SharedString::from(format!("eval-mod-{ei}")), mid.clone())
                            .tone(Tone::Info),
                    );
                }
                card.child(Eyebrow::new(a, "Discovered Evaluator Models"))
                    .child(chips)
            })
            .when_some(intel_preview, |card, (pretty, had_secret)| {
                card.child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.))
                        .child(Eyebrow::new(a, "Intelligence Probe Diagnostics"))
                        .when(had_secret, |row| {
                            row.child(
                                Badge::new(a, "s1s2-probe-redacted", "Secrets redacted")
                                    .tone(Tone::Warning),
                            )
                        }),
                )
                .child(CodeBlock::new(a, "s1s2-probe-json", pretty))
            })
            .into_any_element()
    }

    // ---------- Wave 4: HTTPS Remote Access Tunnel (`opentunnel.xyz` / Custom Relay) ----------
    pub fn render_https_tunnel_card(&self, a: &Appearance, cx: &mut Context<Self>) -> AnyElement {
        let s = a.spatial();
        let ra = self.active_session.remote_access.as_ref();
        let enabled = ra.is_some_and(|r| r.enabled);
        let status = if enabled {
            ra.and_then(|r| r.mode.as_deref()).unwrap_or("ready")
        } else {
            "disabled"
        };
        let url = ra.and_then(|r| r.url.clone());

        let mut advertised_urls: Vec<String> = match &self.connection {
            ConnectionState::Connected(info) => info.urls.clone(),
            _ => Vec::new(),
        };
        let endpoint_url = self.client.endpoint().url.clone();
        if !endpoint_url.is_empty() && !advertised_urls.contains(&endpoint_url) {
            advertised_urls.push(endpoint_url.clone());
        }
        let routes: Vec<PairingRoute> =
            pairing_routes(&advertised_urls, url.as_deref().unwrap_or(""));

        let mut card = Card::new(a)
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(Heading::new(a, "HTTPS Remote Access & Tunnel (opentunnel.xyz)").level(4))
                    .child(
                        Badge::new(a, "https-tunnel-status", status.to_owned()).tone(
                            if enabled {
                                Tone::Success
                            } else {
                                Tone::Neutral
                            },
                        ),
                    ),
            )
            .child(
                SettingsRow::new(a, "Hosted HTTPS Tunnel (opentunnel.xyz)")
                    .description("Expose this daemon over an encrypted remote pairing tunnel.")
                    .control(
                        Switch::new(
                            a,
                            "https-tunnel-switch",
                            if enabled { "Enabled" } else { "Disabled" },
                            enabled,
                        )
                        .on_change(cx.listener(|app, checked: &bool, window, cx| {
                            let client = app.client.clone();
                            let enable = *checked;
                            app.runtime.spawn(async move {
                                if enable {
                                    let _ = client
                                        .configure_remote_access("https://opentunnel.xyz", true)
                                        .await;
                                } else {
                                    let _ = client.disable_remote_access().await;
                                }
                            });
                            app.status_banner = Some(if enable {
                                "Requested HTTPS tunnel via opentunnel.xyz.".into()
                            } else {
                                "Disabled remote HTTPS tunnel.".into()
                            });
                            app.load_inspector_tab_data(
                                crate::state::InspectorTab::Pairing,
                                window,
                                cx,
                            );
                        })),
                    ),
            )
            .when_some(url.clone(), |c, u| {
                let safe_display = redact_url(&u);
                let u_copy = safe_display.clone();
                c.child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(s.gap_sm())
                        .child(Text::new(a, safe_display).role(TextRole::Code))
                        .child(
                            Button::new(a, "btn-copy-tunnel-url", "Copy URL")
                                .variant(ButtonVariant::Secondary)
                                .size(ControlSize::Sm)
                                .on_click(cx.listener(move |app, _, _, cx| {
                                    app.copy_text(u_copy.clone(), "HTTPS tunnel URL", cx);
                                })),
                        ),
                )
            })
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap(s.gap_sm())
                    .child(
                        Button::new(a, "btn-gen-pair-code", "Generate Pairing Link")
                            .variant(ButtonVariant::Primary)
                            .size(ControlSize::Sm)
                            .on_click(cx.listener(|app, _, window, cx| {
                                app.generate_pairing_code(window, cx);
                            })),
                    ),
            );

        if let Some((qr_payload, qr_caption)) = resolve_pairing_qr_target(
            self.active_session.latest_pairing_code.as_deref(),
            url.as_deref(),
            &routes,
            &endpoint_url,
        ) {
            card = card.child(crate::qrcode::render_qr_card(
                a,
                "https-tunnel-pairing-qr",
                &qr_payload,
                qr_caption,
            ));
        }

        if !routes.is_empty() {
            card = card.child(Eyebrow::new(
                a,
                format!("Reachable Pairing Routes ({})", routes.len()),
            ));
            for (idx, route) in routes.iter().enumerate() {
                let (kind_label, tone) = route_kind_badge(route.kind);
                let safe_url = redact_url(&route.url);
                let copy_url = safe_url.clone();
                card = card.child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(s.gap_sm())
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .flex()
                                .items_center()
                                .gap(px(6.))
                                .child(
                                    Badge::new(
                                        a,
                                        SharedString::from(format!("pair-route-kind-{idx}")),
                                        kind_label,
                                    )
                                    .tone(tone),
                                )
                                .child(
                                    Text::new(a, safe_url).role(TextRole::Code).muted(true),
                                ),
                        )
                        .child(
                            Button::new(
                                a,
                                SharedString::from(format!("pair-route-copy-{idx}")),
                                "Copy",
                            )
                            .variant(ButtonVariant::Ghost)
                            .size(ControlSize::Sm)
                            .on_click(cx.listener(move |app, _, _, cx| {
                                app.copy_text(copy_url.clone(), "Pairing route", cx);
                            })),
                        ),
                );
            }
        }

        card.into_any_element()
    }

    // ---------- Wave 4: Agent Tools Install / Probe Actions ----------
    pub fn render_agent_tools_controls(&self, a: &Appearance, cx: &mut Context<Self>) -> AnyElement {
        let s = a.spatial();
        let tools: &[(&str, &str)] = &[
            ("browser-control", "Browser Control (Chrome Extension + CDP)"),
            ("computer-use", "Computer Use (Desktop Automation)"),
            ("rift", "Rift (Workspace Indexing & Isolation)"),
        ];
        let mut col = div().flex().flex_col().gap(s.gap_sm());
        for &(id, label) in tools {
            let id_inst = id.to_owned();
            let id_probe = id.to_owned();
            col = col.child(
                Card::new(a).child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(s.gap_sm())
                        .child(Text::new(a, label).role(TextRole::Caption).medium(true))
                        .child(
                            div()
                                .flex()
                                .gap(px(4.))
                                .child({
                                    let tid_en = id.to_owned();
                                    Button::new(
                                        a,
                                        SharedString::from(format!("at-enable-{id}")),
                                        "Enable",
                                    )
                                    .variant(ButtonVariant::Ghost)
                                    .size(ControlSize::Sm)
                                    .on_click(cx.listener(move |app, _, window, cx| {
                                        app.toggle_agent_tool_enabled(
                                            tid_en.clone(),
                                            true,
                                            window,
                                            cx,
                                        );
                                    }))
                                })
                                .child({
                                    let tid_dis = id.to_owned();
                                    Button::new(
                                        a,
                                        SharedString::from(format!("at-disable-{id}")),
                                        "Disable",
                                    )
                                    .variant(ButtonVariant::Ghost)
                                    .size(ControlSize::Sm)
                                    .on_click(cx.listener(move |app, _, window, cx| {
                                        app.toggle_agent_tool_enabled(
                                            tid_dis.clone(),
                                            false,
                                            window,
                                            cx,
                                        );
                                    }))
                                })
                                .child(
                                    Button::new(
                                        a,
                                        SharedString::from(format!("at-probe-{id}")),
                                        "Probe",
                                    )
                                    .variant(ButtonVariant::Secondary)
                                    .size(ControlSize::Sm)
                                    .on_click(cx.listener(move |app, _, window, cx| {
                                        let client = app.client.clone();
                                        let tid = id_probe.clone();
                                        let tid_banner = id_probe.clone();
                                        let generation = app.generation;
                                        let task = app
                                            .runtime
                                            .spawn(async move { client.probe_agent_tool(&tid).await });
                                        cx.spawn_in(window, async move |owner, cx| {
                                            let res = task.await;
                                            let _ = owner.update_in(cx, |app, window, cx| {
                                                if app.generation != generation {
                                                    return;
                                                }
                                                match res {
                                                    Ok(Ok(val)) => {
                                                        app.agent_tools_snapshot = Some(val);
                                                        app.status_banner = Some(format!(
                                                            "Probed agent tool `{tid_banner}`."
                                                        ));
                                                    }
                                                    Ok(Err(e)) => {
                                                        app.status_banner = Some(format!(
                                                            "Probe `{tid_banner}` failed: {}",
                                                            redact_diagnostic_text(&e.to_string())
                                                        ));
                                                    }
                                                    Err(e) => {
                                                        app.status_banner = Some(format!(
                                                            "Probe task error: {}",
                                                            redact_diagnostic_text(&e.to_string())
                                                        ));
                                                    }
                                                }
                                                app.load_settings_section_data(
                                                    crate::state::SettingsSection::AgentTools,
                                                    window,
                                                    cx,
                                                );
                                                cx.notify();
                                            });
                                        })
                                        .detach();
                                    })),
                                )
                                .child(
                                    Button::new(
                                        a,
                                        SharedString::from(format!("at-install-{id}")),
                                        "Install / Update",
                                    )
                                    .variant(ButtonVariant::Primary)
                                    .size(ControlSize::Sm)
                                    .on_click(cx.listener(move |app, _, window, cx| {
                                        let client = app.client.clone();
                                        let tid = id_inst.clone();
                                        app.runtime.spawn(async move {
                                            let _ = client.install_agent_tool(&tid).await;
                                        });
                                        app.status_banner =
                                            Some(format!("Requested install for `{id_inst}`."));
                                        app.load_settings_section_data(
                                            crate::state::SettingsSection::AgentTools,
                                            window,
                                            cx,
                                        );
                                    })),
                                ),
                        ),
                ),
            );
        }

        if let Some(ref snapshot) = self.agent_tools_snapshot {
            let (pretty, had_secret) = redact_json_preview(snapshot, 2400);
            col = col.child(
                Card::new(a)
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.))
                            .child(Eyebrow::new(a, "Agent Tools Probe Output"))
                            .when(had_secret, |row| {
                                row.child(
                                    Badge::new(a, "at-probe-redacted", "Secrets redacted")
                                        .tone(Tone::Warning),
                                )
                            }),
                    )
                    .child(CodeBlock::new(a, "at-probe-json", pretty)),
            );
        }

        col.into_any_element()
    }

    // ---------- Wave 4: Agents Hub — Worktree Integration & Harness Run Launcher ----------
    pub fn render_harness_launch_card(&self, a: &Appearance, cx: &mut Context<Self>) -> AnyElement {
        let s = a.spatial();
        let dir = self.active_directory(cx);
        let safe_dir = redact_diagnostic_text(&dir);
        let mut launch_btns = div().flex().flex_wrap().gap(s.gap_sm());
        let mut servers = div().flex().flex_col().gap(s.gap_sm()).child(
            Button::new(a, "harness-mcp-load", "Load workspace MCP servers for Antigravity and ACP")
                .size(ControlSize::Sm).on_click(cx.listener(|app, _, w, cx| {
                    let client = app.client.clone();
                    let directory = app.active_directory(cx);
                    let workspace = directory.clone();
                    let task = app.runtime.spawn(async move { client.list_mcp_servers(&workspace).await });
                    cx.spawn_in(w, async move |owner, cx| {
                        let result = task.await;
                        let _ = owner.update_in(cx, |app, _, cx| {
                            if app.active_directory(cx) != directory { return; }
                            match result {
                                Ok(Ok(list)) => {
                                    app.harness_control.workspace = directory;
                                    app.harness_control.servers = list.into_iter()
                                        .filter(|m| m.status_label() == "connected").map(|m| m.name).collect();
                                    app.harness_control.selected.clear();
                                }
                                Ok(Err(e)) => app.status_banner = Some(e.to_string()),
                                Err(e) => app.status_banner = Some(e.to_string()),
                            }
                            cx.notify();
                        });
                    }).detach();
                })),
        );
        if self.harness_control.workspace == dir {
            let query = self.harness_server_search.read(cx).value().trim().to_lowercase();
            servers = servers.child(a.field("harness-server-search", &self.harness_server_search, "Search MCP servers"));
            let mut list = div().flex().flex_wrap().gap(s.gap_sm());
            for (index, name) in self.harness_control.servers.iter().enumerate() {
                if !name.to_lowercase().contains(&query) { continue; }
                let name = name.clone();
                let selected = self.harness_control.selected.contains(&name);
                list = list.child(Button::new(a, SharedString::from(format!("mcp-server-{index}")),
                    if selected { format!("✓ {name}") } else { name.clone() })
                    .variant(if selected { ButtonVariant::Primary } else { ButtonVariant::Secondary })
                    .size(ControlSize::Sm).on_click(cx.listener(move |app, _, _, cx| {
                        if !app.harness_control.selected.remove(&name) {
                            app.harness_control.selected.insert(name.clone());
                        }
                        cx.notify();
                    })));
            }
            servers = servers.child(Text::new(a, format!("{} connected · {} selected for the next ACP or Antigravity run",
                self.harness_control.servers.len(), self.harness_control.selected.len())).role(TextRole::Caption)).child(list);
        }
        for &(driver, label) in &[
            ("antigravity", "Launch Antigravity Run"),
            ("codex", "Launch Codex Run"),
            ("claude", "Launch Claude Code Run"),
            ("acp", "Launch ACP Run"),
        ] {
            let d = dir.clone();
            let drv = driver.to_owned();
            launch_btns = launch_btns.child(
                Button::new(a, SharedString::from(format!("hrn-launch-{driver}")), label)
                    .variant(ButtonVariant::Secondary)
                    .size(ControlSize::Sm)
                    .on_click(cx.listener(move |app, _, window, cx| {
                        let client = app.client.clone();
                        let model_override =
                            app.harness_model_input.read(cx).value().trim().to_owned();
                        let mut payload = json!({
                            "driver": drv,
                            "directory": d,
                            "permissionMode": app.harness_perm_mode,
                        });
                        if !model_override.is_empty()
                            && let Some(obj) = payload.as_object_mut()
                        {
                            obj.insert("model".into(), json!(model_override));
                        }
                        if matches!(driver, "acp" | "antigravity") && app.harness_control.workspace == d {
                            payload["mcpServers"] = json!(&app.harness_control.selected);
                        }
                        let d = d.clone();
                        let task = app.runtime.spawn(async move { client.open_harness_run(payload).await });
                        app.status_banner = Some(format!("Starting {driver} in {}", directory_basename(&d)));
                        cx.spawn_in(window, async move |owner, cx| {
                            let result = task.await;
                            let _ = owner.update_in(cx, |app, w, cx| {
                                match result {
                                    Ok(Ok(run)) => {
                                        app.status_banner = None;
                                        if matches!(driver, "acp" | "antigravity") && app.harness_control.workspace == d {
                                            app.harness_control.selected.clear();
                                        }
                                        if let Some(id) = run["id"].as_str() {
                                            app.inspect_harness_run_action(id.to_owned(), w, cx);
                                        }
                                    }
                                    Ok(Err(e)) => app.status_banner = Some(e.to_string()),
                                    Err(e) => app.status_banner = Some(e.to_string()),
                                }
                                app.load_agents_view_data(crate::state::AgentsView::Harness, w, cx);
                                cx.notify();
                            });
                        }).detach();
                    })),
            );
        }

        Card::new(a)
            .child(Heading::new(a, "Start External Harness Session").level(4))
            .child(
                Text::new(a, format!("Target workspace: {safe_dir}"))
                    .role(TextRole::Caption)
                    .muted(true),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(s.gap_sm())
                    .child(div().flex_1().min_w(px(220.)).child(a.field(
                        "hrn-model-override",
                        &self.harness_model_input,
                        "Optional model override",
                    )))
                    .child({
                        let label = match self.harness_perm_mode {
                            "bypassPermissions" => "Permissions: Bypass",
                            "plan" => "Permissions: Plan",
                            _ => "Permissions: Ask",
                        };
                        let weak_hrn = cx.entity().downgrade();
                        crate::settings::settings_select(
                            a,
                            "hrn-perm-mode",
                            label,
                            vec![
                                ("default".into(), "Ask".into()),
                                ("bypassPermissions".into(), "Bypass".into()),
                                ("plan".into(), "Plan".into()),
                            ],
                            move |val, _, cx| {
                                let _ = weak_hrn.update(cx, |app, cx| {
                                    app.harness_perm_mode = match val.as_str() {
                                        "bypassPermissions" => "bypassPermissions",
                                        "plan" => "plan",
                                        _ => "default",
                                    };
                                    cx.notify();
                                });
                            },
                        )
                    }),
            )
            .child(servers)
            .child(launch_btns)
            .into_any_element()
    }

    // ---------- Wave 5: Native WSL / SSH / Updater OS Diagnostics ----------
    pub fn render_wsl_native_card(&self, a: &Appearance, cx: &mut Context<Self>) -> AnyElement {
        let s = a.spatial();
        let safe_distros: Vec<String> = self
            .wsl_distros
            .iter()
            .map(|d| redact_diagnostic_text(d))
            .collect();
        let ssh_target_cmd = if let Some(first) = self.ssh_targets.first() {
            build_ssh_bridge_preview(&first.host, &first.user, &first.port.to_string())
        } else {
            build_ssh_bridge_preview("remote-host", "redcode", "22")
        };
        let ssh_copy = ssh_target_cmd.clone();

        let props = PropertyPanel::new(a)
            .title("WSL2 Integration (Windows)")
            .property("OS", std::env::consts::OS)
            .property(
                "Detected Distros",
                if safe_distros.is_empty() {
                    "Click Probe WSL2 to scan installed distributions".into()
                } else {
                    safe_distros.join(", ")
                },
            );

        let mut distro_actions = div().flex().flex_wrap().gap(px(4.));
        for (di, dist) in safe_distros.iter().enumerate() {
            let d_launch = dist.clone();
            distro_actions = distro_actions.child(
                Button::new(
                    a,
                    SharedString::from(format!("wsl-launch-{di}")),
                    format!("Launch {dist}"),
                )
                .variant(ButtonVariant::Secondary)
                .size(ControlSize::Sm)
                .on_click(cx.listener(move |app, _, _, cx| {
                    #[cfg(target_os = "windows")]
                    let _ = std::process::Command::new("cmd")
                        .args(["/C", "start", "wsl", "-d", &d_launch])
                        .spawn();
                    app.status_banner = Some(format!("Launched WSL distro `{d_launch}`."));
                    cx.notify();
                })),
            );
        }

        Card::new(a)
            .child(props)
            .when(!safe_distros.is_empty(), |c| c.child(distro_actions))
            .child(Eyebrow::new(a, "Shell-Free SSH Target Format"))
            .child(CodeBlock::new(a, "wsl-ssh-target-preview", ssh_target_cmd))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap(s.gap_sm())
                    .child(
                        Button::new(a, "btn-probe-wsl", "Probe WSL2 Distros")
                            .variant(ButtonVariant::Primary)
                            .size(ControlSize::Sm)
                            .on_click(cx.listener(|app, _, window, cx| {
                                let task = app.runtime.spawn(async move {
                                    #[cfg(target_os = "windows")]
                                    {
                                        let out = std::process::Command::new("wsl")
                                            .args(["--list", "--quiet"])
                                            .output();
                                        if let Ok(o) = out {
                                            // WSL outputs UTF-16LE on Windows; filter ASCII/UTF-8 clean lines
                                            let raw: String = o
                                                .stdout
                                                .iter()
                                                .copied()
                                                .filter(|&b| b != 0)
                                                .map(|b| b as char)
                                                .collect();
                                            return raw
                                                .lines()
                                                .map(str::trim)
                                                .filter(|l| !l.is_empty())
                                                .map(str::to_owned)
                                                .collect::<Vec<_>>();
                                        }
                                    }
                                    Vec::new()
                                });
                                cx.spawn_in(window, async move |owner, cx| {
                                    if let Ok(distros) = task.await {
                                        let _ = owner.update_in(cx, |app, _, cx| {
                                            app.wsl_distros = distros;
                                            app.status_banner = Some(format!(
                                                "Detected {} WSL distro(s).",
                                                app.wsl_distros.len()
                                            ));
                                            cx.notify();
                                        });
                                    }
                                })
                                .detach();
                            })),
                    )
                    .child(
                        Button::new(a, "btn-copy-ssh-target", "Copy SSH Target")
                            .variant(ButtonVariant::Secondary)
                            .size(ControlSize::Sm)
                            .on_click(cx.listener(move |app, _, _, cx| {
                                app.copy_text(ssh_copy.clone(), "SSH target command", cx);
                            })),
                    ),
            )
            .into_any_element()
    }

    // ---------- Milestone 4: Rich Canvas Panels & WebView2 Strategy Card ----------
    pub fn render_gui_extensions_webview_card(
        &self,
        a: &Appearance,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let s = a.spatial();
        let endpoint_url = self.client.endpoint().url.clone();
        let safe_endpoint = redact_url(&endpoint_url);
        let web_url_open = endpoint_url;

        let rich_panels: &[(InspectorTab, &str, &str, &str)] = &[
            (
                InspectorTab::Browser,
                "Browser",
                "Native GPUI automation status, sessions & CDP diagnostics · OS browser handoff for live DOM viewport.",
                "Native + Browser",
            ),
            (
                InspectorTab::Design,
                "Design",
                "Native GPUI design sessions, revisions & approve/reopen controls · OS browser handoff for canvas preview.",
                "Native + Browser",
            ),
            (
                InspectorTab::Creator,
                "Creator",
                "Native GPUI component controls, plugin candidates & toggles · full visual editor in daemon web surface.",
                "Native + Browser",
            ),
            (
                InspectorTab::Office,
                "Office",
                "Native GPUI document metadata preview & native OS launcher handoff for DOCX, XLSX, and PPTX files.",
                "Native + OS Launch",
            ),
        ];

        let mut card = Card::new(a)
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .justify_between()
                    .gap(s.gap_sm())
                    .child(Heading::new(a, "Rich Canvas Panels & WebView2 Strategy").level(4))
                    .child(
                        StatusIndicator::new(
                            a,
                            "External browser handoff active · Embedded WebView2 host optional",
                        )
                        .tone(Tone::Info),
                    ),
            )
            .child(
                Text::new(
                    a,
                    "HTML and canvas-heavy extensions provide native GPUI inspection and control panels with one-click handoff to the daemon web surface.",
                )
                .role(TextRole::Caption)
                .muted(true),
            )
            .child(
                PropertyPanel::new(a)
                    .title("Web Surface Host Status")
                    .property(
                        "WebView2 Strategy",
                        "External browser handoff active · Embedded WebView2 host optional",
                    )
                    .property(
                        "Daemon Web Surface",
                        if safe_endpoint.is_empty() {
                            "No daemon endpoint configured".into()
                        } else {
                            safe_endpoint
                        },
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap(s.gap_sm())
                    .child(
                        Button::new(a, "btn-webview-open-daemon", "Open Daemon Web Surface")
                            .variant(ButtonVariant::Primary)
                            .size(ControlSize::Sm)
                            .disabled(web_url_open.is_empty())
                            .on_click(move |_, _, cx| {
                                cx.open_url(&web_url_open);
                            }),
                    ),
            );

        for &(tab, label, coverage, mode_badge) in rich_panels {
            card = card.child(
                SettingsRow::new(a, label)
                    .description(coverage)
                    .control(
                        div()
                            .flex()
                            .items_center()
                            .gap(s.gap_sm())
                            .child(
                                Badge::new(
                                    a,
                                    SharedString::from(format!("webview-mode-{}", tab.id())),
                                    mode_badge,
                                )
                                .tone(Tone::Success),
                            )
                            .child(
                                Button::new(
                                    a,
                                    SharedString::from(format!("webview-open-{}", tab.id())),
                                    format!("Open {label}"),
                                )
                                .variant(ButtonVariant::Secondary)
                                .size(ControlSize::Sm)
                                .on_click(cx.listener(move |app, _, window, cx| {
                                    app.page = Page::Threads;
                                    app.open_inspector_ext(tab, window, cx);
                                })),
                            ),
                    ),
            );
        }

        card.into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn redacts_agent_tool_probe_and_reporting_webhook_secrets() {
        let payload = json!({
            "webhookUrl": "https://hooks.example.com/events?api_key=super_secret_webhook_key",
            "authorization": "Bearer eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiIxMjM0NTY3ODkwIn0.signature_token_xyz",
            "webhookSecret": "whsec_live_1234567890abcdef",
            "tool": "browser-control",
            "ok": true
        });
        let (pretty, had_secret) = redact_json_preview(&payload, 4096);
        assert!(had_secret);
        assert!(!pretty.contains("super_secret_webhook_key"));
        assert!(!pretty.contains("whsec_live_1234567890abcdef"));
        assert!(!pretty.contains("signature_token_xyz"));
        assert!(pretty.contains("\"tool\": \"browser-control\""));
    }

    #[::core::prelude::v1::test]
    fn resolves_provider_accounts_active_first_ignoring_env_connections() {
        let integrations = json!({
            "data": [{
                "id": "openai",
                "name": "OpenAI",
                "methods": ["oauth", "key"],
                "connections": [
                    { "type": "env", "name": "OPENAI_API_KEY" },
                    { "type": "credential", "id": "cred_1", "label": "Work", "method": "oauth" },
                    { "type": "credential", "id": "cred_2", "label": "Personal", "method": "key" }
                ]
            }]
        });
        let rows = resolve_provider_account_rows(Some(&integrations), &[]);
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].id, "cred_1");
        assert!(rows[0].active);
        assert_eq!(rows[1].id, "cred_2");
        assert!(!rows[1].active);
    }

    #[::core::prelude::v1::test]
    fn builds_shell_free_ssh_bridge_preview() {
        let cmd = build_ssh_bridge_preview("remote-host", "redcode", "22");
        assert_eq!(cmd, "ssh -l 'redcode' -p '22' remote-host");
    }

    #[::core::prelude::v1::test]
    fn reasoning_choices_cover_all_four_s1s2_modes() {
        let modes: Vec<&str> = REASONING_CHOICES
            .iter()
            .copied()
            .map(|choice| ReasoningMode::from_choice(choice).api_value())
            .collect();
        assert_eq!(modes, vec!["default", "single", "observe", "dual"]);
        assert_eq!(
            reasoning_choice_key(REASONING_CHOICES[3]),
            "composer.reasoning.option.dual"
        );
    }

    #[::core::prelude::v1::test]
    fn resolves_pairing_qr_payload_priority_order() {
        let routes = vec![PairingRoute {
            url: "http://192.168.1.10:35555".to_owned(),
            kind: RouteKind::Local,
        }];

        let (paired, _) = resolve_pairing_qr_target(
            Some("ABCD-1234"),
            Some("https://demo.opentunnel.xyz/"),
            &routes,
            "http://127.0.0.1:35555",
        )
        .expect("pairing link with tunnel");
        assert_eq!(paired, "https://demo.opentunnel.xyz/auth/connect/ABCD-1234");

        let (tunnel_only, _) = resolve_pairing_qr_target(
            None,
            Some("https://demo.opentunnel.xyz"),
            &routes,
            "http://127.0.0.1:35555",
        )
        .expect("tunnel preview");
        assert_eq!(tunnel_only, "https://demo.opentunnel.xyz");

        let (fallback, _) =
            resolve_pairing_qr_target(None, None, &[], "http://127.0.0.1:35555")
                .expect("endpoint preview");
        assert_eq!(fallback, "http://127.0.0.1:35555");
    }

    #[::core::prelude::v1::test]
    fn extracts_auth_attempt_id_from_top_level_and_nested_data() {
        assert_eq!(
            extract_auth_attempt_id(&json!({ "attemptID": "att_1" })).as_deref(),
            Some("att_1")
        );
        assert_eq!(
            extract_auth_attempt_id(&json!({ "attemptId": "att_2" })).as_deref(),
            Some("att_2")
        );
        assert_eq!(
            extract_auth_attempt_id(&json!({ "id": "att_3" })).as_deref(),
            Some("att_3")
        );
        assert_eq!(
            extract_auth_attempt_id(&json!({ "attemptID": "", "data": { "attemptId": "att_4" } }))
                .as_deref(),
            Some("att_4")
        );
        assert_eq!(
            extract_auth_attempt_id(&json!({ "data": { "id": "att_5" } })).as_deref(),
            Some("att_5")
        );
        assert_eq!(extract_auth_attempt_id(&json!({ "status": "pending" })), None);
    }

    #[::core::prelude::v1::test]
    fn classifies_auth_status_terminal_and_success_states() {
        assert_eq!(extract_auth_status(&json!({})), "pending");
        assert_eq!(
            extract_auth_status(&json!({ "state": "Running" })),
            "running"
        );
        assert_eq!(
            extract_auth_status(&json!({ "data": { "status": "COMPLETED" } })),
            "completed"
        );

        for ok in ["completed", "complete", "succeeded", "success", "connected"] {
            assert!(is_terminal_auth_status(ok), "expected terminal: {ok}");
            assert!(is_success_auth_status(ok), "expected success: {ok}");
        }
        for bad in ["failed", "error", "cancelled", "canceled", "expired"] {
            assert!(is_terminal_auth_status(bad), "expected terminal: {bad}");
            assert!(!is_success_auth_status(bad), "expected non-success: {bad}");
        }
        assert!(!is_terminal_auth_status("pending"));
        assert!(!is_success_auth_status("pending"));
    }

    #[::core::prelude::v1::test]
    fn extracts_and_redacts_auth_output_fields() {
        let cli_payload = json!({
            "stdout": "Authenticated as user@example.com",
            "stderr": "Authorization: Bearer eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiIxMjM0NTY3ODkwIn0.secret_sig_part"
        });
        let redacted = extract_auth_output(&cli_payload).expect("cli output");
        assert!(redacted.contains("Authenticated as user@example.com"));
        assert!(!redacted.contains("secret_sig_part"));

        let nested = json!({
            "data": {
                "error": "Failed at https://user:topsecret@auth.example.com/callback"
            }
        });
        let err_out = extract_auth_output(&nested).expect("nested error");
        assert!(!err_out.contains("topsecret"));
        assert_eq!(extract_auth_output(&json!({ "status": "pending" })), None);
    }

    #[::core::prelude::v1::test]
    fn detects_when_oauth_attempt_needs_manual_code() {
        assert!(auth_needs_manual_code(&json!({ "method": "pkce" })));
        assert!(auth_needs_manual_code(&json!({ "data": { "mode": "code" } })));
        assert!(auth_needs_manual_code(&json!({ "kind": "manual" })));
        assert!(auth_needs_manual_code(&json!({ "needsCode": true })));
        assert!(auth_needs_manual_code(
            &json!({ "data": { "codeRequired": true } })
        ));
        assert!(auth_needs_manual_code(&json!({
            "authorizationUrl": "https://auth.example.com/authorize",
            "status": "pending"
        })));
        assert!(!auth_needs_manual_code(&json!({
            "authorizationUrl": "https://auth.example.com/authorize",
            "status": "completed"
        })));
        assert!(!auth_needs_manual_code(&json!({ "status": "running" })));
    }
}
