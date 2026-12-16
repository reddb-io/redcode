//! Session sidebar actions. Only top-level sessions can participate in a batch.
use super::*;
use crate::state::{session_ancestors, session_tree_ids};
use reddb_design_system_gpui::{
    TextRole,
    app::SidebarPanel,
    base::Text,
    gpui::component::{
        Disableable as _, Selectable as _, Sizable as _, Size,
        button::{Button as KitButton, ButtonVariants as _},
    },
};

#[derive(Default)]
pub(crate) struct SessionSelection {
    pub(crate) picking: bool,
    pub(crate) delegates: bool,
    anchor: Option<String>,
    ids: BTreeSet<String>,
    confirmation: Option<BTreeSet<String>>,
    busy: bool,
    issues: BTreeMap<String, &'static str>,
    previous_filter: String,
    catalog: Vec<SessionInfo>,
    pending: BTreeSet<String>,
    loading: bool,
    load_failed: bool,
    request: u64,
}

#[derive(serde::Deserialize)]
struct PendingRequests {
    data: Vec<PendingEntry>,
    unavailable: Vec<Unavailable>,
}

#[derive(serde::Deserialize)]
struct PendingEntry {
    session: SessionInfo,
}

#[derive(serde::Deserialize)]
struct Unavailable {
    directory: String,
}

async fn pending_requests(client: &RedcodeClient) -> Option<PendingRequests> {
    let response = client.list_global_attention().await.ok()?;
    serde_json::from_value(response).ok()
}

struct ArchiveGuard {
    protected: BTreeSet<String>,
    unavailable: BTreeSet<String>,
}

// A pending grandchild can outlive its parent's place in the recent list.
// Resolve only missing links and keep an unresolved directory out of this batch.
async fn archive_guard(
    client: &RedcodeClient,
    mut parents: BTreeMap<String, Option<String>>,
) -> Option<ArchiveGuard> {
    let pending = pending_requests(client).await?;
    let mut unavailable: BTreeSet<_> = pending
        .unavailable
        .into_iter()
        .map(|r| r.directory)
        .collect();
    let mut protected = BTreeSet::new();
    for entry in &pending.data {
        let session = &entry.session;
        parents.insert(session.id.clone(), session.parent_id.clone());
    }
    let mut remaining = 32;
    for entry in pending.data {
        let mut cursor = Some(entry.session.id);
        let mut seen = BTreeSet::new();
        while let Some(id) = cursor {
            protected.insert(id.clone());
            if !seen.insert(id.clone()) {
                unavailable.insert(entry.session.location.directory);
                break;
            }
            if let Some(parent) = parents.get(&id) {
                cursor = parent.clone();
                continue;
            }
            if remaining == 0 {
                unavailable.insert(entry.session.location.directory);
                break;
            }
            remaining -= 1;
            let Some(session) = client.session_info(&id).await.ok().flatten() else {
                unavailable.insert(entry.session.location.directory);
                break;
            };
            cursor = session.parent_id;
            parents.insert(id, cursor.clone());
        }
    }
    Some(ArchiveGuard {
        protected,
        unavailable,
    })
}

impl SessionSelection {
    pub(super) fn dismiss_picker(&mut self) {
        if self.picking && !self.busy {
            self.filter_changed();
            self.picking = false;
        }
    }

    pub(super) fn forget(&mut self, id: &str) {
        self.catalog.retain(|s| s.id != id);
        self.ids.remove(id);
        self.issues.remove(id);
        self.confirmation = None;
    }

    pub(super) fn filter_changed(&mut self) {
        if !self.busy {
            self.ids.clear();
            self.issues.clear();
            self.confirmation = None;
            self.anchor = None;
        }
    }

    fn choose(&mut self, order: &[String], id: &str, range: bool) {
        if self.busy {
            return;
        }
        let Some(end) = order.iter().position(|item| item == id) else {
            return;
        };
        self.confirmation = None;
        self.issues.clear();
        if range
            && let Some(start) = order
                .iter()
                .position(|item| Some(item) == self.anchor.as_ref())
        {
            self.ids
                .extend(order[start.min(end)..=start.max(end)].iter().cloned());
        } else {
            if !self.ids.remove(id) {
                self.ids.insert(id.to_owned());
            }
            self.anchor = Some(id.to_owned());
        }
    }

    fn selected(&self, order: &[String]) -> BTreeSet<String> {
        order
            .iter()
            .filter(|id| self.ids.contains(*id))
            .cloned()
            .collect()
    }
}

