//! Native Rune charts use the series palette generated from the same kit as Home.
use super::*;
use controls::{button, detail, tone};
use kit::{GAP, INSET, RADIUS};
#[allow(dead_code)]
#[path = "../view/home/home_tokens.rs"]
mod palette;

pub(super) fn token_mix(p: &Pal, values: [f64; 5]) -> El {
    let total = values.iter().sum::<f64>().max(1.);
    let mut strip = rune::Shape::new().view_box(100., 6.);
    let mut legend = row().w_full().gap(INSET).flex_wrap();
    let mut x = 0.;
    for ((label, v), role) in ["Input", "Output", "Reasoning", "Cache read", "Cache write"]
        .into_iter()
        .zip(values)
        .zip([1, 2, 3, 4, 0])
    {
        let color = if p.forced {
            p.text
        } else {
            rune::color::hex(if p.dark {
                palette::DARK[role]
            } else {
                palette::LIGHT[role]
            })
            .unwrap_or(p.text)
        };
        let width = (v / total * 100.) as f32;
        if width > 0. {
            strip = strip.rect([x, 0., width, 6.], color);
            x += width;
        }
        legend = legend.child(
            row()
                .gap(GAP)
                .center_y()
                .child(rune::el().w(GAP).h(GAP).fill(color))
                .child(detail(p, format!("{label} {v:.0}"))),
        );
    }
    col()
        .key("agents-token-mix")
        .w_full()
        .gap(GAP)
        .px(INSET)
        .py(INSET)
        .radius(RADIUS)
        .fill(tone(p, kit::RAISED, p.bg_deep))
        .child(detail(p, format!("Token mix · {total:.0} tokens")))
        .child(rune::el().w_full().h(6.).shape(strip))
        .child(legend)
        .child(detail(
            p,
            format!(
                "Cache reuse {:.1}% · Output and reasoning {:.1}%",
                100. * values[3] / total,
                100. * (values[1] + values[2]) / total
            ),
        ))
}

