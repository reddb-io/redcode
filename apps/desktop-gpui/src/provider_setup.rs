//! Provider discovery and activation use integration IDs. Catalog operations use provider IDs.
use crate::{
    app::RedcodeDesktop,
    forms::{FormDraft, field_is_visible},
    settings_deep::{integrations, redact_diagnostic_text as safe},
    state::SettingsSection,
};
use redcode_client::{FormField, FormInfo};
use reddb_design_system_gpui::{
    Appearance, ControlSize, TextRole,
    base::{Button, ButtonVariant, Card, Divider, Heading, Text},
    gpui::{
        component::input::{InputEvent, InputState},
        *,
    },
};
use serde_json::{Value, json};

const PAGE: usize = 24;

#[derive(Default)]
pub(crate) struct ProviderSetup {
    pub page: usize,
    pub revision: u64,
    pub busy: bool,
    pub catalog_notice: Option<(String,String)>,
    pub remove: Option<String>,
    pub auth_revision: u64,
    pub auth_directory: String,
    editor: Option<Editor>,
    remove_config: Option<String>,
}

struct Editor {
    integration: String,
    directory: String,
    method: Value,
    form: FormInfo,
    draft: FormDraft,
    key: Entity<InputState>,
    label: Entity<InputState>,
    _subscriptions: Vec<Subscription>,
}

fn choices(entry: &Value) -> impl Iterator<Item = &Value> {
    entry["methods"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|m| match m["type"].as_str() {
            Some("key") => true,
            Some("external" | "oauth" | "command") => {
                m["id"].as_str().is_some_and(|id| !id.is_empty())
            }
            _ => false,
        })
}

fn directory<'a>(data: Option<&'a Value>, query: &str) -> Vec<&'a Value> {
    let q = query.trim().to_lowercase();
    let mut rows: Vec<_> = integrations(data)
        .iter()
        .filter(|entry| {
            if entry["metadata"]["source"] == "mcp" || entry["id"].as_str().is_none() {
                return false;
            }
            let accounts = entry["connections"]
                .as_array()
                .map(Vec::as_slice)
                .unwrap_or_default();
            if choices(entry).next().is_none() && accounts.is_empty() {
                return false;
            }
            [&entry["id"], &entry["name"]]
                .into_iter()
                .chain(accounts.iter().map(|a| &a["label"]))
                .chain(choices(entry).map(|m| &m["label"]))
                .any(|v| v.as_str().is_some_and(|s| s.to_lowercase().contains(&q)))
        })
        .collect();
    rows.sort_by_key(|entry| {
        (
            !entry["connections"]
                .as_array()
                .is_some_and(|c| !c.is_empty()),
            redcode_app::util::integration_order::provider_rank(
                entry["id"].as_str().unwrap_or_default(),
            ),
            entry["name"].as_str().unwrap_or_default().to_lowercase(),
        )
    });
    rows
}

impl RedcodeDesktop {
    fn edit_provider(
        &mut self,
        id: String,
        method: Value,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.provider_setup.busy {
            return;
        }
        self.provider_setup.editor = None;
        self.provider_setup.remove_config = None;
        let fields = method
            .get("form")
            .filter(|v| !v.is_null())
            .cloned()
            .unwrap_or_else(|| json!([]));
        let Ok(fields) = serde_json::from_value(fields) else {
            self.status_banner = Some("The server returned an unsupported provider form.".into());
            cx.notify();
            return;
        };
        let form = FormInfo {
            id: id.clone(),
            session_id: String::new(),
            title: method["label"].as_str().unwrap_or("API key").into(),
            metadata: Default::default(),
            fields,
        };
        let draft = FormDraft::new(&form, window, cx);
        let mut subscriptions = vec![];
        for (key, input) in &draft.inputs {
            let secret = ["secret", "token", "password", "headers", "apikey"]
                .iter()
                .any(|part| key.to_lowercase().contains(part))
                || method["form"].as_array().into_iter().flatten().any(|v| {
                    v["key"] == *key && (v["secret"] == true || v["format"] == "password")
                });
            if secret {
                input.update(cx, |st, cx| st.set_masked(true, window, cx));
            }
            subscriptions.push(cx.subscribe_in(
                input,
                window,
                |_, _, event: &InputEvent, _, cx| {
                    if matches!(event, InputEvent::Change) {
                        cx.notify()
                    }
                },
            ));
        }
        let key = cx.new(|cx| {
            InputState::new(window, cx)
                .masked(true)
                .placeholder("API key")
        });
        let label = cx.new(|cx| InputState::new(window, cx).placeholder("Account name (optional)"));
        self.provider_setup.editor = Some(Editor {
            integration: id,
            directory: self.active_directory(cx),
            method,
            form,
            draft,
            key,
            label,
            _subscriptions: subscriptions,
        });
        cx.notify();
    }

