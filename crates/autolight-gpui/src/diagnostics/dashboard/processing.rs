use super::{compact_metric, dashboard, format_ms, info, metric, muted, panel, scroll, summary};
use crate::diagnostics::capture::{Outcome, Point, Run};
use crate::diagnostics::chart::{ChartId, Unit, chart};
use crate::diagnostics::perf::percentile;
use crate::diagnostics::window::DiagnosticsWindow;
use gpui_kit::component::{
    Selectable, Sizable,
    button::{Button, ButtonVariants},
};
use gpui_kit::{AnyElement, Context, IntoElement, TestSupportExt, div, prelude::*, px, relative};
use std::collections::BTreeMap;

type GroupKey = (String, String, String);

impl DiagnosticsWindow {
    pub(in crate::diagnostics) fn processing(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let metrics = self.metrics.borrow();
        let c = &metrics.capture;
        let mut groups: BTreeMap<GroupKey, Vec<&Run>> = BTreeMap::new();
        for r in &c.runs {
            groups
                .entry((r.kind.clone(), r.mode.clone(), r.layer.clone()))
                .or_default()
                .push(r);
        }
        let chosen = self
            .selected_processing
            .as_ref()
            .filter(|k| groups.contains_key(*k))
            .cloned()
            .or_else(|| {
                c.runs
                    .back()
                    .map(|r| (r.kind.clone(), r.mode.clone(), r.layer.clone()))
            });
        let strip = summary([
            metric("Active", self.active.len().to_string()),
            metric(
                "Published",
                c.runs
                    .iter()
                    .filter(|r| r.outcome == Outcome::Published)
                    .count()
                    .to_string(),
            ),
            metric(
                "Cancelled",
                c.runs
                    .iter()
                    .filter(|r| r.outcome == Outcome::Cancelled)
                    .count()
                    .to_string(),
            ),
            metric(
                "Failed",
                c.runs
                    .iter()
                    .filter(|r| r.outcome == Outcome::Failed)
                    .count()
                    .to_string(),
            ),
        ]);
        let entries =
            groups
                .iter()
                .enumerate()
                .map(|(i, (key, runs))| {
                    let last = runs
                        .iter()
                        .rev()
                        .find(|r| r.stem.is_some() || r.outcome == Outcome::Published)
                        .copied();
                    let key = key.clone();
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .pb(px(3.0))
                        .child(
                            Button::new(format!("processing-group-{i}"))
                                .ghost()
                                .small()
                                .label(format!(
                                    "{} · {}",
                                    runs.last().map_or("", |r| r.name.as_str()),
                                    key.1
                                ))
                                .flex_1()
                                .min_w_0()
                                .overflow_hidden()
                                .selected(chosen.as_ref() == Some(&key))
                                .tooltip(runs.last().map_or(String::new(), |r| {
                                    format!("{}\n{}", r.name, r.settings)
                                }))
                                .on_click(cx.listener(move |v, _, _, cx| {
                                    v.selected_processing = Some(key.clone());
                                    cx.notify();
                                })),
                        )
                        .child(div().flex_1().min_w_0().text_size(px(11.0)).child(
                            last.map_or_else(
                                || "—".into(),
                                |r| {
                                    format!(
                                        "{}  ·  {}",
                                        format_ms(r.work_ms),
                                        r.speed_x
                                            .map_or_else(|| "—".into(), |v| format!("{v:.1}×"))
                                    )
                                },
                            ),
                        ))
                })
                .collect::<Vec<_>>();
        let history = c
            .runs
            .iter()
            .skip(c.runs.len().saturating_sub(80))
            .enumerate()
            .map(|(i, r)| {
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .py(px(3.0))
                    .text_size(px(10.0))
                    .child(muted(format!("{:.1}s", r.at_s)).w(px(44.0)).flex_shrink_0())
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .overflow_hidden()
                            .text_ellipsis()
                            .child(if r.name == r.kind {
                                r.name.clone()
                            } else {
                                format!("{} · {}", r.name, r.kind)
                            }),
                    )
                    .child(muted(format!("{:?}", r.outcome)))
                    .child(div().child(format!("{:.2} ms", r.total_ms)))
                    .child(info(
                        format!("run-info-{i}"),
                        &format!("{}\n{}", r.mode, r.settings),
                    ))
            })
            .collect::<Vec<_>>();
        let active = self
            .active
            .iter()
            .map(|a| muted(format!("{} · {} · {:.0} ms", a.name, a.phase, a.elapsed_ms)))
            .collect::<Vec<_>>();
        let mut detail = div().flex().flex_col().flex_1().min_h_0().gap(px(8.0));
        let mut stem_summary = None;
        if let Some((key, runs)) = chosen
            .as_ref()
            .and_then(|key| groups.get(key).map(|runs| (key, runs)))
        {
            let latest = runs
                .iter()
                .rev()
                .find(|r| r.stem.is_some() || r.outcome == Outcome::Published)
                .copied();
            let values = runs
                .iter()
                .filter(|r| r.outcome == Outcome::Published)
                .filter_map(|r| {
                    r.work_ms.map(|value| Point {
                        seconds: r.at_s,
                        value,
                    })
                })
                .collect();
            let chart = chart(
                &mut self.charts,
                ChartId::Processing(format!("{}:{}:{}", key.0, key.1, key.2)),
                "Work duration (ms)",
                Unit::Ms,
                values,
                self.metrics.borrow().capture.paused,
                cx,
            );
            detail = detail.child(div().flex_1().min_h_0().child(chart));
            if let Some(r) = latest {
                detail = detail.child(
                    div()
                        .grid()
                        .grid_cols(3)
                        .gap(px(8.0))
                        .child(compact_metric("Queue", format_ms(r.queue_ms)))
                        .child(compact_metric("Work", format_ms(r.work_ms)))
                        .child(compact_metric("Publish", format_ms(r.publish_ms)))
                        .child(compact_metric("Total", format_ms(Some(r.total_ms))))
                        .child(compact_metric("First draw", format_ms(r.redraw_ms)))
                        .child(compact_metric(
                            "Work p95",
                            format_ms(percentile(
                                runs.iter().filter_map(|r| {
                                    (r.outcome == Outcome::Published)
                                        .then_some(r.work_ms)
                                        .flatten()
                                }),
                                0.95,
                            )),
                        )),
                );
                if let Some(stem) = &r.stem {
                    let chunks = if stem.chunks_total > 0 {
                        format!(" · {} / {} chunks", stem.chunks_done, stem.chunks_total)
                    } else {
                        String::new()
                    };
                    stem_summary = Some(
                        div()
                            .id("stem-stage-summary")
                            .test_support()
                            .flex()
                            .flex_col()
                            .gap(px(4.0))
                            .child(muted(format!(
                                "{:?} · {}{}",
                                stem.request,
                                stem.runtime.unwrap_or("—"),
                                chunks
                            )))
                            .child(
                                div().flex().flex_wrap().gap(px(8.0)).children(
                                    stem.stages_ms
                                        .iter()
                                        .map(|(stage, ms)| muted(format!("{stage} {ms:.2} ms"))),
                                ),
                            )
                            .into_any_element(),
                    );
                }
            }
        } else {
            detail = detail.child(muted("—"));
        }
        dashboard()
            .child(strip)
            .child(
                div()
                    .flex()
                    .flex_1()
                    .flex_basis(relative(0.25))
                    .min_h_0()
                    .gap(px(12.0))
                    .child(
                        panel(
                            "processing-groups",
                            "Processors",
                            scroll("processing-groups-scroll").children(entries),
                        )
                        .flex_1()
                        .min_w_0(),
                    )
                    .child(detail.min_w_0()),
            )
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_h_0()
                    .gap(px(12.0))
                    .child(
                        panel(
                            "processing-runs",
                            "Recent runs",
                            scroll("processing-run-scroll").children(history),
                        )
                        .flex_1()
                        .min_w_0(),
                    )
                    .child(
                        panel(
                            "processing-active",
                            if stem_summary.is_some() {
                                "Stages / active jobs"
                            } else {
                                "Active jobs"
                            },
                            scroll("processing-active-scroll")
                                .children(stem_summary)
                                .children(active),
                        )
                        .w(relative(0.3)),
                    ),
            )
            .into_any_element()
    }
}
