//! Rune controls with the shared compact spatial scale and light/dark palettes.
use super::*;
use kit::{BODY, CAPTION, CONTROL, EDGE, GAP, INSET, RADIUS};
use opencode_ui::focus::FocusExt;
use rune::Color;
pub(super) fn tone(p: &Pal, pair: [&str; 2], fallback: Color) -> Color {
    if p.forced {
        return fallback;
    }
    rune::color::hex(pair[p.dark as usize]).unwrap_or(fallback)
}
fn label(content: impl Into<String>, size: f32, weight: f32, color: Color) -> El {
    text(content.into())
        .font(TextStyle::new(size, weight).lh((size * 1.4).ceil()))
        .color(color)
        .shrink()
        .min_w(0.)
        .truncate()
}
pub(super) fn detail(p: &Pal, content: impl Into<String>) -> El {
    label(content, CAPTION, 440., tone(p, kit::MUTED, p.faint))
}
pub(super) fn button(
    p: &Pal,
    key: impl Into<String>,
    name: impl Into<String>,
    selected: bool,
    press: impl Fn(&mut App, &mut Tx) + 'static,
) -> El {
    let variant = if selected {
        rune_kit::ButtonVariant::Neutral
    } else {
        rune_kit::ButtonVariant::Ghost
    };
    widgets::button(name.into(), variant)
        .on_press(press)
        .build(&opencode_ui::palette::kit(p))
        .key(key.into())
}
fn navigation(p: &Pal, h: &Hub) -> El {
    let mut nav = col()
        .key("agents-nav-items")
        .w_full()
        .gap(GAP)
        .px(INSET)
        .pb(INSET);
    for (i, view) in View::ALL.into_iter().enumerate() {
        let group = match i {
            0 => "Execution",
            6 => "Workspaces",
            9 => "Infrastructure",
            _ => "",
        };
        if !group.is_empty() {
            nav = nav.child(
                detail(p, group)
                    .key(group)
                    .mt(INSET + GAP)
                    .mb(GAP)
                    .ml(INSET),
            );
        }
        let active = view == h.section;
        let mut tab = row()
            .key(format!("agents-nav-{}", view.id()))
            .role("button")
            .label(view.label())
            .w_full()
            .h(CONTROL + GAP)
            .px(INSET)
            .center_y()
            .radius(RADIUS)
            .focus_inset(p)
            .hover(tone(p, kit::HOVER, p.hover))
            .press(p.pressed)
            .on_press(move |s: &mut App, tx: &mut Tx| select(s, view, tx))
            .child(label(
                view.label(),
                BODY,
                if active { 600. } else { 450. },
                p.text,
            ));
        if active {
            tab = tab.fill(tone(p, kit::SELECTED, p.pressed));
        }
        nav = nav.child(tab);
    }
    scroller("agents-nav-scroll").build::<App>(p, col().w_full().grow(1.).min_h(0.).shrink(), nav)
}

fn input(
    p: &Pal,
    field: &TextEdit,
    key: &'static str,
    name: &'static str,
    index: Option<usize>,
) -> El {
    let edit = dlg::compact_search_field(field, p, key, name)
        .label_static(name)
        .on_edit_opt(move |s: &mut App| {
            let h = change(s);
            match index {
                Some(i) => h.decision.as_mut()?.fields.get_mut(i),
                None => h.filters.get_mut(&h.section).map(|f| &mut f.text),
            }
        })
        .on_input_change(move |s: &mut App, tx: &mut Tx| {
            let h = change(s);
            if index.is_none() {
                h.filters.entry(h.section).or_default().limit = PAGE;
                tx.scroll_to_instant("agents-scroll", 0., 0.);
            }
            tx.instant();
        });
    dlg::compact_search_row(
        key,
        dlg::COMPACT_SEARCH_ROW,
        if index.is_none() {
            dlg::compact_search_icon(p)
        } else {
            rune::el()
        },
        edit,
        None,
    )
    .w_full()
    .radius(RADIUS)
    .fill(tone(p, kit::SELECTED, p.hover))
}