impl RedcodeDesktop {
    pub(crate) fn open_session_selection(
        &mut self,
        delegates: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.selection.busy {
            return;
        }
        let request = self.selection.request + 1;
        self.selection = SessionSelection {
            picking: !delegates,
            delegates,
            loading: delegates,
            request,
            previous_filter: self.session_filter_input.read(cx).value().to_string(),
            ..Default::default()
        };
        self.notify_sidebar(cx);
        if !delegates {
            return;
        }
        self.session_filter_input.update(cx, |field, cx| {
            field.set_value("", window, cx);
            field.focus(window, cx);
        });
        let client = self.client.clone();
        let generation = self.generation;
        let load = self.runtime.spawn(async move {
            tokio::join!(
                client.list_sessions_filtered(Some(false), 500),
                pending_requests(&client)
            )
        });
        cx.spawn_in(window, async move |owner, cx| {
            let result = load.await;
            let _ = owner.update_in(cx, |app, _, cx| {
                if app.generation != generation
                    || !app.selection.delegates
                    || app.selection.request != request
                {
                    return;
                }
                app.selection.loading = false;
                match result {
                    Ok((sessions, pending)) => {
                        app.selection.load_failed = sessions.is_err();
                        app.selection.catalog = sessions.unwrap_or_default();
                        if let Some(pending) = pending {
                            app.selection.pending =
                                pending.data.iter().map(|e| e.session.id.clone()).collect();
                            app.selection
                                .catalog
                                .extend(pending.data.into_iter().map(|entry| entry.session));
                        }
                    }
                    _ => app.selection.load_failed = true,
                }
                app.notify_sidebar(cx);
            });
        })
        .detach();
    }

    pub(crate) fn close_session_selection(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.selection.busy {
            return;
        }
        let old = std::mem::take(&mut self.selection);
        self.selection.request = old.request;
        if old.delegates {
            self.session_filter_input.update(cx, |field, cx| {
                field.set_value(old.previous_filter, window, cx)
            });
        }
        self.notify_sidebar(cx);
    }

    pub(crate) fn pin_selected(&mut self, ids: &BTreeSet<String>, cx: &mut Context<Self>) {
        if self.selection.busy {
            return;
        }
        let unpin = ids.is_subset(&self.pinned_sessions);
        for id in ids {
            if unpin {
                self.pinned_sessions.remove(id);
            } else {
                self.pinned_sessions.insert(id.clone());
            }
        }
        self.selection.confirmation = None;
        self.selection.issues.clear();
        self.persist_prefs();
        self.notify_titlebar(cx);
        self.notify_sidebar(cx);
    }

    fn archive_blocked(&self, id: &str) -> bool {
        session_tree_ids(&self.sessions, id).iter().any(|sid| {
            self.attention_sessions.contains(sid)
                || self.active_sessions.contains(sid)
                || self.selected_session_id.as_ref() == Some(sid)
                    && (self.active_session.sending
                        || !self.active_session.permissions.is_empty()
                        || !self.active_session.forms.is_empty()
                        || !self.active_session.inbox.is_empty())
        })
    }

    fn archive_selected(
        &mut self,
        ids: BTreeSet<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if ids.is_empty() || self.selection.busy {
            return;
        }
        if self.selection.confirmation.as_ref() != Some(&ids) {
            self.selection.confirmation = Some(ids);
            self.notify_sidebar(cx);
            return;
        }
        self.selection.confirmation = None;
        self.selection.busy = true;
        self.selection.issues.clear();
        self.notify_sidebar(cx);
        let generation = self.generation;
        let client = self.client.clone();
        let parents = self
            .sessions
            .iter()
            .map(|s| (s.id.clone(), s.parent_id.clone()))
            .collect();
        let check = self
            .runtime
            .spawn(async move { archive_guard(&client, parents).await });
        cx.spawn_in(window, async move |owner, cx| {
            let pending = check.await.ok().flatten();
            for id in ids {
                let Ok(task) = owner.update_in(cx, |app, _, _| {
                    if generation != app.generation {
                        return None;
                    }
                    let Some(session) = app
                        .sessions
                        .iter()
                        .find(|s| s.id == id && s.parent_id.is_none())
                    else {
                        app.selection.ids.remove(&id);
                        return None;
                    };
                    if pending.as_ref().is_none_or(|snapshot| {
                        snapshot.unavailable.contains(&session.location.directory)
                    }) {
                        app.selection
                            .issues
                            .insert(id.clone(), "Could not verify pending requests");
                        return None;
                    }
                    if pending
                        .as_ref()
                        .is_some_and(|guard| guard.protected.contains(&id))
                        || app.archive_blocked(&id)
                    {
                        app.selection
                            .issues
                            .insert(id.clone(), "Busy or awaiting input");
                        return None;
                    }
                    let client = app.client.clone();
                    let sid = id.clone();
                    Some(
                        app.runtime
                            .spawn(async move { client.archive_session(&sid, true).await }),
                    )
                }) else {
                    return;
                };
                let Some(task) = task else { continue };
                let success = matches!(task.await, Ok(Ok(())));
                let _ = owner.update_in(cx, |app, window, cx| {
                    if generation != app.generation {
                        return;
                    }
                    if success {
                        app.selection.ids.remove(&id);
                        app.sessions.retain(|s| s.id != id);
                        app.session_removed(&id, cx);
                        app.close_tab(&id, window, cx);
                    } else {
                        app.selection.issues.insert(id, "Archive failed");
                    }
                    app.notify_sidebar(cx);
                });
            }
            let _ = owner.update_in(cx, |app, window, cx| {
                if generation != app.generation {
                    return;
                }
                app.selection.busy = false;
                if app.selection.issues.is_empty() {
                    app.close_session_selection(window, cx);
                } else {
                    app.notify_sidebar(cx);
                }
            });
        })
        .detach();
    }
}

