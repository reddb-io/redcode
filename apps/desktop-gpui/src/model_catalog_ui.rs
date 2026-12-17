//! Keep catalog updates scoped to the active account, server and project.
use crate::{app::RedcodeDesktop, provider_setup::active_id, settings_deep::integrations};
use redcode_client::{ModelInfo, ModelRef};
use reddb_design_system_gpui::gpui::{Context, Window};

pub fn matches(m: &ModelInfo, query: &str) -> bool {
    if query.is_empty() {
        return true;
    }
    let fields = format!("{} {} {}", m.provider_id, m.name, m.id).to_lowercase();
    query.split_whitespace().all(|q| fields.contains(q))
}

pub fn model_key(provider: &str, id: &str) -> String {
    format!("{}:{}:{}", provider.len(), provider, id)
}

pub fn key(m: &ModelInfo) -> String {
    model_key(&m.provider_id, &m.id)
}

impl RedcodeDesktop {
    // Old preferences only stored the model ID. Never guess between two providers.
    pub(crate) fn adopt_model_preferences(&mut self) {
        use std::collections::HashMap;
        let mut lookup = HashMap::new();
        for m in &self.models {
            lookup
                .entry(m.id.as_str())
                .and_modify(|key| *key = None)
                .or_insert_with(|| Some(key(m)));
        }
        let resolve = |id: &String| {
            lookup
                .get(id.as_str())
                .and_then(Option::as_ref)
                .unwrap_or(id)
                .clone()
        };
        self.favorite_models = self.favorite_models.iter().map(resolve).collect();
        let mut seen = std::collections::HashSet::new();
        self.recent_models = self
            .recent_models
            .iter()
            .map(resolve)
            .filter(|k| seen.insert(k.clone()))
            .collect();
    }

    pub(crate) fn selected_model(&self) -> Option<&ModelRef> {
        if self.page == crate::state::Page::NewSession {
            self.draft_model
                .as_ref()
                .or_else(|| self.agent_models.get(&self.draft_agent))
        } else {
            self.sessions
                .iter()
                .find(|s| Some(&s.id) == self.selected_session_id.as_ref())
                .and_then(|s| s.model.as_ref())
        }
    }

    pub(crate) fn pick_model(
        &mut self,
        provider: String,
        id: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let variant = self
            .selected_model()
            .filter(|m| {
                m.provider_id.as_ref() == Some(&provider) && m.model_id.as_ref() == Some(&id)
            })
            .and_then(|m| m.variant.clone());
        self.model_picker_open = false;
        self.switch_model(ModelRef::new(provider, id, variant), window, cx);
    }

    pub fn catalog_detail(&self, pid: &str) -> String {
        let count = self
            .models
            .iter()
            .filter(|m| m.enabled && m.provider_id == pid)
            .count();
        let provider = self.providers.iter().find(|p| p.id == pid);
        crate::model_catalog::describe(
            provider
                .map(|p| &p.catalog)
                .unwrap_or(&serde_json::Value::Null),
            count,
        )
    }