    fn submit_provider(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.provider_setup.busy {
            return;
        }
        let Some(editor) = &self.provider_setup.editor else {
            return;
        };
        let id = editor.integration.clone();
        let dir = editor.directory.clone();
        let current = integrations(self.integrations.as_ref())
            .iter()
            .find(|i| i["id"] == id);
        if dir != self.active_directory(cx)
            || !current.is_some_and(|i| choices(i).any(|m| m == &editor.method))
        {
            self.provider_setup.editor = None;
            self.status_banner =
                Some("Provider settings changed. Choose the connection again.".into());
            cx.notify();
            return;
        }
        let answer = match editor.draft.build_answer(&editor.form, cx) {
            Ok(v) => v,
            Err(err) => {
                self.status_banner = Some(err);
                cx.notify();
                return;
            }
        };
        let mut payload = json!({});
        let key = editor.method["type"] == "key";
        if key {
            let value = editor.key.read(cx).value().trim().to_owned();
            if value.is_empty() {
                self.status_banner = Some("Enter an API key.".into());
                cx.notify();
                return;
            }
            payload["key"] = json!(value);
            let label = editor.label.read(cx).value().trim().to_owned();
            if !label.is_empty() {
                payload["label"] = json!(label)
            }
        } else {
            payload["methodID"] = editor.method["id"].clone();
        }
        let command = editor.method["type"] == "command";
        if !command && !answer.is_empty() {
            payload["answer"] = json!(answer)
        }
        if command || editor.method["type"] == "oauth" {
            self.provider_setup.editor = None;
            self.start_provider_auth(id, payload, command, window, cx);
            return;
        }
        editor
            .key
            .update(cx, |state, cx| state.set_value("", window, cx));
        let client = self.client.for_provider_directory(&dir);
        self.provider_setup.busy = true;
        self.status_banner = Some("Connecting provider…".into());
        let generation = self.generation;
        let task = self.runtime.spawn(async move {
            if key {
                client.connect_key_with_answers(&id, payload).await
            } else {
                client.connect_integration_external(&id, payload).await
            }
        });
        cx.spawn_in(window, async move |owner, cx| {
            let result = task.await;
            let _ = owner.update_in(cx, |app, window, cx| {
                if app.generation != generation {
                    return;
                }
                app.provider_setup.busy = false;
                app.status_banner = Some(match result {
                    Ok(Ok(_)) => {
                        app.provider_setup.editor = None;
                        app.load_settings_section_data(SettingsSection::Providers, window, cx);
                        "Provider connected.".into()
                    }
                    Ok(Err(e)) => safe(&format!("Connection failed: {e}")),
                    Err(_) => "Connection stopped.".into(),
                });
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    pub(crate) fn commit_rename_credential(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(id) = self.renaming_cred_id.clone() else {
            return;
        };
        if self.provider_setup.busy {
            return;
        }
        let label = self.cred_rename_input.read(cx).value().trim().to_owned();
        if label.is_empty() {
            self.status_banner = Some("Enter an account name.".into());
            cx.notify();
            return;
        }
        let generation = self.generation;
        self.provider_setup.busy = true;
        let client = self.client.clone();
        let task = self
            .runtime
            .spawn(async move { client.update_credential(&id, &label).await });
        cx.spawn_in(window, async move |owner, cx| {
            let result = task.await;
            let _ = owner.update_in(cx, |app, w, cx| {
                if app.generation != generation {
                    return;
                }
                app.provider_setup.busy = false;
                app.status_banner = Some(match result {
                    Ok(Ok(_)) => {
                        app.renaming_cred_id = None;
                        app.load_settings_section_data(SettingsSection::Providers, w, cx);
                        "Account renamed.".into()
                    }
                    Ok(Err(e)) => safe(&format!("Rename failed: {e}")),
                    Err(_) => "Rename stopped.".into(),
                });
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn provider_editor(
        &self,
        a: &Appearance,
        editor: &Editor,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let s = a.spatial();
        let mut form = div()
            .flex()
            .flex_col()
            .gap(s.gap_sm())
            .child(Heading::new(a, editor.form.title.clone()).level(4));
        let overrides = editor
            .draft
            .inputs
            .iter()
            .map(|(k, v)| (k.clone(), v.read(cx).value().to_string()))
            .collect();
        for (index, field) in editor.form.fields.iter().enumerate() {
            let info = &editor.method["form"][index];
            if info["hidden"] == true || !field_is_visible(field, &editor.draft.values, &overrides)
            {
                continue;
            }
            let label = field.label().to_owned();
            if let FormField::External { url, .. } = field {
                if url.starts_with("https://") {
                    let link = url.clone();
                    form = form.child(
                        Button::new(a, SharedString::from(format!("setup-link-{index}")), label)
                            .variant(ButtonVariant::Secondary)
                            .on_click(cx.listener(move |_, _, _, cx| cx.open_url(&link))),
                    );
                }
                continue;
            }
            let Some(key) = field.key() else { continue };
            form = form.child(Text::new(a, label.clone()));
            if let Some(description) = info["description"].as_str() {
                form = form.child(
                    Text::new(a, description.to_owned())
                        .muted(true)
                        .role(TextRole::Caption),
                );
            }
            if let FormField::Boolean { .. } = field {
                let enabled = editor.draft.values.bools.get(key) == Some(&true);
                let k = key.to_owned();
                form = form.child(
                    Button::new(
                        a,
                        SharedString::from(format!("setup-toggle-{index}")),
                        if enabled { "Yes" } else { "No" },
                    )
                    .size(ControlSize::Sm)
                    .variant(if enabled {
                        ButtonVariant::Primary
                    } else {
                        ButtonVariant::Secondary
                    })
                    .on_click(cx.listener(move |app, _, _, cx| {
                        if let Some(e) = &mut app.provider_setup.editor {
                            e.draft.values.bools.insert(k.clone(), !enabled);
                        }
                        cx.notify();
                    })),
                );
            }
            if let FormField::String {
                options: Some(options),
                ..
            }
            | FormField::Multiselect { options, .. } = field
            {
                let multi = matches!(field, FormField::Multiselect { .. });
                let mut buttons = div().flex().flex_wrap().gap(s.gap_sm());
                for (n, option) in options.iter().enumerate() {
                    let value = option.value.clone();
                    let selected = if multi {
                        editor
                            .draft
                            .values
                            .multiselects
                            .get(key)
                            .is_some_and(|set| set.contains(&value))
                    } else {
                        editor.draft.values.strings.get(key) == Some(&value)
                    };
                    let k = key.to_owned();
                    buttons = buttons.child(
                        Button::new(
                            a,
                            SharedString::from(format!("setup-choice-{index}-{n}")),
                            option.label.clone(),
                        )
                        .size(ControlSize::Sm)
                        .variant(if selected {
                            ButtonVariant::Primary
                        } else {
                            ButtonVariant::Secondary
                        })
                        .on_click(cx.listener(move |app, _, w, cx| {
                            let Some(e) = &mut app.provider_setup.editor else {
                                return;
                            };
                            if multi {
                                let set = e.draft.values.multiselects.entry(k.clone()).or_default();
                                if !set.remove(&value) {
                                    set.insert(value.clone());
                                }
                            } else {
                                if let Some(input) = e.draft.inputs.get(&k) {
                                    input.update(cx, |st, cx| st.set_value("", w, cx));
                                }
                                e.draft.values.strings.insert(k.clone(), value.clone());
                            }
                            cx.notify();
                        })),
                    );
                }
                form = form.child(buttons);
            }
            if let Some(input) = editor.draft.inputs.get(key) {
                form = form.child(a.field(
                    SharedString::from(format!("setup-input-{index}")),
                    input,
                    label,
                ));
            }
        }
        if editor.method["type"] == "key" {
            form = form
                .child(a.field("provider-api-key", &editor.key, "API key"))
                .child(a.field("provider-label", &editor.label, "Account name"));
        }
        form.child(
            div()
                .flex()
                .gap(s.gap_sm())
                .child(
                    Button::new(a, "provider-submit", "Connect")
                        .variant(ButtonVariant::Primary)
                        .disabled(self.provider_setup.busy)
                        .on_click(cx.listener(|app, _, w, cx| app.submit_provider(w, cx))),
                )
                .child(
                    Button::new(a, "provider-cancel", "Cancel")
                        .disabled(self.provider_setup.busy)
                        .on_click(cx.listener(|app, _, _, cx| {
                            app.provider_setup.editor = None;
                            cx.notify()
                        })),
                ),
        )
        .into_any_element()
    }

    pub(crate) fn render_provider_directory(
        &self,
        a: &Appearance,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let s = a.spatial();
        let entries = directory(
            self.integrations.as_ref(),
            &self.provider_search.read(cx).value(),
        );
        let page = self
            .provider_setup
            .page
            .min(entries.len().saturating_sub(1) / PAGE);
        let busy = self.provider_setup.busy;
        let mut card = Card::new(a)
            .child(Heading::new(a, "Connect a provider").level(4))
            .child(a.field(
                "provider-search",
                &self.provider_search,
                "Search providers and accounts",
            ))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(s.gap_sm())
                    .child(
                        Button::new(a, "set-prov-ref", "Refresh providers")
                            .size(ControlSize::Sm)
                            .disabled(busy)
                            .on_click(cx.listener(|app, _, w, cx| {
                                app.load_settings_section_data(SettingsSection::Providers, w, cx)
                            })),
                    )
                    .child(
                        Text::new(
                            a,
                            format!(
                                "{} providers · Page {} of {}",
                                entries.len(),
                                page + 1,
                                entries.len().div_ceil(PAGE).max(1)
                            ),
                        )
                        .role(TextRole::Caption),
                    )
                    .child(
                        Button::new(a, "provider-prev", "Previous")
                            .size(ControlSize::Sm)
                            .disabled(page == 0)
                            .on_click(cx.listener(move |app, _, _, cx| {
                                app.provider_setup.page = page.saturating_sub(1);
                                cx.notify()
                            })),
                    )
                    .child(
                        Button::new(a, "provider-next", "Next")
                            .size(ControlSize::Sm)
                            .disabled((page + 1) * PAGE >= entries.len())
                            .on_click(cx.listener(move |app, _, _, cx| {
                                app.provider_setup.page = page + 1;
                                cx.notify()
                            })),
                    ),
            );
        if entries.is_empty() {
            card = card.child(Text::new(
                a,
                if self.integrations.is_some() {
                    "No matching providers."
                } else {
                    "Waiting for the server's provider catalog…"
                },
            ));
        }
        for entry in entries.into_iter().skip(page * PAGE).take(PAGE) {
            let id = entry["id"].as_str().unwrap();
            let name = entry["name"].as_str().unwrap_or(id);
            let connected = entry["connections"]
                .as_array()
                .is_some_and(|c| !c.is_empty());
            let mut actions = div().flex().flex_wrap().items_center().gap(s.gap_sm());
            for (idx, method) in choices(entry).enumerate() {
                let iid = id.to_owned();
                let method = method.clone();
                let label = method["label"].as_str().unwrap_or("API key");
                let title = if connected {
                    format!("Add account · {label}")
                } else {
                    label.to_owned()
                };
                actions = actions.child(
                    Button::new(
                        a,
                        SharedString::from(format!("provider-method-{id}-{idx}")),
                        title,
                    )
                    .size(ControlSize::Sm)
                    .variant(ButtonVariant::Secondary)
                    .disabled(busy)
                    .on_click(cx.listener(move |app, _, w, cx| {
                        app.edit_provider(iid.clone(), method.clone(), w, cx)
                    })),
                );
            }
            if connected {
                let iid = id.to_owned();
                actions = actions.child(
                    Button::new(
                        a,
                        SharedString::from(format!("provider-check-{id}")),
                        "Check active account",
                    )
                    .size(ControlSize::Sm)
                    .disabled(busy)
                    .on_click(cx.listener(move |app, _, w, cx| {
                        app.provider_maintenance_action(iid.clone(), "check", w, cx)
                    })),
                );
            }
            card = card
                .child(Divider::new(
                    a,
                    SharedString::from(format!("provider-rule-{id}")),
                ))
                .child(Text::new(a, format!("{name} · {id}")))
                .child(actions);
            if let Some(e) = &self.provider_setup.editor
                && e.integration == id
            {
                card = card.child(self.provider_editor(a, e, cx));
            }
            if !connected {
                continue;
            }
            for p in self
                .providers
                .iter()
                .filter(|p| p.integration_id.as_deref().unwrap_or(&p.id) == id)
            {
                let pid = p.id.clone();
                let remove = pid.clone();
                let confirmed = self.provider_setup.remove_config.as_ref() == Some(&pid);
                card=card.child(Text::new(a,self.catalog_detail(&pid)).role(TextRole::Caption).muted(true));
                let mut controls = div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(s.gap_sm())
                    .child(
                        Button::new(
                            a,
                            SharedString::from(format!("provider-refresh-{pid}")),
                            format!("Refresh models · {pid}"),
                        )
                        .variant(ButtonVariant::Ghost)
                        .size(ControlSize::Sm)
                        .disabled(busy)
                        .on_click(cx.listener(move |app, _, w, cx| {
                            app.refresh_account_models(pid.clone(),w,cx)
                        })),
                    )
                    .child(
                        Button::new(
                            a,
                            SharedString::from(format!("provider-delete-{remove}")),
                            if confirmed {
                                "Confirm removal"
                            } else {
                                "Remove configuration"
                            },
                        )
                        .variant(ButtonVariant::Ghost)
                        .size(ControlSize::Sm)
                        .disabled(busy)
                        .on_click(cx.listener(move |app, _, w, cx| {
                            if confirmed {
                                app.provider_setup.remove_config = None;
                                app.provider_maintenance_action(remove.clone(), "remove", w, cx);
                            } else {
                                app.provider_setup.remove_config = Some(remove.clone());
                                cx.notify();
                            }
                        })),
                    );
                if confirmed {
                    controls = controls.child(
                        Button::new(a, "cancel-remove-config", "Cancel")
                            .size(ControlSize::Sm)
                            .on_click(cx.listener(|app, _, _, cx| {
                                app.provider_setup.remove_config = None;
                                cx.notify()
                            })),
                    );
                }
                card = card.child(controls);
            }
        }
        card.into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[::core::prelude::v1::test]
    fn discovery_includes_unconfigured_and_saved_providers_without_models() {
        let snapshot = json!({"data":[
            {"id":"compatible","methods":[{"type":"key","label":"Custom endpoint"}]},
            {"id":"orphan","connections":[{"type":"credential","label":"Work"}]},
            {"id":"mcp","metadata":{"source":"mcp"},"methods":[{"type":"key"}]},
            {"id":"env","methods":[{"type":"env"}]}
        ]});
        assert_eq!(directory(Some(&snapshot), "").len(), 2);
        assert_eq!(directory(Some(&snapshot), "WORK")[0]["id"], "orphan");
        assert_eq!(directory(Some(&snapshot), "custom")[0]["id"], "compatible");
    }
}

#[cfg(test)]
mod interaction_tests {
    use super::*;
    use crate::tests_headless::{open_headless_desktop, provider_request_recorder};
    use redcode_client::{Endpoint, RedcodeClient};
    use reddb_design_system_gpui::gpui::test::TestWindowExt as _;
    use std::time::Duration;
    #[::core::prelude::v1::test]
    #[ignore = "reads the selected local server's saved provider metadata without changing accounts"]
    fn saved_provider_directory_renders_on_windows() {
        let (_, registration) =
            redcode_client::discover_local_service().expect("No running service");
        let client = RedcodeClient::new(Endpoint::from_registration(&registration));
        assert!(client.is_loopback());
        let dir = std::env::current_dir()
            .unwrap()
            .to_string_lossy()
            .into_owned();
        let client = client.for_provider_directory(&dir);
        let (mut app, handle, entity) = open_headless_desktop();
        app.update_window(handle, |_, window, cx| {
            entity.update(cx, |desktop, cx| {
                desktop.detached = true;
                desktop.goal_dialog_open = false;
                desktop.settings_modal_open = true;
                desktop.settings_section = SettingsSection::Providers;
                let entries = desktop.runtime.block_on(async {
                    let _ = client.default_model(&dir).await;
                    client
                        .list_integrations()
                        .await
                        .ok()
                        .expect("No integration response")
                });

                for id in std::env::var("REDCODE_TEST_PROVIDERS")
                    .expect("Choose saved providers")
                    .split(',')
                {
                    assert!(
                        directory(Some(&entries), id)
                            .iter()
                            .any(|entry| entry["id"] == id)
                    );
                    assert_eq!(crate::settings_deep::active_count(&entries, id), 1);
                }
                desktop.integrations = Some(entries);
                cx.notify();
            });
            window.render_frame(cx);
            let _ = window.find("cred-remove-0").bounds();
        })
        .unwrap();
    }
    #[::core::prelude::v1::test]
    fn provider_key_form_sends_only_visible_answers_and_hidden_defaults() {
        let (endpoint, rx) = provider_request_recorder(1);
        let (mut app, handle, entity) = open_headless_desktop();
        app.update_window(handle,|_,window,cx|{
            entity.update(cx,|desktop,cx|{
                desktop.detached=true;
                desktop.goal_dialog_open=false;
                desktop.settings_modal_open=true;
                desktop.settings_section=SettingsSection::Providers;
                desktop.client=RedcodeClient::new(endpoint);
                let method=json!({"type":"key","label":"Custom endpoint","form":[
                    {"type":"string","key":"baseURL","title":"Base URL","required":true},
                    {"type":"string","key":"api","default":"chat","hidden":true},
                    {"type":"boolean","key":"advanced","default":false},
                    {"type":"string","key":"models","required":true,"when":[{"key":"advanced","op":"eq","value":true}]}
                ]});
                desktop.integrations=Some(json!({"data":[{"id":"openai-compatible","methods":[method.clone()],"connections":[]}]}));
                desktop.edit_provider("openai-compatible".into(),method,window,cx);
                let editor=desktop.provider_setup.editor.as_ref().unwrap();
                editor.key.update(cx,|st,cx|st.set_value("synthetic",window,cx));
                editor.label.update(cx,|st,cx|st.set_value("Work",window,cx));
                editor.draft.inputs["baseURL"].update(cx,|st,cx|st.set_value("http://127.0.0.1:1/v1",window,cx));
                cx.notify();
            });
            window.render_frame(cx);
            entity.update(cx,|desktop,cx|desktop.submit_provider(window,cx));
            let (path,payload)=rx.recv_timeout(Duration::from_secs(8)).unwrap();
            assert_eq!(path.split('?').next(),Some("/api/integration/openai-compatible/connect/key"));
            assert_eq!(payload,json!({"key":"synthetic","label":"Work","answer":{"baseURL":"http://127.0.0.1:1/v1","advanced":false,"api":"chat"}}));
            assert!(entity.read(cx).provider_setup.editor.as_ref().unwrap().key.read(cx).value().is_empty());
        }).unwrap();
    }

    #[::core::prelude::v1::test]
    fn cancelling_removal_preserves_both_accounts_and_allows_switching() {
        let (endpoint, rx) = provider_request_recorder(1);
        let (mut app, handle, entity) = open_headless_desktop();
        app.update_window(handle,|_,window,cx|{
            entity.update(cx,|desktop,cx|{
                desktop.client=RedcodeClient::new(endpoint);
                desktop.detached=true;
                desktop.goal_dialog_open=false;
                desktop.settings_modal_open=true;
                desktop.settings_section=SettingsSection::Providers;
                desktop.integrations=Some(json!({"data":[{"id":"openai","name":"OpenAI","methods":[{"type":"key"}],"connections":[
                    {"type":"credential","id":"a","label":"Studio","method":"key"},
                    {"type":"credential","id":"b","label":"Home","method":"key"}
                ]}]}));
                cx.notify();
            });
            window.render_frame(cx);
            window.click("cred-remove-0",cx);
            window.render_frame(cx);
            assert_eq!(entity.read(cx).provider_setup.remove.as_deref(),Some("a"));
            assert!(!entity.read(cx).provider_setup.busy);
            window.click("cancel-account-remove",cx);
            window.render_frame(cx);
            assert!(entity.read(cx).provider_setup.remove.is_none());
            assert!(!entity.read(cx).provider_setup.busy);
            window.click("cred-activate-1",cx);
            let (path,_)=rx.recv_timeout(Duration::from_secs(8)).unwrap();
            assert_eq!(path,"/api/credential/b/activate");
        }).unwrap();
    }
    #[::core::prelude::v1::test]
    #[ignore = "only via provider-smoke.ts with its two synthetic credentials"]
    fn switch_fixture_accounts() {
        let url = std::env::var("REDCODE_TEST_PROVIDER_URL").unwrap();
        assert!(url.strip_prefix("http://127.0.0.1:").is_some_and(|p| p.parse::<u16>().is_ok()));
        let dir = std::env::current_dir().unwrap().to_string_lossy().into_owned();
        let client = RedcodeClient::new(Endpoint::new(url, Some(std::env::var("REDCODE_SERVER_PASSWORD").unwrap())))
            .for_provider_directory(&dir);
        let first = std::env::var("REDCODE_TEST_FIRST_ID").unwrap();
        let second = std::env::var("REDCODE_TEST_SECOND_ID").unwrap();
        assert_ne!(first, second);
        let (mut app, handle, entity) = open_headless_desktop();
        let active = |d: &RedcodeDesktop| integrations(d.integrations.as_ref()).iter()
            .find(|i| i["id"] == "openai").and_then(active_id).map(str::to_owned);
        app.update_window(handle, |_, window, cx| {
            entity.update(cx, |d, cx| {
                d.detached = true;
                d.goal_dialog_open = false;
                d.client = client.clone();
                d.sessions[0].location.directory = dir.clone();
                d.selected_session_id = Some(d.sessions[0].id.clone());
                d.settings_modal_open = true;
                d.settings_section = SettingsSection::Providers;
                d.integrations = Some(d.runtime.block_on(client.list_integrations()).unwrap());
                assert_eq!(active(d).as_ref(), Some(&second));
                let ids = integrations(d.integrations.as_ref()).iter()
                    .flat_map(|i| i["connections"].as_array().into_iter().flatten())
                    .filter(|c| c["type"] == "credential").map(|c| c["id"].as_str().unwrap()).collect::<Vec<_>>();
                assert_eq!(ids.len(), 2);
                assert!(ids.contains(&first.as_str()) && ids.contains(&second.as_str()));
                cx.notify();
            });
            window.render_frame(cx);
        }).unwrap();
        for expected in [&first, &second] {
            app.update_window(handle, |_, window, cx| {
                window.render_frame(cx);
                window.click("cred-activate-1", cx);
                assert!(entity.read(cx).provider_setup.busy);
            }).unwrap();
            let deadline = std::time::Instant::now() + Duration::from_secs(100);
            loop {
                app.run_until_parked();
                if app.update(|cx| {
                    let d = entity.read(cx);
                    !d.provider_setup.busy && active(d).as_ref() == Some(expected)
                }) { break; }
                assert!(std::time::Instant::now() < deadline, "The provider view did not reflect the new active account");
                std::thread::sleep(Duration::from_millis(30));
            }
            app.update(|cx| {
                let d = entity.read(cx);
                let snapshot = d.runtime.block_on(client.get_integration("openai")).unwrap();
                assert_eq!(active_id(&snapshot), Some(expected.as_str()));
            });
        }
    }
}

pub(crate) fn active_id(entry: &Value) -> Option<&str> {
    entry.get("data").unwrap_or(entry)["connections"]
        .as_array()?
        .iter()
        .find(|c| c["type"] == "credential")?["id"]
        .as_str()
}