struct PickRow {
    id: String,
    label: String,
    depth: usize,
    meta: String,
}

impl RedcodeDesktop {
    fn delegate_rows(&self, query: &str) -> Vec<PickRow> {
        let words: Vec<_> = query.split_whitespace().map(str::to_lowercase).collect();
        let mut seen = BTreeSet::new();
        let known: Vec<_> = self
            .sessions
            .iter()
            .chain(&self.selection.catalog)
            .filter(|s| seen.insert(&s.id))
            .cloned()
            .collect();
        let mut families = BTreeMap::new();
        let mut rows: Vec<Vec<PickRow>> = Vec::new();
        for child in known.iter().filter(|s| s.parent_id.is_some()) {
            let ancestors = session_ancestors(&known, child);
            let root = ancestors.first().copied().unwrap_or(child);
            let title = session_display_title(child);
            let name = session_display_title(root);
            let agent = child.agent.as_deref().unwrap_or("Subagent");
            let haystack =
                format!("{name} {title} {agent} {}", child.location.directory).to_lowercase();
            if !words.iter().all(|word| haystack.contains(word)) {
                continue;
            }
            let index = *families.entry(&root.id).or_insert_with(|| {
                rows.push(if root.parent_id.is_none() {
                    vec![PickRow {
                        id: root.id.clone(),
                        label: name,
                        depth: 0,
                        meta: "Parent".into(),
                    }]
                } else {
                    Vec::new()
                });
                rows.len() - 1
            });
            rows[index].push(PickRow {
                id: child.id.clone(),
                label: title,
                depth: ancestors.len().max(1),
                meta: agent.into(),
            });
        }
        rows.into_iter().flatten().collect()
    }

    fn open_delegate(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(session) = self.selection.catalog.iter().find(|s| s.id == id) {
            let path = session_ancestors(&self.selection.catalog, session);
            for item in path.into_iter().chain(std::iter::once(session)) {
                if !self.sessions.iter().any(|s| s.id == item.id) {
                    self.sessions.push(item.clone());
                }
            }
        }
        self.select_session(id.to_owned(), window, cx);
    }