fn actions(p: &Pal, key: &str, items: &[(&'static str, Action)], target: &str) -> El {
    let mut line = row()
        .key(format!("{key}-actions"))
        .center_y()
        .gap(GAP)
        .w_full()
        .flex_wrap();
    for (i, (name, action)) in items.iter().enumerate() {
        let (action, target) = (action.clone(), target.to_owned());
        line = line.child(button(
            p,
            format!("{key}-action-{i}"),
            *name,
            false,
            move |s, tx| act(s, action.clone(), target.clone(), tx),
        ));
    }
    line
}
fn metrics(p: &Pal, h: &Hub, width: f32) -> El {
    let mut tiles = col()
        .key("agents-summary")
        .gap(1.)
        .w_full()
        .radius(RADIUS)
        .fill(tone(p, kit::BORDER, p.border))
        .clip_soft(0.);
    let columns = if width < 490. { 2 } else { 4 };
    for (i, chunk) in h.report.cards.chunks(columns).enumerate() {
        let mut line = row().key(format!("metrics-{i}")).gap(1.).w_full();
        for (name, value) in chunk {
            line = line.child(
                col()
                    .key(*name)
                    .w(0.)
                    .grow(1.)
                    .min_w(0.)
                    .px(INSET)
                    .py(INSET)
                    .fill(tone(p, kit::RAISED, p.bg_deep))
                    .child(detail(p, *name))
                    .child(label(value.clone(), BODY + GAP, 620., p.text)),
            );
        }
        tiles = tiles.child(line);
    }
    tiles
}
fn question_fields(p: &Pal, d: &Decision, question: &forms::Question, mut block: El) -> El {
    let state = question.project(&d.draft, |i| d.fields[i].text.to_string());
    for i in state.visible {
        let field = &question.fields[i];
        let name = clean(&field.label);
        let title = if field.required {
            format!("{name} *")
        } else {
            name.clone()
        };
        let mut item = col()
            .key(format!("agents-question-{i}"))
            .w_full()
            .gap(GAP)
            .child(
                text(title)
                    .font(widgets::BODY)
                    .color(p.text)
                    .w_full()
                    .wrap(),
            );
        if !field.description.is_empty() {
            item = item.child(
                text(clean(&field.description))
                    .font(widgets::BODY)
                    .color(p.muted)
                    .w_full()
                    .wrap(),
            );
        }
        let choices = field.buttons();
        if !choices.is_empty() {
            let mut row = row()
                .key(format!("agents-choices-{i}"))
                .w_full()
                .flex_wrap()
                .gap(GAP);
            for (j, (value, label)) in choices.into_iter().enumerate() {
                let picked = field.checked(&d.draft, &value)
                    && (field.kind != forms::Kind::Text || d.fields[i].text.trim().is_empty());
                row = row.child(button(
                    p,
                    format!("agents-option-{i}-{j}"),
                    if picked {
                        format!("✓ {}", clean(&label))
                    } else {
                        clean(&label)
                    },
                    picked,
                    move |s, tx| {
                        if super::state(s).sending {
                            return;
                        }
                        let h = change(s);
                        let Some(d) = h.decision.as_mut() else { return };
                        let Some(f) = d.operation.question.as_ref().and_then(|q| q.fields.get(i))
                        else {
                            return;
                        };
                        if f.kind == forms::Kind::Text && !d.fields[i].text.is_empty() {
                            d.fields[i] = TextEdit::new("");
                            d.draft.selected.remove(&f.key);
                        }
                        f.choose(&mut d.draft, value.clone());
                        h.notice.clear();
                        tx.instant();
                    },
                ));
            }
            item = item.child(row);
        }
        if field.input() {
            let id = if i == 0 {
                "agents-field-one".to_string()
            } else {
                format!("agents-answer-{i}")
            };
            let hint = if field.custom && !field.choices.is_empty() {
                "Other answer".to_owned()
            } else {
                name.clone()
            };
            let edit = opencode_ui::style::field(&d.fields[i], widgets::BODY)
                .key(id)
                .label(name)
                .single_line()
                .w_full()
                .min_w(0.)
                .h(CONTROL + GAP)
                .px(INSET)
                .radius(RADIUS)
                .fill(tone(p, kit::SELECTED, p.hover))
                .color(p.text)
                .placeholder(hint, p.faint)
                .caret(p.text, p.selection)
                .selection_style(p.field_selection)
                .on_edit_opt(move |s: &mut App| change(s).decision.as_mut()?.fields.get_mut(i))
                .on_input_change(|s: &mut App, tx: &mut Tx| {
                    change(s).notice.clear();
                    tx.instant();
                });
            item = item.child(edit);
        }
        block = block.child(item);
    }
    block
}

fn decision(p: &Pal, d: &Decision, sending: bool) -> El {
    let mut block = col()
        .key("agents-confirmation")
        .w_full()
        .gap(INSET)
        .px(INSET)
        .py(INSET)
        .radius(RADIUS)
        .border(1., tone(p, kit::BORDER, p.border))
        .child(
            label(
                if d.operation.trigger().is_some() {
                    "Create automation".to_owned()
                } else {
                    format!("{}?", d.operation.label)
                },
                BODY,
                600.,
                p.text,
            )
            .key("decision-label"),
        )
        .child(
            text(d.target.clone())
                .key("decision-target")
                .font(widgets::BODY)
                .color(p.muted)
                .w_full()
                .wrap(),
        );
    if sending {
        return block.child(detail(p, "Submitting…").key("decision-sending"));
    }
    if let Some(question) = &d.operation.question {
        block = question_fields(p, d, question, block);
    } else {
        if let Some(current) = d.operation.trigger() {
            let mut tabs = row()
                .key("agents-schedule-type")
                .w_full()
                .flex_wrap()
                .gap(GAP);
            for (i, t) in Trigger::ALL.into_iter().enumerate() {
                tabs = tabs.child(button(
                    p,
                    format!("agents-trigger-{i}"),
                    t.label(),
                    current == t,
                    move |s, tx| {
                        let h = change(s);
                        if h.sending {
                            return;
                        }
                        if let Some(d) = h.decision.as_mut()
                            && d.operation.trigger() != Some(t)
                        {
                            d.operation.set_trigger(t);
                            let old = std::mem::replace(&mut d.fields, d.operation.inputs());
                            for (i, field) in old.into_iter().enumerate() {
                                if i == 0 || i == 2 {
                                    d.fields[i] = field;
                                }
                            }
                            h.notice.clear();
                            tx.instant();
                        }
                    },
                ));
            }
            block = block.child(tabs);
        }
        if let Some(recipe) = &d.operation.editor {
            let mut tabs = row().key("recipe-backends").gap(GAP).flex_wrap();
            for (key, label, compose) in [
                ("recipe-commands", "Commands", false),
                ("recipe-compose", "Compose", true),
            ] {
                tabs = tabs.child(button(
                    p,
                    key,
                    label,
                    recipe.compose == compose,
                    move |s, tx| {
                        if let Some(r) = change(s)
                            .decision
                            .as_mut()
                            .and_then(|d| d.operation.editor.as_mut())
                        {
                            Arc::make_mut(r).compose = compose;
                            tx.instant();
                        }
                    },
                ));
            }
            block = block.child(tabs).child(
                detail(
                    p,
                    if recipe.revision == 0 {
                        "Vault names only. Saving does not run commands.".into()
                    } else {
                        format!(
                            "{} · Revision {} · Vault names only",
                            recipe.fields[0], recipe.revision
                        )
                    },
                )
                .key("recipe-info"),
            );
        }
        for (i, name) in d.operation.fields().iter().enumerate() {
            if d.operation.editor.as_ref().is_some_and(|r| !r.visible(i)) {
                continue;
            }
            let key = [
                "agents-field-one",
                "agents-field-two",
                "agents-field-three",
                "agents-field-zone",
                "agents-field-days",
                "agents-field-stop",
                "agents-field-validate",
                "agents-field-timeout",
                "agents-field-bindings",
            ][i];
            if d.operation.trigger().is_some()
                || d.operation.editor.is_some()
                || d.operation.path.starts_with("/api/harness/")
                || d.operation.is_plan()
            {
                block = block.child(detail(p, *name).key(format!("agents-label-{i}")));
            }
            block = block.child(input(p, &d.fields[i], key, name, Some(i)));
        }
        if d.operation.trigger().is_some_and(|t| t != Trigger::Event) {
            block = block.child(input(
                p,
                &d.fields[5],
                "agents-field-condition",
                "Only while this process runs (optional)",
                Some(5),
            ));
        }
    }
    block.child(
        row()
            .key("decision-actions")
            .center_y()
            .gap(GAP)
            .child(button(
                p,
                "agents-confirm",
                if d.operation.is_plan() {
                    "Preview plan"
                } else if d.operation.editor.is_some() {
                    "Save recipe"
                } else {
                    "Confirm"
                },
                true,
                submit,
            ))
            .child(button(p, "agents-cancel", "Cancel", false, |s, tx| {
                let h = change(s);
                h.decision = None;
                h.notice.clear();
                tx.instant();
            })),
    )
}
fn entry(p: &Pal, item: &Entry, i: usize, width: f32, choosing: bool) -> El {
    let key = format!("agents-item-{i}");
    let status = label(
        &item.status,
        CAPTION,
        540.,
        if item.attention {
            p.text
        } else {
            tone(p, kit::MUTED, p.faint)
        },
    );
    let title = label(&item.title, BODY, 560., p.text).help(item.title.clone());
    let mut block = col()
        .key(key.clone())
        .w_full()
        .gap(GAP)
        .px(INSET)
        .py(INSET)
        .radius(RADIUS)
        .fill(tone(p, kit::RAISED, p.bg_deep));
    block = if width < 400. {
        block.child(title).child(status)
    } else {
        block.child(
            row()
                .w_full()
                .center_y()
                .gap(INSET)
                .child(title)
                .child(spacer())
                .child(status),
        )
    };
    block = block.child(detail(p, &item.detail).help(item.detail.clone()));
    if let Some(used) = item.percent {
        let meter = rune::Shape::new()
            .view_box(100., 4.)
            .rect([0., 0., 100., 4.], p.bg_deep)
            .rect(
                [0., 0., used.clamp(0., 100.) as f32, 4.],
                if item.attention { p.text } else { p.faint },
            );
        block = block.child(rune::el().w_full().h(4.).shape(meter));
    }
    if !item.actions.is_empty() {
        let choice;
        let items = if choosing {
            choice = item
                .actions
                .iter()
                .filter(|(_, a)| matches!(a, Action::Scope(_)))
                .map(|(_, a)| ("Use session", a.clone()))
                .collect::<Vec<_>>();
            &choice
        } else {
            &item.actions
        };
        block = block.child(actions(
            p,
            &key,
            items,
            &format!("{} · {}", item.title, item.detail),
        ));
    }
    block
}
fn content(s: &App, p: &Pal, width: f32) -> El {
    let h = state(s);
    let report = &h.report;
    let mut list = col()
        .key(format!("agents-data-{}", h.section.id()))
        .w_full()
        .gap(INSET)
        .pb(INSET);
    if let Some(destination) = h.choosing {
        list = list.child(detail(
            p,
            format!("Choose a session for {}", destination.label()),
        ));
    }
    if !h.notice.is_empty() {
        list = list.child(
            label(&h.notice, BODY, 500., p.text)
                .key("agents-notice")
                .help(h.notice.clone()),
        );
    }
    if let Some(d) = &h.decision {
        return list.child(decision(p, d, h.sending));
    }
    if !report.errors.is_empty() {
        let message = format!("Unavailable · {}", report.errors.join(", "));
        list = list.child(
            label(&message, BODY, 520., p.text)
                .key("agents-error")
                .help(message.clone()),
        );
    }
    if h.section == View::Usage {
        let mut tabs = row().key("agents-usage-tabs").gap(GAP).w_full().flex_wrap();
        for (key, name, limits) in [
            ("agents-overview", "Overview", false),
            ("agents-limits", "Limits", true),
        ] {
            tabs = tabs.child(button(p, key, name, h.limits == limits, move |s, tx| {
                let h = change(s);
                if h.limits == limits && h.limit_target.is_none() {
                    return;
                }
                usage_tab(h, limits);
                load_view(s, tx, true);
                tx.scroll_to_instant("agents-scroll", 0., 0.);
            }));
        }
        list = list.child(tabs);
    }
    if h.section == View::Usage && !h.limits {
        let mut periods = row().key("agents-periods").gap(GAP).w_full().flex_wrap();
        for (name, days) in history::PERIODS {
            periods = periods.child(button(
                p,
                format!("agents-period-{days}"),
                name,
                h.days == days,
                move |s, tx| {
                    change(s).days = days;
                    load_view(s, tx, true);
                },
            ));
        }
        list = list.child(periods);
    }
    if !report.cards.is_empty() {
        list = list.child(metrics(p, h, width));
    }
    if matches!(h.section, View::Usage | View::Hosts)
        && let Some(panel) = charts::render(p, h, width)
    {
        list = list.child(panel);
    }
    if let Some(mix) = report.token_mix {
        list = list.child(charts::token_mix(p, mix));
    }
    let fleet = h.section == View::Sessions && h.choosing.is_none();
    if fleet {
        list = list.child(fleet::toolbar(p, h, s));
        if h.bulk.review.is_some() {
            return list;
        }
    }
    if !report.tools.is_empty() && !(fleet && h.picking) {
        let target = h
            .scope
            .as_ref()
            .filter(|_| {
                matches!(
                    h.section,
                    View::Tasks | View::Automations | View::Worktrees | View::ProjectEnvironments
                )
            })
            .map(|c| format!("{} · {}", c.title, c.dir))
            .unwrap_or_else(|| "Connected server".into());
        list = list.child(actions(p, "agents-tools", &report.tools, &target));
    }
    if h.run_history.is_some() {
        for (i, item) in report.entries.iter().enumerate() {
            list = list.child(entry(p, item, i, width, false));
        }
        if report.entries.is_empty() && h.ticket.is_none() && report.errors.is_empty() {
            list = list.child(detail(p, report.empty));
        }
        return list;
    }
    let Some(filter) = h.filters.get(&h.section) else {
        return list;
    };
    let terms = filter.text.text.to_lowercase();
    let words = terms.split_whitespace().collect::<Vec<_>>();
    let mut count = 0;
    for (i, item) in report.entries.iter().enumerate() {
        if (filter.attention && !item.attention) || !words.iter().all(|w| item.index.contains(w)) {
            continue;
        }
        count += 1;
        if count <= filter.limit {
            if fleet && h.picking {
                if let Some(id) = fleet::id(item) {
                    let selected = h.bulk.ids.contains(&id);
                    list = list.child(button(
                        p,
                        format!("agents-pick-{i}"),
                        format!("{}   ·   {}", item.title, item.status),
                        selected,
                        move |s, tx| {
                            change(s).bulk.toggle(&id);
                            tx.instant();
                        },
                    ));
                }
            } else {
                list = list.child(entry(p, item, i, width, h.choosing.is_some()));
            }
        }
    }
    if count > filter.limit {
        list = list.child(button(
            p,
            "agents-more",
            format!("Show more · {} of {count}", filter.limit),
            true,
            |s, tx| {
                let h = change(s);
                h.filters.entry(h.section).or_default().limit += PAGE;
                tx.instant();
            },
        ));
    } else if count == 0 && report.errors.is_empty() && h.server.is_some() {
        let msg = if h.ticket.is_some() {
            "Loading…"
        } else if !report.entries.is_empty() {
            "No matching results."
        } else {
            report.empty
        };
        list = list.child(detail(p, msg).key("agents-empty"));
    }
    if let Some((diff, pages)) = &report.patch {
        let (part, next) = pages.view(diff);
        let mut header = row()
            .key("plan-pages")
            .center_y()
            .gap(GAP)
            .child(detail(p, format!("Agent Review · {}", pages.number())));
        for (key, name, offset) in [("plan-prev", "Previous", None), ("plan-next", "Next", next)] {
            if (key == "plan-prev" && pages.number() == 1) || (key == "plan-next" && next.is_none())
            {
                continue;
            }
            header = header.child(button(p, key, name, false, move |s, tx| {
                if let Some((_, pages)) = &mut change(s).report.patch {
                    pages.turn(offset);
                }
                tx.instant();
            }));
        }
        list = list.child(header);
        if diff.is_empty() {
            list = list.child(detail(p, "No file changes."));
        }
        for (i, line) in part.lines().enumerate() {
            list = list.child(
                label(line, BODY, 440., p.text)
                    .key(format!("plan-line-{i}"))
                    .help(line.to_owned()),
            );
        }
    }
    list
}
pub(super) fn render(s: &App, p: &Pal, width: f32) -> El {
    let h = state(s);
    let compact = width < 720.;
    let nav_width = CONTROL * 6. + INSET * 2.;
    let inset = if compact { INSET } else { INSET * 2. };
    let inner = (width - if compact { 0. } else { nav_width } - 2. * inset).max(120.);
    let mut root = row()
        .key("agents-workspace")
        .w_full()
        .grow(1.)
        .min_h(0.)
        .min_w(0.);
    if !compact || h.menu {
        let mut menu =
            col()
                .key("agents-nav")
                .h_full()
                .min_h(0.)
                .fill(tone(p, kit::NAVIGATION, p.bg_deep));
        if compact {
            menu = menu.w_full().child(button(
                p,
                "agents-back",
                "Back to workspace",
                false,
                |s, tx| {
                    change(s).menu = false;
                    tx.instant();
                },
            ));
        } else {
            menu = menu.w(nav_width);
        }
        root = root.child(menu.child(navigation(p, h)));
        if compact {
            return root;
        }
    }
    let mut head = row()
        .key("agents-header")
        .center_y()
        .w_full()
        .gap(GAP)
        .min_h(EDGE);
    if compact {
        head = head.child(button(p, "agents-areas", "Areas", true, |s, tx| {
            change(s).menu = true;
            tx.instant();
        }));
    }
    if inner > 365. {
        head = head.child(label(h.section.label(), BODY + 2. * GAP, 620., p.text));
    }
    head = head.child(spacer()).child(button(
        p,
        "agents-refresh",
        if h.ticket.is_some() {
            "Loading…"
        } else {
            "Refresh"
        },
        false,
        |s, tx| {
            if state(s).ticket.is_none() && state(s).decision.is_none() {
                change(s).notice.clear();
                load_view(s, tx, false);
            }
        },
    ));
    let mut page = col()
        .key("agents-page")
        .h_full()
        .grow(1.)
        .shrink()
        .min_w(0.)
        .min_h(0.)
        .gap(INSET)
        .px(inset)
        .py(INSET)
        .child(head);
    if inner <= 365. {
        page = page.child(label(h.section.label(), BODY + GAP, 620., p.text));
    }
    if !current(s) {
        return root.child(page.child(detail(p, "Switching server…")));
    }
    if matches!(
        h.section,
        View::Tasks | View::Worktrees | View::ProjectEnvironments | View::Automations
    ) && let Some(c) = &h.scope
    {
        page = page.child(
            detail(p, format!("{} · {}", c.title, c.dir))
                .key("agents-scope")
                .help(c.dir.clone()),
        );
    }
    if let Some(filter) = h.filters.get(&h.section)
        && h.decision.is_none()
    {
        let mut bar = row()
            .key("agents-filter-bar")
            .w_full()
            .gap(GAP)
            .center_y()
            .child(col().grow(1.).shrink().min_w(0.).child(input(
                p,
                &filter.text,
                "agents-query",
                "Filter results",
                None,
            )));
        if matches!(
            h.section,
            View::Sessions | View::Harness | View::Tasks | View::Servers | View::Environments
        ) {
            bar = bar.child(button(
                p,
                "agents-attention",
                "Needs attention",
                filter.attention,
                |s, tx| {
                    let h = change(s);
                    let f = h.filters.entry(h.section).or_default();
                    f.attention = !f.attention;
                    f.limit = PAGE;
                    tx.scroll_to_instant("agents-scroll", 0., 0.);
                    tx.instant();
                },
            ));
        }
        page = page.child(bar);
    }
    root.child(page.child(scroller("agents-scroll").build::<App>(
        p,
        col().w_full().grow(1.).shrink().min_h(0.),
        content(s, p, inner),
    )))
}
