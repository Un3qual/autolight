use super::{capture::Point, chart_motion::Motion};
use gpui_kit::component::{
    plot::{AxisLabelSide, AxisText, Curve, Grid, PathCache, PlotAxis, shape::Line},
    tooltip::Tooltip,
};
use gpui_kit::{
    AppContext, BorderStyle, Bounds, Context, Entity, FontWeight, IntoElement, Pixels, Render,
    TestSupportExt, Window, base::StyledExt as _, canvas, div, fill, point, prelude::*, px, quad,
    rgb, rgba, size,
};
use std::{
    cell::{Cell, RefCell},
    collections::BTreeMap,
    rc::Rc,
    time::Instant,
};

#[derive(Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum ChartId {
    Series(&'static str),
    Processing(String),
}

#[derive(Clone, Copy)]
pub(super) enum Unit {
    Fps,
    Ms,
    Percent,
    MiB,
}
impl Unit {
    pub fn value(self, value: f64) -> String {
        match self {
            Self::Fps => format!("{value:.0} fps"),
            Self::Ms => {
                if value.abs() < 1.0 {
                    format!("{value:.3} ms")
                } else {
                    format!("{value:.2} ms")
                }
            }
            Self::Percent => format!("{value:.1}%"),
            Self::MiB => format!("{value:.1} MiB"),
        }
    }
}
pub(super) struct TrendChart {
    title: String,
    scope: String,
    unit: Unit,
    time_axis: &'static str,
    pub motion: Motion,
    bounds: Rc<Cell<Bounds<Pixels>>>,
    hover_x: Option<f64>,
    path: Rc<RefCell<PathCache>>,
    fresh_data: bool,
}
impl TrendChart {
    pub fn new(title: &str, unit: Unit) -> Self {
        Self {
            title: title.into(),
            scope: String::new(),
            unit,
            time_axis: "Capture time",
            motion: Motion::default(),
            bounds: Default::default(),
            hover_x: None,
            path: Default::default(),
            fresh_data: false,
        }
    }
    pub fn set_values(&mut self, values: Vec<Point>, now: Instant) -> bool {
        let changed = self
            .motion
            .update(values, matches!(self.unit, Unit::MiB), now);
        self.fresh_data |= changed;
        changed
    }
}
pub(super) fn chart(
    charts: &mut BTreeMap<ChartId, Entity<TrendChart>>,
    key: ChartId,
    title: &str,
    unit: Unit,
    values: Vec<Point>,
    paused: bool,
    cx: &mut Context<super::window::DiagnosticsWindow>,
) -> Entity<TrendChart> {
    let time_axis = match &key {
        ChartId::Series(_) => "Capture time",
        ChartId::Processing(_) => {
            charts.retain(|k, _| !matches!(k, ChartId::Processing(_)) || k == &key);
            "Run start · capture time"
        }
    };
    let entity = charts
        .entry(key)
        .or_insert_with(|| cx.new(|_| TrendChart::new(title, unit)))
        .clone();
    entity.update(cx, |v, cx| {
        v.time_axis = time_axis;
        if v.scope != title {
            v.scope = title.into();
            v.title = title.into();
            v.motion = Motion::default();
            v.hover_x = None;
        }
        v.motion.pause(paused, Instant::now());
        v.set_values(values, Instant::now());
        cx.notify();
    });
    entity
}
impl Render for TrendChart {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let now = Instant::now();
        if self.motion.animating(now) {
            let view = cx.entity().downgrade();
            window.on_next_frame(move |_, cx| {
                let _ = view.update(cx, |_, cx| cx.notify());
            });
        }
        let range = self.motion.displayed_range(now);
        let axis = |v| {
            if self.motion.data.is_empty() {
                "—".into()
            } else {
                format_axis(v)
            }
        };
        let time = |v| {
            if self.motion.data.is_empty() {
                "—".into()
            } else {
                time_label(v)
            }
        };
        let points = self.motion.positions(now);
        let hover = self.hover_x.and_then(|x| self.motion.nearest(x, now));
        let bounds = self.bounds.clone();
        let axes_bounds = self.bounds.clone();
        let path = self.path.clone();
        let previous_size = self.bounds.get().size;
        let changing = std::mem::take(&mut self.fresh_data) || self.motion.animating(now);
        let y_labels = [
            axis(range[3]),
            axis(range[2].midpoint(range[3])),
            axis(range[2]),
        ];
        let x_labels = [time(range[0]), time(range[1])];
        let marker = hover.and_then(|i| points.get(i)).copied();
        let dot = marker.or_else(|| (points.len() == 1).then(|| points[0]));
        let last = self
            .motion
            .data
            .last()
            .map_or_else(|| "—".into(), |p| self.unit.value(p.value));
        let description = format!(
            "{}; latest {}; {}: {} to {}; value: {} to {}",
            self.title, last, self.time_axis, x_labels[0], x_labels[1], y_labels[2], y_labels[0],
        );
        div()
            .id("trend-chart")
            .test_support()
            .role(gpui_kit::accesskit::Role::GraphicsDocument)
            .aria_label(description)
            .size_full()
            .min_w_0()
            .min_h_0()
            .v_flex()
            .relative()
            .gap(px(3.0))
            .child(
                div()
                    .flex()
                    .min_w_0()
                    .justify_between()
                    .items_baseline()
                    .gap(px(8.0))
                    .child(
                        div()
                            .id("trend-title")
                            .test_support()
                            .flex_1()
                            .min_w_0()
                            .overflow_hidden()
                            .text_ellipsis()
                            .text_size(px(11.0))
                            .text_color(rgb(0xa0a0ac))
                            .tooltip({
                                let title = self.title.clone();
                                move |w, cx| Tooltip::new(title.clone()).build(w, cx)
                            })
                            .child(self.title.clone()),
                    )
                    .child(
                        div()
                            .id("trend-latest")
                            .test_support()
                            .flex_shrink_0()
                            .text_size(px(13.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(last),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_h_0()
                    .gap(px(5.0))
                    .child(div().w(px(40.0)).flex_shrink_0())
                    .child(
                        div()
                            .id(format!("trend-plot-{}", self.title))
                            .test_support()
                            .flex_1()
                            .min_w_0()
                            .min_h_0()
                            .relative()
                            .overflow_hidden()
                            .on_mouse_move(cx.listener(
                                |v, event: &gpui_kit::MouseMoveEvent, _, cx| {
                                    let b = v.bounds.get();
                                    let x = f64::from(
                                        (event.position.x - b.left()) / b.size.width.max(px(1.0)),
                                    );
                                    let x = x.clamp(0.0, 1.0);
                                    if v.hover_x != Some(x) {
                                        v.hover_x = Some(x);
                                        cx.notify();
                                    }
                                },
                            ))
                            .on_hover(cx.listener(|v, hovered: &bool, _, cx| {
                                if !*hovered {
                                    v.hover_x = None;
                                    cx.notify();
                                }
                            }))
                            .child(
                                canvas(
                                    move |b, _, _| bounds.set(b),
                                    move |b, _, w, _| {
                                        let plot_size = b.size;
                                        Grid::new()
                                            .y([
                                                px(0.5),
                                                b.size.height / 2.0 + px(0.5),
                                                b.size.height + px(0.5),
                                            ])
                                            .stroke(rgba(0xffffff0b))
                                            .paint(&b, w);
                                        let to_pixel = |(x, y): (f64, f64)| {
                                            point(
                                                b.left() + b.size.width * x as f32,
                                                b.top() + b.size.height * y as f32,
                                            )
                                        };
                                        let line = Line::new()
                                            .data(points)
                                            .x(move |p| {
                                                Some(f32::from(plot_size.width) * p.0 as f32)
                                            })
                                            .y(move |p| {
                                                Some(f32::from(plot_size.height) * p.1 as f32)
                                            })
                                            .curve(Curve::Linear)
                                            .stroke(rgb(0x90bfb2))
                                            .stroke_width(px(1.5));
                                        // Avoid rebuilding and cloning the cache on every live frame.
                                        // The stable-frame cache also keys the projected points and size.
                                        if changing || b.size != previous_size {
                                            line.paint(&b, w);
                                        } else {
                                            line.paint_cached(&b, &mut path.borrow_mut(), w);
                                        }
                                        if let Some(p) = dot {
                                            let p = to_pixel(p);
                                            if marker.is_some() {
                                                w.paint_quad(fill(
                                                    Bounds::new(
                                                        point(p.x, b.top()),
                                                        size(px(1.0), b.size.height),
                                                    ),
                                                    rgba(0x90bfb235),
                                                ));
                                            }
                                            w.paint_quad(quad(
                                                Bounds::new(
                                                    point(p.x - px(3.0), p.y - px(3.0)),
                                                    size(px(6.0), px(6.0)),
                                                ),
                                                px(3.0),
                                                rgb(0x90bfb2),
                                                px(0.0),
                                                rgba(0x00000000),
                                                BorderStyle::Solid,
                                            ));
                                        }
                                    },
                                )
                                .size_full(),
                            )
                            .when_some(hover.and_then(|i| self.motion.data.get(i)), |el, p| {
                                el.child(
                                    div()
                                        .id("trend-hover")
                                        .test_support()
                                        .absolute()
                                        .top(px(3.0))
                                        .right(px(4.0))
                                        .p(px(6.0))
                                        .rounded(px(5.0))
                                        .bg(rgba(0x17171ef5))
                                        .child(
                                            div()
                                                .id("trend-hover-value")
                                                .test_support()
                                                .text_size(px(17.0))
                                                .font_weight(FontWeight::SEMIBOLD)
                                                .text_color(rgb(0xe4e4e9))
                                                .child(self.unit.value(p.value)),
                                        )
                                        .child(
                                            div()
                                                .id("trend-hover-time")
                                                .test_support()
                                                .text_size(px(9.0))
                                                .text_color(rgb(0x858592))
                                                .child(format!("t + {:.3} s", p.seconds)),
                                        ),
                                )
                            }),
                    ),
            )
            .child(
                div()
                    .pl(px(45.0))
                    .text_center()
                    .text_size(px(9.0))
                    .text_color(rgb(0x858592))
                    .child(self.time_axis),
            )
            .child(
                canvas(
                    |_, _, _| (),
                    move |_, _, w, cx| {
                        let b = axes_bounds.get();
                        let text = |s: String, tick, align| {
                            AxisText::new(s, tick, rgb(0x858592).into())
                                .font_size(px(9.0))
                                .align(align)
                        };
                        PlotAxis::new()
                            .y(px(-5.0))
                            .y_axis(false)
                            .y_label_side(AxisLabelSide::Start)
                            .y_label(
                                y_labels
                                    .into_iter()
                                    .zip([px(5.0), b.size.height / 2.0, b.size.height - px(5.0)])
                                    .map(|(label, tick)| {
                                        text(label, tick, gpui_kit::TextAlign::Right)
                                    }),
                            )
                            .x(b.size.height)
                            .x_axis(false)
                            .x_label(
                                x_labels
                                    .into_iter()
                                    .zip([
                                        (px(0.0), gpui_kit::TextAlign::Left),
                                        (b.size.width, gpui_kit::TextAlign::Right),
                                    ])
                                    .map(|(label, (tick, align))| text(label, tick, align)),
                            )
                            .paint(&b, w, cx);
                    },
                )
                .absolute()
                .size_full(),
            )
    }
}
fn format_axis(v: f64) -> String {
    if v.abs() >= 100.0 {
        format!("{v:.0}")
    } else if v.abs() < 1.0 && v != 0.0 {
        let precision = (-(v.abs().log10().floor() as i32) + 1).clamp(1, 4) as usize;
        format!("{v:.precision$}")
    } else {
        format!("{v:.1}")
    }
}
fn time_label(v: f64) -> String {
    if v < 1.0 {
        format!("{v:.3}s")
    } else if v < 60.0 {
        format!("{v:.1}s")
    } else {
        format!("{}:{:02}", v as u64 / 60, v as u64 % 60)
    }
}

#[cfg(test)]
#[path = "../tests/diagnostics/chart_identity.rs"]
mod tests;
