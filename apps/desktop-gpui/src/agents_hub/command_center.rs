//! The server orders families and computes active work. Filtering preserves the path to a match.
use super::*;
use redcode_client::{HarnessRun, HarnessRunActivity, HarnessSnapshot};
use reddb_design_system_gpui::base::{Checkbox, CheckboxState};
use reddb_design_system_gpui::gpui::component::input::InputState;
use std::collections::{HashMap, HashSet};

const FILTERS: [&str; 5] = ["All", "Working", "Needs input", "Queued", "Problems"];

const PAGE: usize = 40;

fn can_queue(run: &HarnessRun) -> bool {
    crate::harness_control::eligible(&run.state)
}

struct Row<'a> {
    run: &'a HarnessRun,
    activity: Option<&'a HarnessRunActivity>,
    context: bool,
    expandable: bool,
}

fn decision_label(kind: &str) -> &'static str {
    match kind {
        "permission" => "Approval",
        "question" => "Question",
        "plan" => "Plan review",
        _ => "Unsupported request",
    }
}

fn fold_children(visible: &mut Vec<Row<'_>>, folded: &std::collections::BTreeSet<String>) {
    let mut hidden = HashSet::new();
    visible.retain(|row| {
        let nested = row
            .activity
            .and_then(|a| a.parent_run_id.as_ref())
            .is_some_and(|parent| hidden.contains(parent));
        if nested || folded.contains(&row.run.id) {
            hidden.insert(row.run.id.clone());
        }
        !nested
    });
}

fn rows<'a>(
    snapshot: &'a HarnessSnapshot,
    filter: usize,
    query: &str,
) -> ([usize; 5], Vec<Row<'a>>) {
    let mut by_id: HashMap<_, _> = snapshot
        .runs
        .iter()
        .map(|run| (run.id.as_str(), run))
        .collect();
    let mut list = Vec::with_capacity(by_id.len());
    for item in &snapshot.activity {
        if let Some(run) = by_id.remove(item.run_id.as_str()) {
            list.push((run, Some(item)));
        }
    }
    // Older servers return only the original, flat list.
    for run in &snapshot.runs {
        if by_id.contains_key(run.id.as_str()) {
            list.push((run, None));
        }
    }
    let query = query.to_lowercase().replace('\\', "/");
    let mut counts = [0; 5];
    let mut parents = HashSet::new();
    let mut visible = Vec::new();
    for (run, activity) in list.into_iter().rev() {
        let flags = [
            true,
            activity
                .map(|a| a.working)
                .unwrap_or(matches!(run.state.as_str(), "starting" | "running")),
            run.state == "waiting" || activity.is_some_and(|a| a.requests > 0),
            run.queued > 0,
            matches!(run.state.as_str(), "unknown" | "interrupted" | "failed"),
        ];
        for (n, flag) in counts.iter_mut().zip(flags) {
            *n += usize::from(flag);
        }
        let context = !flags[filter]
            || (!query.is_empty() && {
                let terms = format!(
                    "{} {} {} {} {} {} {} {}",
                    harness_driver_label(run.driver),
                    run.directory,
                    run.id,
                    run.model.as_deref().unwrap_or_default(),
                    run.native_id.as_deref().unwrap_or_default(),
                    activity
                        .and_then(|a| a.parent_session_id.as_deref())
                        .unwrap_or_default(),
                    run.host.as_deref().unwrap_or_default(),
                    run.effective_model.as_deref().unwrap_or_default()
                )
                .to_lowercase()
                .replace('\\', "/");
                !query.split_whitespace().all(|word| terms.contains(word))
            });
        if context && !parents.contains(run.id.as_str()) {
            continue;
        }
        if let Some(parent) = activity.and_then(|a| a.parent_run_id.as_deref()) {
            parents.insert(parent);
        }
        visible.push(Row {
            run,
            activity,
            context,
            expandable: filter == 0 && query.trim().is_empty() && parents.contains(run.id.as_str()),
        });
    }
    visible.reverse();
    (counts, visible)
}