    pub(crate) fn render_session_choices(
        &self,
        a: &Appearance,
        header: impl IntoElement,
        order: Vec<String>,
        filter: &str,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let selection = &self.selection;
        let picking = selection.picking;
        let busy = selection.busy;
        let sessions: BTreeMap<_, _> = self
            .sessions
            .iter()
            .filter(|s| s.parent_id.is_none())
            .map(|s| (s.id.as_str(), s))
            .collect();
        let mut seen = BTreeSet::new();
        let rows: Vec<_> = if picking {
            order
                .iter()
                .filter(|id| seen.insert(id.as_str()))
                .filter_map(|id| {
                    let s = sessions.get(id.as_str())?;
                    let meta = if self.pinned_sessions.contains(id) {
                        "Pinned"
                    } else {
                        ""
                    };
                    Some(PickRow {
                        id: id.clone(),
                        label: session_display_title(s),
                        depth: 0,
                        meta: meta.into(),
                    })
                })
                .collect()
        } else {
            self.delegate_rows(filter)
        };
        let order: Arc<Vec<_>> = Arc::new(rows.iter().map(|row| row.id.clone()).collect());
        let ids = selection.selected(&order);
        let confirm = selection.confirmation.as_ref() == Some(&ids);
        let pin = !ids.is_subset(&self.pinned_sessions);
        let action = |id: &'static str, label: &'static str| {
            KitButton::new(id)
                .ghost()
                .compact()
                .with_size(Size::XSmall)
                .disabled(busy)
                .child(label)
        };
        let mut controls = div().flex().flex_col().px(px(8.)).pb(px(4.)).gap(px(4.));
        let title = if picking {
            format!("Selected ({})", ids.len())
        } else {
            "Subagents".to_owned()
        };
        let mut top = div().flex().items_center().gap(px(4.)).child(
            div()
                .flex_1()
                .child(Text::new(a, title).role(TextRole::Caption).medium(true)),
        );
        if picking && !confirm {
            let all = Arc::clone(&order);
            top = top.child(
                action("session-all", "Select all")
                    .accessibility_label("Select all visible")
                    .on_click(cx.listener(move |app, _, _, cx| {
                        app.selection.filter_changed();
                        app.selection.ids.extend(all.iter().cloned());
                        app.notify_sidebar(cx);
                    })),
            );
        }
        controls = controls.child(top.child(
            action("session-done", if confirm { "Cancel" } else { "Done" }).on_click(cx.listener(
                move |app, _, window, cx| {
                    if confirm {
                        app.selection.confirmation = None;
                        app.notify_sidebar(cx);
                    } else {
                        app.close_session_selection(window, cx);
                    }
                },
            )),
        ));
        if picking {
            let pins = ids.clone();
            let disabled = busy || ids.is_empty();
            let mut actions = div().flex().gap(px(4.)).items_center();
            if !confirm && !busy {
                actions = actions.child(
                    action("pin-selection", if pin { "Pin" } else { "Unpin" })
                        .disabled(disabled)
                        .on_click(cx.listener(move |app, _, _, cx| app.pin_selected(&pins, cx))),
                );
            }
            controls = controls.child(
                actions.child(
                    action(
                        "archive-selection",
                        if busy {
                            "Archiving…"
                        } else if confirm {
                            "Confirm archive"
                        } else {
                            "Archive"
                        },
                    )
                    .disabled(disabled)
                    .on_click(cx.listener(move |app, _, window, cx| {
                        app.archive_selected(ids.clone(), window, cx);
                    })),
                ),
            );
        }
        let body = if rows.is_empty() {
            let text = if picking {
                "No matching sessions"
            } else if selection.loading {
                "Loading subagents…"
            } else if selection.load_failed {
                "Could not load subagents."
            } else {
                "No matching subagents"
            };
            div()
                .p(px(8.))
                .child(Text::new(a, text).role(TextRole::Caption).muted(true))
                .into_any_element()
        } else {
            let entity = cx.entity().clone();
            let skin = a.clone();
            let rows = Arc::new(rows);
            uniform_list(
                if picking {
                    "batch-list"
                } else {
                    "subagent-list"
                },
                rows.len(),
                move |range, _, cx| {
                    entity.update(cx, |app, cx| {
                        range
                            .filter_map(|index| {
                                let row = rows.get(index)?;
                                let id = row.id.clone();
                                let order = Arc::clone(&order);
                                let selected = if picking {
                                    app.selection.ids.contains(&id)
                                } else {
                                    app.selected_session_id.as_ref() == Some(&id)
                                };
                                let meta = if let Some(issue) = app.selection.issues.get(&id) {
                                    *issue
                                } else if app.attention_sessions.contains(&id)
                                    || app.selection.pending.contains(&id)
                                {
                                    "Needs input"
                                } else if app.active_sessions.contains(&id) {
                                    "Running"
                                } else {
                                    row.meta.as_str()
                                };
                                let title = if picking {
                                    format!("{}  {}", if selected { "✓" } else { "○" }, row.label)
                                } else {
                                    row.label.clone()
                                };
                                Some(
                                    div()
                                        .w_full()
                                        .h(px(46.))
                                        .px(px(6.))
                                        .child(
                                            KitButton::new(SharedString::from(format!(
                                                "session-choice-{id}"
                                            )))
                                            .ghost()
                                            .compact()
                                            .with_size(Size::XSmall)
                                            .w_full()
                                            .h(px(44.))
                                            .selected(selected)
                                            .toggled(selected)
                                            .disabled(busy)
                                            .accessibility_label(row.label.clone())
                                            .tooltip(row.label.clone())
                                            .on_click(cx.listener(
                                                move |app, event: &ClickEvent, window, cx| {
                                                    if picking {
                                                        app.selection.choose(
                                                            &order,
                                                            &id,
                                                            event.modifiers().shift,
                                                        );
                                                        app.notify_sidebar(cx);
                                                    } else {
                                                        app.open_delegate(&id, window, cx);
                                                    }
                                                },
                                            ))
                                            .child(
                                                div()
                                                    .flex()
                                                    .flex_col()
                                                    .w_full()
                                                    .min_w_0()
                                                    .overflow_hidden()
                                                    .pl(px(4. + 10. * row.depth.min(4) as f32))
                                                    .child(
                                                        div().truncate().child(
                                                            Text::new(&skin, title)
                                                                .role(TextRole::Caption)
                                                                .medium(selected),
                                                        ),
                                                    )
                                                    .child(
                                                        div().truncate().child(
                                                            Text::new(&skin, meta.to_owned())
                                                                .role(TextRole::Caption)
                                                                .muted(true),
                                                        ),
                                                    ),
                                            ),
                                        )
                                        .into_any_element(),
                                )
                            })
                            .collect::<Vec<_>>()
                    })
                },
            )
            .size_full()
            .into_any_element()
        };
        SidebarPanel::new(
            "session-picker-panel",
            if picking {
                "Selected sessions"
            } else {
                "Subagent sessions"
            },
            body,
        )
        .virtualized(true)
        .header(header)
        .controls(controls)
        .render(a)
    }
}

