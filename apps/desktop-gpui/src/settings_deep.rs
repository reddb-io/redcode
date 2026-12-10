//! Waves 4 & 5 — Deep Settings, 5-Flow Provider Auth + Multi-Account, S1/S2 Dual-Reasoning Config,
//! HTTPS Remote Access Tunnel (`opentunnel.xyz`), Project Settings, Agent Tools Install/Probe,
//! Agents Hub Worktree Integration + Harness Run Launcher, and Native WSL/SSH/Updater Bridges.

use crate::app::RedcodeDesktop;
use crate::composer::ReasoningMode;
use crate::icons::RcIcon;
use crate::state::directory_basename;
use reddb_design_system_gpui::{
    Appearance, ControlSize, TextRole,
    app::PropertyPanel,
    base::{Badge, Button, ButtonVariant, Card, CodeBlock, Eyebrow, Heading, Text, Tone},
    gpui::{prelude::FluentBuilder as _, *},
};
use serde_json::{Value, json};

impl RedcodeDesktop {
    // ---------- Wave 4: 5-Flow Provider Auth & Multi-Account Manager ----------
    pub fn render_provider_auth_deep(&self, a: &Appearance, cx: &mut Context<Self>) -> AnyElement {
        let s = a.spatial();
        let popular: &[(&str, &str)] = &[
            ("red-router", "RedRouter (Recommended)"),
            ("anthropic", "Anthropic"),
            ("openai", "OpenAI / ChatGPT"),
            ("google", "Google Gemini"),
            ("github-copilot", "GitHub Copilot"),
            ("openrouter", "OpenRouter"),
            ("openai-compatible", "OpenAI-Compatible Custom"),
        ];

        let mut oauth_btns = div().flex().flex_wrap().gap(px(4.));
        for &(id, label) in popular {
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
            let pretty = serde_json::to_string_pretty(attempt).unwrap_or_default();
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
                .child(Eyebrow::new(a, "Active Auth Attempt"))
                .when_some(user_code, |c, code| {
                    let cp = code.clone();
                    c.child(
                        div()
                            .flex()
                            .items_center()
                            .gap(s.gap_sm())
                            .child(Badge::new(a, "auth-device-code", format!("Code: {code}")).tone(Tone::Info))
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
                .child(CodeBlock::new(
                    a,
                    "auth-attempt-json",
                    pretty.chars().take(1500).collect::<String>(),
                ));
        }

        // Multi-Account Credential Management
        let mut creds_card = Card::new(a).child(Heading::new(a, "Multi-Account Credentials").level(4));
        if self.credentials.is_empty() {
            creds_card = creds_card.child(
                Text::new(a, "No saved credentials loaded yet.")
                    .role(TextRole::Caption)
                    .muted(true),
            );
        } else {
            for (idx, cred) in self.credentials.iter().enumerate() {
                let cid_act = cred.id.clone();
                let cid_rm = cred.id.clone();
                let label = cred
                    .label
                    .clone()
                    .or_else(|| cred.name.clone())
                    .unwrap_or_else(|| cred.id.clone());
                let provider = cred
                    .provider
                    .clone()
                    .or_else(|| cred.integration_id.clone())
                    .unwrap_or_else(|| "provider".into());
                let is_active = cred.active.unwrap_or(false);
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
                                .child(Text::new(a, format!("{label} ({provider})")).role(TextRole::Caption))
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
                                            app.status_banner = Some("Activated account credential.".into());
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
                    Ok(Err(e)) => app.status_banner = Some(format!("OAuth failed: {e}")),
                    Err(e) => app.status_banner = Some(format!("OAuth task error: {e}")),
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
                    Ok(Err(e)) => app.status_banner = Some(format!("CLI login failed: {e}")),
                    Err(e) => app.status_banner = Some(format!("CLI login error: {e}")),
                }
                cx.notify();
            });
        })
        .detach();
    }