impl RedcodeDesktop {
    pub(super) fn render_command_center(
        &self,
        snapshot: &HarnessSnapshot,
        a: &Appearance,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let filter = self.harness_control.filter;
        let query = self.harness_run_search.read(cx).value();
        let (counts, mut visible) = rows(snapshot, filter, &query);
        if filter == 0 && query.trim().is_empty() {
            fold_children(&mut visible, &self.harness_control.folded);
        }
        let gap = a.spatial().gap_sm();
        let mut buttons = div().flex().flex_wrap().gap(gap);
        for (idx, label) in FILTERS.iter().enumerate() {
            buttons = buttons.child(
                Button::new(a, ("run-filter", idx), format!("{label}  {}", counts[idx]))
                    .size(ControlSize::Sm)
                    .variant(if filter == idx {
                        ButtonVariant::Secondary
                    } else {
                        ButtonVariant::Ghost
                    })
                    .on_click(cx.listener(move |app, _, _, cx| {
                        app.harness_control.filter = idx;
                        app.harness_control.page_size = 0;
                        cx.notify();
                    })),
            );
        }
        let limit = self.harness_control.page_size.max(PAGE);
        let batch = &self.harness_control.batch;
        let selectable: Vec<_> = visible
            .iter()
            .take(limit)
            .filter(|row| !row.context && can_queue(row.run))
            .map(|row| row.run.id.clone())
            .collect();
        let mut controls = div().flex().flex_col().gap(gap);
        if !selectable.is_empty() {
            controls = controls.child(
                Button::new(a, "select-runs", "Select visible matches")
                    .size(ControlSize::Sm)
                    .disabled(batch.sending || self.harness_control.stale)
                    .variant(ButtonVariant::Ghost)
                    .on_click(cx.listener(move |app, _, _, cx| {
                        app.harness_control
                            .batch
                            .targets
                            .extend(selectable.iter().cloned());
                        cx.notify();
                    })),
            );
        }
        let count = batch.targets.len();
        if count > 0 {
            let mut targets = div()
                .id("harness-targets")
                .flex()
                .flex_col()
                .max_h(px(128.))
                .overflow_y_scroll();
            let paths: HashMap<_, _> = snapshot
                .runs
                .iter()
                .map(|r| (&r.id, &r.directory))
                .collect();
            for run in &batch.targets {
                let path = paths.get(run).map(|p| p.as_str()).unwrap_or("Unavailable");
                targets = targets.child(
                    Text::new(a, sanitize_text(&format!("{path} · {run}"))).role(TextRole::Caption),
                );
            }
            controls = controls.child(targets);
            if !batch.sending {
                let label = format!(
                    "Queue for {count} {}",
                    if count == 1 { "run" } else { "runs" }
                );
                controls = controls
                    .child(a.field(
                        "shared-instruction",
                        &self.harness_shared_input,
                        "Shared instruction",
                    ))
                    .child(
                        div()
                            .flex()
                            .gap(gap)
                            .child(
                                Button::new(a, "queue-selected", label)
                                    .variant(ButtonVariant::Primary)
                                    .size(ControlSize::Sm)
                                    .disabled(
                                        self.harness_control.stale
                                            || self
                                                .harness_shared_input
                                                .read(cx)
                                                .value()
                                                .trim()
                                                .is_empty(),
                                    )
                                    .on_click(cx.listener(|app, _, window, cx| {
                                        app.queue_for_selected(window, cx)
                                    })),
                            )
                            .child(
                                Button::new(a, "clear-selection", "Clear selection")
                                    .size(ControlSize::Sm)
                                    .variant(ButtonVariant::Ghost)
                                    .on_click(cx.listener(|app, _, w, cx| {
                                        app.harness_control.batch = Default::default();
                                        app.harness_shared_input
                                            .update(cx, |input, cx| input.set_value("", w, cx));
                                        cx.notify();
                                    })),
                            ),
                    );
            } else {
                controls = controls.child(Text::new(a, "Sending…"));
            }
        }
        if !batch.report.is_empty() {
            controls =
                controls.child(Text::new(a, sanitize_text(&batch.report)).role(TextRole::Caption));
        }
        let mut list = div()
            .id("command-center-list")
            .flex()
            .flex_col()
            .gap(gap)
            .max_h(px(320.))
            .overflow_y_scroll();
        for Row {
            run,
            activity,
            context,
            expandable,
        } in visible.iter().take(limit)
        {
            let id = run.id.clone();
            let selected = batch.targets.contains(&id);
            let target = id.clone();
            let chosen = self
                .harness_inspected_run
                .as_ref()
                .is_some_and(|(current, _)| current == &id);
            let tone = match run.state.as_str() {
                "running" | "starting" => Tone::Success,
                "failed" | "unknown" => Tone::Danger,
                "waiting" | "interrupted" => Tone::Warning,
                _ => Tone::Info,
            };
            let folded = *expandable && self.harness_control.folded.contains(&id);
            let toggle_id = id.clone();
            let label = activity
                .and_then(|a| a.decision.as_deref())
                .map(decision_label)
                .unwrap_or_else(|| {
                    if run.state == "ready" && activity.is_some_and(|a| a.waiting_on_task) {
                        "Waiting on tasks"
                    } else {
                        run.state.as_str()
                    }
                });
            let mut meta = Vec::new();
            if folded && let Some(kind) = activity.and_then(|a| a.descendant_decision.as_deref()) {
                meta.push(format!("Child · {}", decision_label(kind)));
            }
            if *context {
                meta.push("Parent".to_string());
            }
            if let Some(info) = activity {
                if info.requests > 0 {
                    meta.push(format!("Requests · {}", info.requests));
                }
                if info.active_tasks > 0 {
                    meta.push(format!("Live tasks · {}", info.active_tasks));
                }
                if info.active_descendants > 0 {
                    meta.push(format!("Active children · {}", info.active_descendants));
                }
            }
            if run.queued > 0 {
                meta.push(format!("Queued · {}", run.queued));
            }
            let prefix = if activity
                .is_some_and(|a| a.parent_run_id.is_some() || a.parent_session_id.is_some())
            {
                "↳ "
            } else {
                ""
            };
            let title = format!(
                "{prefix}{} · {}",
                sanitize_text(&directory_basename(&run.directory)),
                harness_driver_label(run.driver)
            );
            let detail = [
                run.model.as_deref().or(run.effective_model.as_deref()),
                Some(&run.id),
            ]
            .into_iter()
            .flatten()
            .collect::<Vec<_>>()
            .join(" · ");
            list = list.child(
                div()
                    .flex_none()
                    .flex()
                    .items_center()
                    .gap(gap)
                    .pl(px(activity.map_or(0, |item| item.depth.min(5)) as f32 * 12.))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .child(Text::new(a, title).role(TextRole::Body).medium(true))
                            .child(
                                Text::new(a, sanitize_text(&detail))
                                    .role(TextRole::Caption)
                                    .muted(true),
                            )
                            .when(!meta.is_empty(), |d| {
                                d.child(Text::new(a, meta.join("    ")).role(TextRole::Caption))
                            }),
                    )
                    .when(*expandable, |row| {
                        row.child(
                            Button::new(
                                a,
                                SharedString::from(format!("toggle-children-{id}")),
                                if folded {
                                    "Show children"
                                } else {
                                    "Hide children"
                                },
                            )
                            .size(ControlSize::Sm)
                            .variant(ButtonVariant::Ghost)
                            .on_click(cx.listener(
                                move |app, _, _, cx| {
                                    if !app.harness_control.folded.remove(&toggle_id) {
                                        app.harness_control.folded.insert(toggle_id.clone());
                                    }
                                    cx.notify();
                                },
                            )),
                        )
                    })
                    .child(Pill::new(a, label.to_owned()).tone(tone))
                    .child(
                        Checkbox::new(
                            a,
                            SharedString::from(format!("select-{id}")),
                            "Select",
                            if selected {
                                CheckboxState::Checked
                            } else {
                                CheckboxState::Unchecked
                            },
                        )
                        .disabled(batch.sending || (!selected && !can_queue(run)))
                        .on_change(cx.listener(
                            move |app, state, _, cx| {
                                let ids = &mut app.harness_control.batch.targets;
                                if *state == CheckboxState::Checked {
                                    ids.insert(target.clone());
                                } else {
                                    ids.remove(&target);
                                }
                                cx.notify();
                            },
                        )),
                    )
                    .child(
                        Button::new(a, SharedString::from(format!("inspect-{id}")), "Inspect")
                            .size(ControlSize::Sm)
                            .variant(if chosen {
                                ButtonVariant::Primary
                            } else {
                                ButtonVariant::Secondary
                            })
                            .on_click(cx.listener(move |app, _, window, cx| {
                                app.inspect_harness_run_action(id.clone(), window, cx)
                            })),
                    ),
            );
        }
        if visible.is_empty() {
            list = list.child(
                Text::new(
                    a,
                    if snapshot.runs.is_empty() {
                        "No external CLI sessions on this host yet."
                    } else {
                        "No matching runs."
                    },
                )
                .role(TextRole::Caption),
            );
        }
        if visible.len() > limit {
            list = list.child(
                Button::new(a, "more-runs", "Show more runs")
                    .size(ControlSize::Sm)
                    .on_click(cx.listener(move |app, _, _, cx| {
                        app.harness_control.page_size = limit + PAGE;
                        cx.notify();
                    })),
            );
        }
        Card::new(a)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(gap)
                    .child(buttons)
                    .child(a.field(
                        "harness-run-search",
                        &self.harness_run_search,
                        "Search by project, agent, model or ID",
                    ))
                    .when(self.harness_control.stale, |col| {
                        col.child(
                            Text::new(a, "Refresh failed. Showing the last available runs.")
                                .role(TextRole::Caption),
                        )
                    })
                    .child(controls)
                    .child(list),
            )
            .into_any_element()
    }

    fn queue_for_selected(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.harness_control.stale {
            return;
        }
        let text = self.harness_shared_input.read(cx).value().trim().to_owned();
        let jobs = self.harness_control.batch.prepare(&text);
        if jobs.is_empty() {
            return;
        }
        let allowed: HashSet<_> = self
            .harnesses
            .iter()
            .flat_map(|s| s.runs.iter())
            .filter(|run| can_queue(run))
            .map(|run| run.id.clone())
            .collect();
        let generation = self.generation;
        let client = self.client.clone();
        cx.notify();
        let task = self.runtime.spawn(async move {
            let mut errors = std::collections::BTreeMap::new();
            for group in jobs.chunks(crate::harness_control::PARALLEL_SENDS) {
                let mut pending = Vec::new();
                for (run, id) in group {
                    if !allowed.contains(run) {
                        errors.insert(run.clone(), "Run unavailable".to_owned());
                        continue;
                    }
                    let (api, target, key, body) =
                        (client.clone(), run.clone(), id.clone(), text.clone());
                    pending.push((
                        run.clone(),
                        tokio::spawn(async move {
                            api.prompt_harness_run(&target, &key, &body, "queue").await
                        }),
                    ));
                }
                for (run, result) in pending {
                    let reason = match result.await {
                        Ok(Ok(())) => continue,
                        Ok(Err(e)) => e.to_string(),
                        Err(e) => e.to_string(),
                    };
                    errors.insert(run, reason);
                }
            }
            errors
        });
        cx.spawn_in(window, async move |owner, cx| {
            let result = task.await;
            let _ = owner.update_in(cx, |app, w, cx| {
                if app.generation != generation {
                    return;
                }
                match result {
                    Ok(errors) => {
                        app.harness_control.batch.finish(errors);
                        if app.harness_control.batch.targets.is_empty() {
                            app.harness_shared_input
                                .update(cx, |field, cx| field.set_value("", w, cx));
                        }
                    }
                    Err(_) => {
                        app.harness_control.batch.sending = false;
                        app.harness_control.batch.report =
                            "Delivery interrupted. Check the runs before retrying.".to_owned();
                    }
                }
                app.load_agents_view_data(AgentsView::Harness, w, cx);
                if let Some((current, _)) = &app.harness_inspected_run {
                    app.inspect_harness_run_action(current.clone(), w, cx);
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(super) fn render_harness_output(
        &self,
        id: &str,
        detail: &Value,
        a: &Appearance,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        const BLOCK: usize = 128;
        let events = detail["events"]
            .as_array()
            .map(Vec::as_slice)
            .unwrap_or_default();
        let limit = self
            .harness_control
            .output_limit
            .get(id)
            .copied()
            .unwrap_or(BLOCK);
        let mut header = div()
            .flex()
            .items_center()
            .gap(a.spatial().gap_sm())
            .child(Eyebrow::new(a, "Harness output"));
        if events.len() > limit {
            let run = id.to_owned();
            header = header.child(
                Button::new(
                    a,
                    "harness-older",
                    format!("Show earlier ({})", events.len() - limit),
                )
                .size(ControlSize::Sm)
                .on_click(cx.listener(move |app, _, _, cx| {
                    app.harness_control
                        .output_limit
                        .insert(run.clone(), limit + BLOCK);
                    if let Some(handle) = app.harness_control.output.get(&run) {
                        handle.scroll_to_item(0);
                    }
                    cx.notify();
                })),
            );
        }
        let mut log = div()
            .id("harness-log")
            .flex()
            .flex_col()
            .min_w_0()
            .max_h(px(320.))
            .gap(a.spatial().gap_sm())
            .overflow_y_scroll();
        if let Some(handle) = self.harness_control.output.get(id) {
            log = log.track_scroll(handle);
            let bottom = handle.clone();
            header = header.child(
                Button::new(a, "harness-latest", "Latest")
                    .size(ControlSize::Sm)
                    .variant(ButtonVariant::Ghost)
                    .on_click(cx.listener(move |_, _, _, cx| {
                        bottom.scroll_to_bottom();
                        cx.notify();
                    })),
            );
        }
        for event in &events[events.len().saturating_sub(limit)..] {
            let kind = event["kind"].as_str().unwrap_or("activity");
            let text = sanitize_text(event["text"].as_str().unwrap_or_default());
            let status = event["tool"]["status"]
                .as_str()
                .map(|s| format!(" · {s}"))
                .unwrap_or_default();
            log = log.child(
                div()
                    .flex_none()
                    .w_full()
                    .child(Text::new(a, format!("{kind}{status} · {text}"))),
            );
        }
        div()
            .flex()
            .flex_col()
            .gap(a.spatial().gap_sm())
            .child(header)
            .child(log)
            .into_any_element()
    }

    pub(crate) fn sync_harness_questions(
        &mut self,
        run: &str,
        detail: &serde_json::Value,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let mut active = HashSet::new();
        let mut requests = HashSet::new();
        for request in detail["requests"].as_array().into_iter().flatten() {
            let Some(id) = request["id"].as_str() else {
                continue;
            };
            requests.insert(id);
            self.harness_control
                .declines
                .entry((run.to_owned(), id.to_owned()))
                .or_insert_with(|| {
                    cx.new(|cx| InputState::new(window, cx).placeholder("Optional reason"))
                });
            for question in request["questions"].as_array().into_iter().flatten() {
                let Some(key) = question["id"].as_str() else {
                    continue;
                };
                let address = (run.to_owned(), id.to_owned(), key.to_owned());
                active.insert(address.clone());
                self.harness_control
                    .answers
                    .entry(address)
                    .or_insert_with(|| {
                        cx.new(|cx| InputState::new(window, cx).placeholder("Your answer"))
                    });
            }
        }
        self.harness_control
            .answers
            .retain(|key, _| key.0 != run || active.contains(key));
        self.harness_control
            .declines
            .retain(|(owner, id), _| owner != run || requests.contains(id.as_str()));
    }

    pub(super) fn render_harness_questions(
        &self,
        run: &str,
        id: &str,
        request: &serde_json::Value,
        a: &Appearance,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let mut column = div().flex().flex_col().gap(a.spatial().gap_sm());
        let mut inputs = Vec::new();
        for (idx, question) in request["questions"]
            .as_array()
            .into_iter()
            .flatten()
            .enumerate()
        {
            let Some(key) = question["id"].as_str() else {
                continue;
            };
            let Some(input) =
                self.harness_control
                    .answers
                    .get(&(run.to_owned(), id.to_owned(), key.to_owned()))
            else {
                continue;
            };
            let label = sanitize_text(question["text"].as_str().unwrap_or("Question"));
            let mut options = div().flex().flex_wrap().gap(a.spatial().gap_sm());
            for (i, opt) in question["options"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|v| v.as_str())
                .enumerate()
            {
                let choice = opt.to_owned();
                let field = input.clone();
                options = options.child(
                    Button::new(
                        a,
                        SharedString::from(format!("option-{id}-{idx}-{i}")),
                        sanitize_text(opt),
                    )
                    .variant(ButtonVariant::Secondary)
                    .size(ControlSize::Sm)
                    .on_click(cx.listener(move |_, _, window, cx| {
                        field.update(cx, |s, cx| s.set_value(choice.clone(), window, cx))
                    })),
                );
            }
            column = column
                .child(Text::new(a, label))
                .child(options)
                .child(a.field(
                    SharedString::from(format!("answer-{id}-{idx}")),
                    input,
                    "Your answer",
                ));
            inputs.push((key.to_owned(), input.clone()));
        }
        let id = id.to_owned();
        let run = run.to_owned();
        column
            .child(
                Button::new(
                    a,
                    SharedString::from(format!("submit-{id}")),
                    "Submit answers",
                )
                .size(ControlSize::Sm)
                .disabled(inputs.is_empty() || self.harness_control.pending.contains(&run))
                .on_click(cx.listener(move |app, _, window, cx| {
                    if !app
                        .harness_inspected_run
                        .as_ref()
                        .is_some_and(|(selected, v)| {
                            selected == &run
                                && v["requests"]
                                    .as_array()
                                    .is_some_and(|all| all.iter().any(|req| req["id"] == id))
                        })
                    {
                        return;
                    }
                    let answers = inputs
                        .iter()
                        .map(|(key, field)| (key.clone(), field.read(cx).value().to_string()))
                        .collect::<std::collections::BTreeMap<_, _>>();
                    app.respond_harness_action(
                        run.clone(),
                        Some(serde_json::json!({"request":id,"allow":true,"answers":answers})),
                        window,
                        cx,
                    );
                })),
            )
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::{HarnessSnapshot, fold_children, rows};
    use crate::state::{AgentsView, Page};
    use reddb_design_system_gpui::gpui::test::TestWindowExt as _;
    use serde_json::json;
    use std::{
        io::{Read, Write},
        net::TcpListener,
        time::{Duration, Instant},
    };

    fn sample() -> HarnessSnapshot {
        serde_json::from_value(json!({
            "providers":[],
            "runs":[
                {"id":"worker-b","driver":"antigravity","directory":"D:/example","state":"waiting","queued":2},
                {"id":"standalone","driver":"claude","directory":"D:/elsewhere","state":"running"},
                {"id":"root-a","driver":"codex","directory":"D:/example","state":"ready"}
            ],
            "activity":[
                {"runID":"root-a","depth":0,"activeDescendants":1,"descendantDecision":"permission","requests":0,"activeTasks":0,"working":false},
                {"runID":"worker-b","parentRunID":"root-a","depth":1,"activeDescendants":0,"requests":1,"activeTasks":0,"working":false},
                {"runID":"standalone","depth":0,"activeDescendants":0,"requests":0,"activeTasks":1,"working":true}
            ]
        })).unwrap()
    }

    #[test]
    fn filtered_delegations_keep_their_ancestors_and_older_hosts_still_open() {
        let mut snap = sample();
        let (_, mut all) = rows(&snap, 0, "");
        assert!(all[0].expandable);
        fold_children(&mut all, &["root-a".to_string()].into());
        assert_eq!(
            all.iter()
                .map(|row| row.run.id.as_str())
                .collect::<Vec<_>>(),
            ["root-a", "standalone"]
        );
        assert_eq!(
            all[0].activity.unwrap().descendant_decision.as_deref(),
            Some("permission")
        );
        let (counts, items) = rows(&snap, 2, "worker antigravity");
        assert_eq!(counts, [3, 1, 1, 1, 0]);
        assert_eq!(items.len(), 2);
        assert!(items[0].context);
        assert_eq!(items[0].run.id, "root-a");
        assert_eq!(items[1].run.id, "worker-b");
        assert_eq!(rows(&snap, 3, "").1.len(), 2);
        snap.activity.clear();
        assert_eq!(rows(&snap, 0, "D:\\example").1.len(), 2);
        assert_eq!(rows(&snap, 1, "").1[0].run.id, "standalone");
    }

    #[test]
    fn switching_runs_preserves_answer_fields_and_the_utf8_caret_until_resolution() {
        let (mut app, handle, entity) = crate::tests_headless::open_headless_desktop();
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let endpoint = redcode_client::Endpoint::new(
            format!("http://{}", listener.local_addr().unwrap()),
            None,
        );
        let orders = ["worker-b", "root-a", "worker-b", "worker-b"];
        let http = std::thread::spawn(move || {
            for (index, id) in orders.iter().enumerate() {
                let (mut conn, _) = listener.accept().unwrap();
                conn.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
                let mut buffer = [0; 4096];
                let mut request = Vec::new();
                while !request.windows(4).any(|p| p == b"\r\n\r\n") {
                    let size = conn.read(&mut buffer).unwrap();
                    assert!(size > 0 && request.len() < 16384);
                    request.extend_from_slice(&buffer[..size]);
                }
                assert!(
                    String::from_utf8_lossy(&request)
                        .starts_with(&format!("GET /api/harness/runs/{id} "))
                );
                let snap = sample();
                let mut run = snap.runs.into_iter().find(|r| r.id == *id).unwrap();
                run.state = "ready".into();
                let questions = json!([{"id":"same","kind":"question","title":"Choose settings","detail":"",
                    "questions":[{"id":"mode","text":"Which mode?","options":["Small","Large"]},{"id":"notes","text":"Notes","options":[]}]}]);
                let body=json!({"run":run,"requests":if index==3{json!([])}else{questions},"events":[],"tasks":[]}).to_string();
                write!(conn,"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",body.len()).unwrap();
            }
        });
        app.update_window(handle, |_, _, cx| {
            entity.update(cx, |desktop, cx| {
                desktop.client = redcode_client::RedcodeClient::new(endpoint);
                desktop.page = Page::Harnesses;
                desktop.agents_view = AgentsView::Harness;
                desktop.harnesses = Some(sample());
                desktop.sync_keep_awake();
                assert!(desktop.keep_awake.is_active());
                desktop.harnesses.as_mut().unwrap().activity.pop();
                desktop
                    .harnesses
                    .as_mut()
                    .unwrap()
                    .runs
                    .retain(|r| r.id != "standalone");
                desktop.sync_keep_awake();
                assert!(!desktop.keep_awake.is_active());
                desktop.harnesses = Some(sample());
                cx.notify();
            })
        })
        .unwrap();
        for (step, id) in orders.iter().enumerate() {
            app.update_window(handle, |_, window, cx| {
                entity.update(cx, |desktop, cx| {
                    desktop.inspect_harness_run_action(id.to_string(), window, cx);
                })
            })
            .unwrap();
            let until = Instant::now() + Duration::from_secs(18);
            loop {
                app.run_until_parked();
                if app.update(|cx| {
                    entity
                        .read(cx)
                        .harness_inspected_run
                        .as_ref()
                        .is_some_and(|(loaded, v)| {
                            loaded == id && (step != 3 || v["requests"] == json!([]))
                        })
                }) {
                    break;
                }
                assert!(Instant::now() < until, "failed to load run {id}");
                std::thread::sleep(Duration::from_millis(3));
            }
            app.update_window(handle, |_, window, cx| {
                window.render_frame(cx);
                entity.update(cx, |desktop, cx| {
                    let key = (id.to_string(), "same".to_owned(), "notes".to_owned());
                    let field = &desktop.harness_followup_input;
                    if step == 3 {
                        assert!(!desktop.harness_control.answers.contains_key(&key));
                        assert!(
                            !desktop
                                .harness_control
                                .declines
                                .contains_key(&(id.to_string(), "same".to_owned()))
                        );
                        return;
                    }
                    let decline = desktop.harness_control.declines
                        [&(id.to_string(), "same".to_owned())]
                        .clone();
                    let answer = desktop.harness_control.answers[&key].clone();
                    if step == 2 {
                        assert_eq!(decline.read(cx).value().as_ref(), "Please explain");
                        assert_eq!(answer.read(cx).value().as_ref(), "Keep my answer");
                        assert_eq!(field.read(cx).value().as_ref(), "🚀 Review");
                        assert_eq!(field.read(cx).selected_range(), 4..4);
                    } else {
                        assert_eq!(answer.read(cx).value().as_ref(), "");
                        assert_eq!(decline.read(cx).value().as_ref(), "");
                        decline.update(cx, |s, cx| s.set_value("Please explain", window, cx));
                        assert_eq!(field.read(cx).value().as_ref(), "");
                        answer.update(cx, |s, cx| s.set_value("Keep my answer", window, cx));
                        field.update(cx, |s, cx| {
                            s.set_value(
                                if step == 0 {
                                    "🚀 Review"
                                } else {
                                    "Another draft"
                                },
                                window,
                                cx,
                            );
                            s.set_selected_range(4..4, cx);
                        });
                    }
                });
            })
            .unwrap();
        }
        http.join().unwrap();
    }

    #[test]
    fn partial_delivery_retries_the_same_instruction_only_on_the_failed_host_run() {
        use std::io::{BufRead, BufReader};
        let (mut app, handle, entity) = crate::tests_headless::open_headless_desktop();
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let endpoint = redcode_client::Endpoint::new(
            format!("http://{}", listener.local_addr().unwrap()),
            None,
        );
        let http = std::thread::spawn(move || {
            let mut sent = Vec::new();
            for _ in 0..5 {
                let (mut conn, _) = listener.accept().unwrap();
                conn.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
                let mut reader = BufReader::new(&conn);
                let mut request = String::new();
                reader.read_line(&mut request).unwrap();
                let mut len = 0;
                loop {
                    let mut header = String::new();
                    assert!(reader.read_line(&mut header).unwrap() > 0);
                    if header == "\r\n" {
                        break;
                    }
                    if let Some(value) = header.to_ascii_lowercase().strip_prefix("content-length:")
                    {
                        len = value.trim().parse().unwrap();
                    }
                }
                let mut status = "200 OK";
                let body = if request.starts_with("GET /api/harness ") {
                    serde_json::to_string(&sample()).unwrap()
                } else {
                    let mut buf = vec![0; len];
                    reader.read_exact(&mut buf).unwrap();
                    let value: serde_json::Value = serde_json::from_slice(&buf).unwrap();
                    assert_eq!(value["delivery"], "queue");
                    assert_eq!(value["text"], "Check tests");
                    assert!(request.starts_with("POST /api/harness/runs/"));
                    if request.contains("/worker-b/") && sent.len() < 2 {
                        status = "409 Conflict";
                    }
                    sent.push((request, value["id"].as_str().unwrap().to_owned()));
                    "{}".to_owned()
                };
                write!(conn,"HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",body.len()).unwrap();
            }
            sent
        });
        app.update_window(handle, |_, w, cx| {
            entity.update(cx, |desktop, cx| {
                desktop.client = redcode_client::RedcodeClient::new(endpoint);
                desktop.page = Page::Harnesses;
                desktop.agents_view = AgentsView::Harness;
                desktop.harnesses = Some(sample());
                desktop
                    .harness_control
                    .batch
                    .targets
                    .extend(["root-a".into(), "worker-b".into()]);
                desktop
                    .harness_shared_input
                    .update(cx, |s, cx| s.set_value("Check tests", w, cx));
            })
        })
        .unwrap();
        for pass in 0..2 {
            let poll = app
                .update_window(handle, |_, w, cx| {
                    entity.update(cx, |desktop, cx| {
                        let before = desktop.harness_control.poll;
                        desktop.queue_for_selected(w, cx);
                        desktop.queue_for_selected(w, cx);
                        before
                    })
                })
                .unwrap();
            let until = Instant::now() + Duration::from_secs(15);
            loop {
                app.run_until_parked();
                if app.update(|cx| entity.read(cx).harness_control.poll >= poll + 2) {
                    break;
                }
                assert!(Instant::now() < until, "batch did not refresh");
                std::thread::sleep(Duration::from_millis(3));
            }
            app.update_window(handle, |_, w, cx| {
                w.render_frame(cx);
                let state = &entity.read(cx).harness_control.batch;
                assert!(!state.sending);
                if pass == 0 {
                    assert_eq!(state.targets.iter().collect::<Vec<_>>(), vec!["worker-b"])
                } else {
                    assert!(state.targets.is_empty())
                }
            })
            .unwrap();
        }
        let calls = http.join().unwrap();
        assert_eq!(calls.len(), 3);
        let repeated = calls
            .iter()
            .filter(|(path, _)| path.contains("/worker-b/"))
            .collect::<Vec<_>>();
        assert_eq!(repeated.len(), 2);
        assert_eq!(repeated[0].1, repeated[1].1);
    }
}