    pub fn refresh_account_models(
        &mut self,
        pid: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.provider_setup.busy {
            return;
        }
        let dir = self.active_directory(cx);
        let integration = self
            .providers
            .iter()
            .find(|p| p.id == pid)
            .and_then(|p| p.integration_id.clone())
            .unwrap_or_else(|| pid.clone());
        let expected = integrations(self.integrations.as_ref())
            .iter()
            .find(|v| v["id"] == integration)
            .and_then(active_id)
            .map(str::to_owned);
        let generation = self.generation;
        self.provider_setup.busy = true;
        self.provider_setup.revision += 1;
        let revision = self.provider_setup.revision;
        let client = self.client.for_provider_directory(&dir);
        let (provider, directory) = (pid.clone(), dir.clone());
        self.provider_setup.catalog_notice = Some((pid.clone(), "Refreshing models…".into()));
        cx.notify();
        let task = self.runtime.spawn(async move {
            let current = client
                .get_integration(&integration)
                .await
                .map_err(|_| "Could not verify the active account.")?;
            let account =
                active_id(&current).ok_or("Connect an account before refreshing models.")?;
            if expected.as_deref().is_some_and(|old| old != account) {
                return Err("Account changed. Refresh providers first.");
            }
            let refreshed = client.refresh_provider(&provider).await.is_ok();
            let providers = client
                .list_providers(&directory)
                .await
                .map_err(|_| "Could not reload providers.")?;
            let models = client
                .list_models(&directory)
                .await
                .map_err(|_| "Could not reload the model list.")?;
            let after = client
                .get_integration(&integration)
                .await
                .map_err(|_| "Could not verify the active account.")?;
            if active_id(&after) != Some(account) {
                return Err("Account changed. Refresh providers first.");
            }
            Ok((providers, models, refreshed))
        });
        cx.spawn_in(window, async move |owner, cx| {
            let result = task.await;
            let _ = owner.update_in(cx, |app, _, cx| {
                if app.generation != generation {
                    return;
                }
                app.provider_setup.busy = false;
                if app.active_directory(cx) != dir || revision != app.provider_setup.revision {
                    app.provider_setup.catalog_notice = None;
                    cx.notify();
                    return;
                }
                let msg = match result {
                    Ok(Ok((providers, models, ok))) => {
                        app.providers = providers;
                        if ok {
                            app.models = models;
                            app.adopt_model_preferences();
                            app.model_cursor = 0;
                            app.model_scroll.scroll_to_item(0);
                        }
                        if ok {
                            "Models refreshed."
                        } else {
                            "Discovery failed. Showing the last available list."
                        }
                    }
                    Ok(Err(message)) => message,
                    Err(_) => "Model refresh interrupted.",
                };
                app.provider_setup.catalog_notice = Some((pid.clone(), msg.into()));
                app.status_banner = Some(format!("{pid} · {msg}"));
                cx.notify();
            });
        })
        .detach();
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        state::{Page, SettingsSection},
        tests_headless::open_headless_desktop_at,
    };
    use redcode_client::{Endpoint, RedcodeClient};
    use reddb_design_system_gpui::gpui::test::TestWindowExt as _;
    use std::time::{Duration, Instant};

    #[test]
    fn settings_search_past_200_and_distinct_provider_preferences() {
        let (mut app, handle, entity) = open_headless_desktop_at(1067., 735.);
        app.update_window(handle,|_,window,cx|{
 entity.update(cx,|d,cx|{
 d.detached=true;
 d.goal_dialog_open=false;
 d.settings_modal_open=true;
 d.settings_section=SettingsSection::Models;
 d.models=(0..348).map(|j| serde_json::from_value(serde_json::json!({
 "id":format!("m-{:03}",j/2),"name":format!("Model {:03}",j/2),"providerID":if j%2==0{"alpha"}else{"beta"},"enabled":true
 })).unwrap()).collect();
 d.favorite_models.insert(key(&d.models[0]));
 d.recent_models=vec![key(&d.models[1])];
 d.adopt_model_preferences();
 assert!(!d.favorite_models.contains(&key(&d.models[1])));
 assert!(!d.recent_models.contains(&key(&d.models[0])));
 cx.notify();
 });
 window.render_frame(cx);
 assert!(window.find("catalog-next").visible());
 window.click("catalog-next",cx);
 assert_eq!(entity.read(cx).model_page_index,1);
        window.render_frame(cx);
        entity.update(cx, |d, cx| d.catalog_search.update(cx, |input, cx| input.focus(window, cx)));
    }).unwrap();
        app.update_window(handle, |_, window, cx| {
            window.input("beta m-173", cx);
        })
        .unwrap();
        app.run_until_parked();
        app.update_window(handle, |_, window, cx| {
            window.render_frame(cx);
            let d = entity.read(cx);
            assert_eq!(d.model_page_index, 0);
            assert_eq!(
                d.models
                    .iter()
                    .filter(|m| matches(m, &d.catalog_search.read(cx).value()))
                    .map(key)
                    .collect::<Vec<_>>(),
                vec![model_key("beta", "m-173")]
            );
        })
        .unwrap();
    }