#[cfg(test)]
mod tests {
    use super::{BTreeSet, Endpoint, RedcodeClient, Value, json};
    use reddb_design_system_gpui::gpui::test::TestWindowExt as _;
    use std::io::{BufRead, BufReader, Read, Write};
    use std::net::TcpListener;
    use std::time::{Duration, Instant};

    #[test]
    fn nested_matches_keep_their_root_and_only_visible_roots_receive_actions() {
        let (mut app, handle, entity) = crate::tests_headless::open_headless_desktop();
        app.update_window(handle, |_, window, cx| {
            entity.update(cx, |desktop, cx| {
                let mut nested = desktop
                    .sessions
                    .iter()
                    .find(|s| s.id == "ses_child")
                    .unwrap()
                    .clone();
                nested.id = "nested".into();
                nested.parent_id = Some("ses_child".into());
                nested.title = Some("Verify release assets".into());
                desktop.selection.catalog = vec![nested];
                desktop.selection.delegates = true;
                let rows = desktop.delegate_rows("assets verify");
                assert_eq!(
                    rows.iter().map(|row| row.id.as_str()).collect::<Vec<_>>(),
                    ["ses_root", "nested"]
                );
                assert_eq!(rows[1].depth, 2);
                desktop.open_delegate("nested", window, cx);
                assert_eq!(desktop.selected_session_id.as_deref(), Some("nested"));
                desktop.open_delegate("ses_root", window, cx);
                desktop.close_session_selection(window, cx);
                desktop.open_session_selection(false, window, cx);
                let order = vec!["c".into(), "b".into(), "a".into(), "d".into()];
                desktop.selection.choose(&order, "a", false);
                desktop.selection.choose(&order, "c", true);
                let ids = desktop.selection.selected(&order);
                assert_eq!(ids, BTreeSet::from(["c".into(), "b".into(), "a".into()]));
                desktop.pin_selected(&ids, cx);
                assert!(ids.is_subset(&desktop.pinned_sessions));
                desktop.pin_selected(&ids, cx);
                assert!(ids.is_disjoint(&desktop.pinned_sessions));
                desktop.selection.filter_changed();
                assert!(desktop.selection.selected(&order).is_empty());
            });
            window.render_frame(cx);
        })
        .unwrap();
    }