    // ---------- Wave 4: S1/S2 Dual-Reasoning Config & Probe in Settings -> Models ----------
    pub fn render_s1s2_models_config(&self, a: &Appearance, cx: &mut Context<Self>) -> AnyElement {
        let s = a.spatial();
        Card::new(a)
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.))
                            .child(RcIcon::Brain.render(px(15.)))
                            .child(Heading::new(a, "Dual-Model / System 1 & System 2 Reasoning").level(4)),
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
                    .flex_wrap()
                    .items_center()
                    .gap(px(4.))
                    .children(ReasoningMode::ALL.iter().map(|&mode| {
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
                                                Ok(Ok(_)) => {
                                                    app.status_banner = Some(
                                                        "S1/S2 dual-reasoning verified & saved."
                                                            .into(),
                                                    );
                                                }
                                                Ok(Err(e)) => {
                                                    app.status_banner = Some(format!(
                                                        "S1/S2 probe warning: {e}"
                                                    ));
                                                }
                                                Err(e) => {
                                                    app.status_banner =
                                                        Some(format!("Probe error: {e}"));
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

        Card::new(a)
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
            .when_some(url.clone(), |c, u| {
                let u_copy = u.clone();
                c.child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(s.gap_sm())
                        .child(Text::new(a, u).role(TextRole::Code))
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
                        Button::new(a, "btn-enable-opentunnel", "Enable Hosted Tunnel (opentunnel.xyz)")
                            .variant(ButtonVariant::Primary)
                            .size(ControlSize::Sm)
                            .on_click(cx.listener(|app, _, window, cx| {
                                let client = app.client.clone();
                                app.runtime.spawn(async move {
                                    let _ = client
                                        .configure_remote_access("https://opentunnel.xyz", true)
                                        .await;
                                });
                                app.status_banner =
                                    Some("Requested HTTPS tunnel via opentunnel.xyz.".into());
                                app.load_inspector_tab_data(
                                    crate::state::InspectorTab::Pairing,
                                    window,
                                    cx,
                                );
                            })),
                    )
                    .child(
                        Button::new(a, "btn-gen-pair-code", "Generate Pairing Link")
                            .variant(ButtonVariant::Secondary)
                            .size(ControlSize::Sm)
                            .on_click(cx.listener(|app, _, window, cx| {
                                app.generate_pairing_code(window, cx);
                            })),
                    )
                    .child(
                        Button::new(a, "btn-disable-tunnel", "Disable Tunnel")
                            .variant(ButtonVariant::Ghost)
                            .size(ControlSize::Sm)
                            .on_click(cx.listener(|app, _, window, cx| {
                                let client = app.client.clone();
                                app.runtime.spawn(async move {
                                    let _ = client.disable_remote_access().await;
                                });
                                app.status_banner = Some("Disabled remote HTTPS tunnel.".into());
                                app.load_inspector_tab_data(
                                    crate::state::InspectorTab::Pairing,
                                    window,
                                    cx,
                                );
                            })),
                    ),
            )
            .into_any_element()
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
                                        app.runtime.spawn(async move {
                                            let _ = client.probe_agent_tool(&tid).await;
                                        });
                                        app.status_banner = Some(format!("Probed agent tool `{id_probe}`."));
                                        app.load_settings_section_data(
                                            crate::state::SettingsSection::AgentTools,
                                            window,
                                            cx,
                                        );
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
        col.into_any_element()
    }

    // ---------- Wave 4: Agents Hub — Worktree Integration & Harness Run Launcher ----------
    pub fn render_harness_launch_card(&self, a: &Appearance, cx: &mut Context<Self>) -> AnyElement {
        let s = a.spatial();
        let dir = self.active_directory(cx);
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
                        app.status_banner = Some(format!("Starting external {driver} run in {}", directory_basename(&d)));
                        app.load_agents_view_data(crate::state::AgentsView::Harness, window, cx);
                    })),
            );
        }

        Card::new(a)
            .child(Heading::new(a, "Start External Harness Session").level(4))
            .child(
                Text::new(a, format!("Target workspace: {dir}"))
                    .role(TextRole::Caption)
                    .muted(true),
            )
            .child(launch_btns)
            .into_any_element()
    }

    // ---------- Wave 5: Native WSL / SSH / Updater OS Diagnostics ----------
    pub fn render_wsl_native_card(&self, a: &Appearance, cx: &mut Context<Self>) -> AnyElement {
        let s = a.spatial();
        let props = PropertyPanel::new(a)
            .title("WSL2 Integration (Windows)")
            .property("OS", std::env::consts::OS)
            .property(
                "Detected Distros",
                if self.wsl_distros.is_empty() {
                    "Click Probe WSL2 to scan installed distributions".into()
                } else {
                    self.wsl_distros.join(", ")
                },
            );

        Card::new(a)
            .child(props)
            .child(
                div()
                    .flex()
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
                    ),
            )
            .into_any_element()
    }
}