    #[test]
    #[ignore = "only via provider-live.ts with a disposable loopback fixture"]
    fn real_provider_picker() {
        let url = std::env::var("REDCODE_TEST_TURNS_URL").unwrap();
        assert!(
            url.strip_prefix("http://127.0.0.1:")
                .is_some_and(|port| port.parse::<u16>().is_ok())
        );
        let sid = std::env::var("REDCODE_TEST_TURNS_ID").unwrap();
        let id = std::env::var("REDCODE_TEST_MODEL").unwrap();
        let pid = std::env::var("REDCODE_TEST_PROVIDER").unwrap();
        let prompt = std::env::var("REDCODE_TEST_PROMPT").unwrap();
        let dir = std::env::current_dir()
            .unwrap()
            .to_str()
            .unwrap()
            .to_string();
        let client = RedcodeClient::new(Endpoint::new(
            url,
            Some(std::env::var("REDCODE_SERVER_PASSWORD").unwrap()),
        ));
        let (mut app, handle, entity) = open_headless_desktop_at(1280., 850.);
        app.update_window(handle, |_, window, cx| {
            entity.update(cx, |d, cx| {
                d.detached = true;
                d.client = client.clone();
                d.goal_dialog_open = false;
                d.thread_search_open = false;
                d.active_session.permissions.clear();
                d.active_session.forms.clear();
                d.sessions[0].id = sid.clone();
                d.sessions[0].location.directory = dir.clone();
                d.open_tabs = vec![sid.clone()];
                d.selected_session_id = Some(sid.clone());
                d.models = d.runtime.block_on(client.list_models(&dir)).unwrap();
                d.providers = d.runtime.block_on(client.list_providers(&dir)).unwrap();
                d.integrations = Some(
                    d.runtime
                        .block_on(client.for_provider_directory(&dir).list_integrations())
                        .unwrap(),
                );
                let seed = d
                    .models
                    .iter()
                    .find(|m| m.provider_id == pid && m.id != id && m.enabled)
                    .expect("second enabled model");
                d.sessions[0].model = Some(ModelRef::new(pid.clone(), seed.id.clone(), None));
                d.page = Page::Threads;
                cx.notify();
            });
            window.render_frame(cx);
            window.click("composer-model-select", cx);
            window.render_frame(cx);
        })
        .unwrap();
        app.update_window(handle, |_, window, cx| {
            window.input(&id, cx);
            window.render_frame(cx);
            if window
                .try_find("mp-refresh")
                .is_some_and(|button| button.visible())
            {
                window.click("mp-refresh", cx);
            }
        })
        .unwrap();
        for send in [false, true] {
            let until = Instant::now() + Duration::from_secs(80);
            loop {
                app.run_until_parked();
                if app.update(|cx| !entity.read(cx).provider_setup.busy) {
                    break;
                }
                assert!(Instant::now() < until);
                std::thread::sleep(Duration::from_millis(30));
            }
            app.update_window(handle, |_, window, cx| {
                window.render_frame(cx);
                if !send {
                    let d = entity.read(cx);
                    assert_eq!(d.model_picker_input.read(cx).value().as_str(), id.as_str());
                    assert!(d.model_picker_open);
                    window.click("mp-pick-0", cx);
                } else {
                    entity.update(cx, |d, cx| {
                        let selected = d.selected_model().unwrap();
                        assert_eq!(selected.provider_id.as_deref(), Some(pid.as_str()));
                        assert_eq!(selected.model_id.as_deref(), Some(id.as_str()));
                        d.composer_input
                            .update(cx, |s, cx| s.set_value(prompt.clone(), window, cx));
                        cx.notify();
                    });
                    window.render_frame(cx);
                    window.click("btn-send-prompt", cx);
                }
            })
            .unwrap();
            let until = Instant::now() + Duration::from_secs(30);
            loop {
                app.run_until_parked();
                if send
                    && app.update(|cx| entity.read(cx).composer_input.read(cx).value().is_empty())
                {
                    break;
                }
                if !send && Instant::now() + Duration::from_secs(28) > until {
                    break;
                }
                assert!(Instant::now() < until, "Prompt was not accepted");
                std::thread::sleep(Duration::from_millis(25));
            }
        }
    }
}
