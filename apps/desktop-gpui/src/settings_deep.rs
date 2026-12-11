//! Waves 4 & 5 — Deep Settings, 5-Flow Provider Auth + Multi-Account, S1/S2 Dual-Reasoning Config,
//! HTTPS Remote Access Tunnel (`opentunnel.xyz`), Project Settings, Agent Tools Install/Probe,
//! Agents Hub Worktree Integration + Harness Run Launcher, and Native WSL/SSH/Updater Bridges.

use crate::app::RedcodeDesktop;
use crate::composer::ReasoningMode;
use crate::icons::RcIcon;
use crate::state::{ConnectionState, directory_basename};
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
    base::{Badge, Button, ButtonVariant, Card, CodeBlock, Eyebrow, Heading, Switch, Text, Tone},
    gpui::{prelude::FluentBuilder as _, *},
};
use serde_json::{Value, json};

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
            .child(oauth_btns)
            .child(cli_btns);

        if let Some(ref attempt) = self.active_auth_attempt {
            let (pretty, had_secret) = redact_json_preview(attempt, 1500);
            let auth_url = attempt
                .get("url")
                .or_else(|| attempt.get("authorizationUrl"))
                .or_else(|| attempt.get("data").and_then(|d| d.get("url")))
                .and_then(Value::as_str)
                .map(str::to_owned);
            let user_code = attempt
                .get("userCode")
                .or_else(|| attempt.get("code"))
                .or_else(|| attempt.get("data").and_then(|d| d.get("userCode")))
                .and_then(Value::as_str)
                .map(str::to_owned);

            card = card
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.))
                        .child(Eyebrow::new(a, "Active Auth Attempt"))
                        .when(had_secret, |row| {
                            row.child(
                                Badge::new(a, "auth-attempt-redacted", "Secrets redacted")
                                    .tone(Tone::Warning),
                            )
                        }),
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
                .child(CodeBlock::new(a, "auth-attempt-json", pretty));
        }

        // Multi-Account Credential Management via `redcode_app::settings::providers::accounts`
        let account_rows =
            resolve_provider_account_rows(self.integrations.as_ref(), &self.credentials);
        let mut creds_card = Card::new(a).child(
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
        );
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
                let is_active = row.active;
                creds_card = creds_card.child(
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
                                .child(
                                    Text::new(
                                        a,
                                        format!(
                                            "{} ({} · {})",
                                            row.label, row.provider, row.method
                                        ),
                                    )
                                    .role(TextRole::Caption),
                                )
                                .when(is_active, |r| {
                                    r.child(
                                        Badge::new(
                                            a,
                                            SharedString::from(format!("cred-act-b-{idx}")),
                                            "Active",
                                        )
                                        .tone(Tone::Success),
                                    )
                                }),
                        )
                        .child(
                            div()
                                .flex()
                                .gap(px(4.))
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
        let client = self.client.clone();
        let generation = self.generation;
        let task = self
            .runtime
            .spawn(async move { client.oauth_connect(&integration_id, json!({})).await });
        cx.spawn_in(window, async move |owner, cx| {
            let res = task.await;
            let _ = owner.update_in(cx, |app, _, cx| {
                if app.generation != generation {
                    return;
                }
                match res {
                    Ok(Ok(val)) => {
                        if let Some(url) = val
                            .get("url")
                            .or_else(|| val.get("data").and_then(|d| d.get("url")))
                            .and_then(Value::as_str)
                        {
                            cx.open_url(url);
                        }
                        app.active_auth_attempt = Some(val);
                        app.status_banner = Some("Started OAuth / Device flow.".into());
                    }
                    Ok(Err(e)) => {
                        app.status_banner =
                            Some(format!("OAuth failed: {}", redact_diagnostic_text(&e.to_string())));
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
        let client = self.client.clone();
        let generation = self.generation;
        let task = self
            .runtime
            .spawn(async move { client.command_auth_connect(&integration_id, json!({})).await });
        cx.spawn_in(window, async move |owner, cx| {
            let res = task.await;
            let _ = owner.update_in(cx, |app, _, cx| {
                if app.generation != generation {
                    return;
                }
                match res {
                    Ok(Ok(val)) => {
                        app.active_auth_attempt = Some(val);
                        app.status_banner = Some("Started CLI login flow.".into());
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
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(px(4.))
                    .children(REASONING_CHOICES.iter().copied().map(|choice| {
                        let mode = ReasoningMode::from_choice(choice);
                        let active = self.reasoning_mode == mode;
                        Button::new(
                            a,
                            SharedString::from(format!("set-s1s2-{}", mode.api_value())),
                            mode.menu_label(),
                        )
                        .variant(if active {
                            ButtonVariant::Primary
                        } else {
                            ButtonVariant::Secondary
                        })
                        .size(ControlSize::Sm)
                        .on_click(cx.listener(move |app, _, window, cx| {
                            app.set_reasoning_mode(mode, window, cx);
                        }))
                    })),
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
                        Button::new(a, "btn-s1s2-inspect", "Open Evaluations Log")
                            .variant(ButtonVariant::Secondary)
                            .size(ControlSize::Sm)
                            .on_click(cx.listener(|app, _, window, cx| {
                                app.open_intelligence_dialog(window, cx);
                            })),
                    ),
            )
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
        for &(driver, label) in &[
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
                        let payload = json!({
                            "driver": drv,
                            "directory": d,
                        });
                        app.runtime.spawn(async move {
                            let _ = client.open_harness_run(payload).await;
                        });
                        app.status_banner = Some(format!(
                            "Starting external {driver} run in {}",
                            directory_basename(&d)
                        ));
                        app.load_agents_view_data(crate::state::AgentsView::Harness, window, cx);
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
        let ssh_target_cmd = build_ssh_bridge_preview("remote-host", "redcode", "22");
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

        Card::new(a)
            .child(props)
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
}