pub(super) fn render(p: &Pal, h: &Hub, width: f32) -> Option<El> {
    let usage = h.section == View::Usage;
    if (usage && h.report.daily.is_empty()) || (!usage && h.resources.is_empty()) {
        return None;
    }
    let mut panel = col().key("agents-history").w_full().gap(GAP);
    let daily = &h.report.daily[h.report.daily.len().saturating_sub(90)..];
    let heading = if usage {
        "Daily history · UTC"
    } else {
        "Recent samples"
    };
    let overlay = if usage {
        history::Overlay::new(daily, h.spend_line)
    } else {
        None
    };
    let mixed = overlay.is_some() && !h.split_usage;
    let mut switches = row()
        .center_y()
        .w_full()
        .gap(GAP)
        .flex_wrap()
        .child(detail(p, heading).grow(1.));
    if overlay.is_some() {
        for (key, label, cost) in [
            ("agents-overlay", "Sessions + tokens", false),
            ("agents-spend-line", "Sessions + spend", true),
        ] {
            switches = switches.child(button(
                p,
                key,
                label,
                mixed && h.spend_line == cost,
                move |s, tx| {
                    let h = change(s);
                    h.spend_line = cost;
                    h.split_usage = false;
                    tx.instant();
                },
            ));
        }
    }
    for (key, label, squares) in [
        ("agents-lines", "Lines", false),
        ("agents-squares", "Squares", true),
    ] {
        switches = switches.child(button(
            p,
            key,
            label,
            !mixed && h.squares == squares,
            move |s, tx| {
                let h = change(s);
                h.squares = squares;
                if usage {
                    h.split_usage = true;
                }
                tx.instant();
            },
        ));
    }
    panel = panel.child(switches);
    if mixed && let Some(frame) = overlay {
        let w = (width - 2. * INSET).max(50.);
        let mut cells = Vec::new();
        let mut lines = Vec::new();
        frame.draw(w, 136., |rect| cells.push(rect), |a, b| lines.push([a, b]));
        let palette = if p.dark {
            palette::DARK
        } else {
            palette::LIGHT
        };
        let color = |i: usize| {
            if p.forced {
                p.text
            } else {
                rune::color::hex(palette[i]).unwrap_or(p.text)
            }
        };
        let back = color(1);
        let curve = color(if h.spend_line { 3 } else { 2 });
        let mut drawing = rune::Shape::new().view_box(w, 136.);
        for rect in cells {
            drawing = drawing.rect(rect, back.alpha(0.36));
        }
        for points in lines {
            drawing = drawing.stroke(points.to_vec(), 2.25, curve);
        }
        let hints = daily
            .iter()
            .rev()
            .take(10)
            .map(|d| {
                format!(
                    "{}   {} sessions   {} tokens   {}",
                    d.date,
                    history::number(d.sessions),
                    history::number(d.tokens),
                    history::dollars(d.cost)
                )
            })
            .collect::<Vec<_>>()
            .join("\n");
        let legend = row()
            .w_full()
            .center_y()
            .gap(INSET)
            .flex_wrap()
            .child(detail(p, format!("▦  {}", frame.back_label)).color(back))
            .child(detail(p, format!("━  {}", frame.line_label)).color(curve));
        return Some(
            panel.child(
                col()
                    .key("agents-comparison")
                    .w_full()
                    .gap(GAP)
                    .px(INSET)
                    .py(INSET)
                    .radius(RADIUS)
                    .fill(tone(p, kit::RAISED, p.bg_deep))
                    .child(legend)
                    .child(
                        rune::el()
                            .key("agents-comparison-plot")
                            .w_full()
                            .h(136.)
                            .shape(drawing)
                            .help(hints),
                    )
                    .child(detail(p, frame.range)),
            ),
        );
    }
    let names = if usage {
        ["Spend", "Tokens", "Steps"]
    } else {
        ["Host RAM", "Server RSS", "Host CPU"]
    };
    let wide = width >= 560.;
    let mut grid = if wide { row() } else { col() };
    grid = grid.key("agents-plots").gap(GAP).w_full();
    for (i, name) in names.into_iter().enumerate() {
        let values = if usage {
            daily
                .iter()
                .map(|d| [d.cost, d.tokens, d.steps][i])
                .collect::<Vec<_>>()
        } else {
            h.resources
                .iter()
                .map(|s| [s.host, s.server, s.cpu][i])
                .collect()
        };
        let format = |v: Option<f64>| {
            if usage {
                if i == 0 {
                    history::dollars(v)
                } else {
                    history::number(v)
                }
            } else {
                v.map_or_else(
                    || "—".into(),
                    |v| {
                        if i == 2 {
                            format!("{v:.1}%")
                        } else {
                            format!("{v:.2} GiB")
                        }
                    },
                )
            }
        };
        let last = values.last().copied().flatten();
        let top = values.iter().copied().flatten().reduce(f64::max);
        let title = if usage {
            format!("{name} · peak {}", format(top))
        } else {
            format!("{name} · {}", format(last))
        };
        let mut tile = col()
            .key(format!("agents-plot-{i}"))
            .gap(GAP)
            .px(INSET)
            .py(INSET)
            .radius(RADIUS)
            .fill(tone(p, kit::RAISED, p.bg_deep))
            .child(detail(p, title));
        tile = if wide {
            tile.w(0.).grow(1.).min_w(0.)
        } else {
            tile.w_full()
        };
        let w = if wide { (width - 2. * GAP) / 3. } else { width };
        if top.is_some() {
            let color = if p.forced {
                p.text
            } else {
                rune::color::hex(if p.dark {
                    palette::DARK[i + 1]
                } else {
                    palette::LIGHT[i + 1]
                })
                .unwrap_or(p.text)
            };
            let max = if !usage && i == 2 {
                100.
            } else {
                top.unwrap_or_default().max(1e-8)
            };
            let w = (w - 2. * INSET).max(60.);
            let mut drawing = rune::Shape::new().view_box(w, 60.);
            let step = w / values.len() as f32;
            let mut previous = None;
            let mut hints = Vec::new();
            for (n, value) in values.iter().enumerate() {
                let Some(v) = value else {
                    previous = None;
                    continue;
                };
                let x = step * (n as f32 + 0.5);
                let level = (v / max).clamp(0., 1.) as f32;
                let y = 56. - level * 51.;
                if h.squares {
                    let size = (step * 0.76).clamp(1., 4.);
                    for j in 0..(level * 9.).ceil() as usize {
                        drawing =
                            drawing.rect([x - size / 2., 54. - j as f32 * 6., size, size], color);
                    }
                    if *v == 0. {
                        drawing = drawing.rect([x - size / 2., 56., size, 1.], p.faint)
                    }
                } else if let Some(before) = previous {
                    drawing = drawing.stroke(vec![before, [x, y]], 1.65, color);
                } else {
                    drawing = drawing.rect([x - 1., y - 1., 2.5, 2.5], color);
                }
                previous = Some([x, y]);
                if usage {
                    hints.push(format!("{}   {}", daily[n].date, format(Some(*v))))
                }
            }
            let mut plot = rune::el()
                .key(format!("agents-graph-{i}"))
                .w_full()
                .h(60.)
                .shape(drawing);
            if usage {
                plot = plot.help(
                    hints
                        .into_iter()
                        .rev()
                        .take(7)
                        .collect::<Vec<_>>()
                        .join("\n"),
                );
            }
            tile = tile.child(plot);
        } else {
            tile = tile.child(detail(p, "No measurements").h(60.));
        }
        grid = grid.child(tile);
    }
    panel = panel.child(grid);
    if let (Some(first), Some(last)) = (daily.first(), daily.last()) {
        panel = panel.child(detail(
            p,
            format!(
                "{} – {} · {} daily records",
                first.date,
                last.date,
                daily.len()
            ),
        ));
    } else {
        panel = panel.child(detail(
            p,
            format!(
                "{} of 48 samples · refreshed while visible",
                h.resources.len()
            ),
        ));
    }
    Some(panel)
}