    #[test]
    fn archive_requires_confirmation_skips_waiting_children_and_retries_only_the_failure() {
        let (mut app, handle, entity) = crate::tests_headless::open_headless_desktop();
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let endpoint = Endpoint::new(format!("http://{}", listener.local_addr().unwrap()), None);
        let http = std::thread::spawn(move || {
            let mut posts = Vec::new();
            for status in [
                "check",
                "parent",
                "204 No Content",
                "409 Conflict",
                "check",
                "missing",
                "204 No Content",
            ] {
                let (mut conn, _) = listener.accept().unwrap();
                conn.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
                let mut reader = BufReader::new(&conn);
                let mut lines = reader.by_ref().lines();
                let request = lines.next().unwrap().unwrap();
                if status == "check" {
                    assert!(request.starts_with("GET /api/attention "));
                    let body = json!({"data":[{"session":{"id":"ses_grandchild","parentID":"ses_intermediate","location":{"directory":"test"}}}],"unavailable":[]}).to_string();
                    write!(conn, "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).unwrap();
                    continue;
                }
                if status == "parent" || status == "missing" {
                    assert!(request.starts_with("GET /api/session/ses_intermediate "));
                    if status == "parent" {
                        let body = json!({"data":{"id":"ses_intermediate","parentID":"ses_root","location":{"directory":"test"}}}).to_string();
                        write!(conn, "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).unwrap();
                    } else {
                        write!(conn, "HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").unwrap();
                    }
                    continue;
                }
                let len = lines
                    .map(Result::unwrap)
                    .take_while(|s| !s.is_empty())
                    .filter_map(|s| {
                        s.to_lowercase()
                            .strip_prefix("content-length: ")?
                            .parse::<usize>()
                            .ok()
                    })
                    .last()
                    .unwrap();
                let mut body = vec![0; len];
                reader.read_exact(&mut body).unwrap();
                assert_eq!(
                    serde_json::from_slice::<Value>(&body).unwrap(),
                    json!({"archived":true})
                );
                posts.push(request.split_whitespace().nth(1).unwrap().to_owned());
                write!(
                    conn,
                    "HTTP/1.1 {status}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                )
                .unwrap();
            }
            posts
        });
        app.update_window(handle, |_, window, cx| {
            entity.update(cx, |desktop, cx| {
                desktop.client = RedcodeClient::new(endpoint);
                desktop.open_session_selection(false, window, cx);
                desktop.active_session.forms.clear();
                desktop.active_session.permissions.clear();
                desktop.active_session.inbox.clear();
                desktop.attention_sessions.clear();
                desktop
                    .sessions
                    .iter_mut()
                    .find(|s| s.id == "ses_root")
                    .unwrap()
                    .location
                    .directory = "test".into();
                for id in ["a", "b"] {
                    let mut s = desktop
                        .sessions
                        .iter()
                        .find(|s| s.id == "ses_root")
                        .unwrap()
                        .clone();
                    s.id = id.to_owned();
                    s.location.directory = "other".into();
                    desktop.sessions.push(s);
                }
                desktop
                    .composer_input
                    .update(cx, |f, cx| f.set_value("Preserve this", window, cx));
                desktop
                    .selection
                    .ids
                    .extend(["a".into(), "b".into(), "ses_root".into()]);
            });
        })
        .unwrap();
        for pass in 0..2 {
            app.update_window(handle, |_, window, cx| {
                entity.update(cx, |desktop, cx| {
                    let ids = desktop.selection.ids.clone();
                    desktop.archive_selected(ids.clone(), window, cx);
                    assert!(!desktop.selection.busy);
                    assert!(desktop.selection.confirmation.is_some());
                    desktop.archive_selected(ids.clone(), window, cx);
                    desktop.archive_selected(ids, window, cx);
                    assert!(desktop.selection.busy);
                });
            })
            .unwrap();
            let deadline = Instant::now() + Duration::from_secs(15);
            loop {
                app.run_until_parked();
                if app.update(|cx| !entity.read(cx).selection.busy) {
                    break;
                }
                assert!(Instant::now() < deadline, "archive did not complete");
                std::thread::sleep(Duration::from_millis(3));
            }
            app.update_window(handle, |_, window, cx| {
                window.render_frame(cx);
                let desktop = entity.read(cx);
                assert_eq!(
                    desktop.composer_input.read(cx).value().as_ref(),
                    "Preserve this"
                );
                assert_eq!(desktop.selected_session_id.as_deref(), Some("ses_root"));
                assert_eq!(
                    desktop.selection.issues["ses_root"],
                    if pass == 0 {
                        "Busy or awaiting input"
                    } else {
                        "Could not verify pending requests"
                    }
                );
                assert!(!desktop.selection.ids.contains("a"));
                assert_eq!(desktop.selection.ids.contains("b"), pass == 0);
                assert!(desktop.sessions.iter().any(|s| s.id == "ses_child"));
            })
            .unwrap();
        }
        assert_eq!(
            http.join().unwrap(),
            [
                "/api/session/a/archive",
                "/api/session/b/archive",
                "/api/session/b/archive"
            ]
        );
    }
}
