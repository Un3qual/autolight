use super::super::settings::BandId;
use super::{
    Cache, Curves, GraphDomain, band_y, interaction::creation_kind, spectrum::spectrum_path, y_at,
};
use crate::{
    app::workspace::{DeleteCue, Workspace},
    layers::LayerId,
};
use gpui_kit::{
    Bounds, Context, IntoElement, MouseButton, PathBuilder, Pixels, TestSupportExt, Window, canvas,
    div, fill, point, prelude::*, px, relative, rgb, rgba, size,
};
use std::sync::Arc;
pub(super) fn curve_path(
    points: impl Iterator<Item = (f32, f32)>,
    bounds: Bounds<Pixels>,
    width: f32,
    color: gpui_kit::Hsla,
    window: &mut Window,
) {
    let mut path = PathBuilder::stroke(px(width));
    for (index, (x, y)) in points.enumerate() {
        let p = point(
            bounds.left() + bounds.size.width * x,
            bounds.top() + bounds.size.height * y,
        );
        if index == 0 {
            path.move_to(p);
        } else {
            path.line_to(p);
        }
    }
    if let Ok(path) = path.build() {
        window.paint_path(path, color);
    }
}
pub(super) fn band_color(id: BandId) -> gpui_kit::Hsla {
    rgb(match id.0 % 4 {
        0 => 0xd1a2ad,
        1 => 0x9ebdaa,
        2 => 0xd7bc90,
        _ => 0xb4aacb,
    })
    .into()
}
pub fn view(view: &Workspace, id: LayerId, cx: &mut Context<Workspace>) -> impl IntoElement {
    let Some(state) = view.layers.eq(id) else {
        return div().into_any_element();
    };
    let Some(editor) = view.filter_editor(id) else {
        return div().into_any_element();
    };
    let spectrum_cache = editor.spectrum_cache.clone();
    let rate = view.eq_sample_rate(id);
    let Ok(domain) = GraphDomain::new(rate) else {
        return div().into_any_element();
    };
    let response_scene = {
        let mut cache = editor.graph_cache.borrow_mut();
        if cache
            .as_ref()
            .is_none_or(|c| c.settings != *state || c.rate != rate)
        {
            *cache = Curves::new(state, rate).ok().map(|curves| {
                let curves = Arc::new(curves);
                let scene = cx.new(|_| super::response::ResponseScene {
                    curves: curves.clone(),
                    selected: editor.popup.selected(),
                });
                Cache {
                    settings: state.clone(),
                    rate,
                    curves,
                    scene,
                }
            });
        }
        cache.as_mut().map(|c| {
            if c.scene.read(cx).selected != editor.popup.selected() {
                c.scene = cx.new(|_| super::response::ResponseScene {
                    curves: c.curves.clone(),
                    selected: editor.popup.selected(),
                });
            }
            c.scene.clone()
        })
    };
    let paired = view.live_eq.is_some_and(|(layer, _, _)| layer == id);
    let (pre, post) = view.eq_spectrum_pair(id, cx);
    let display = view
        .layers
        .appearance(id)
        .map_or_else(super::super::spectrum::Settings::default, |a| a.spectrum);
    let desired = view.playback.desired();
    let (live, peaks) = editor.inspection.borrow_mut().refresh(
        super::super::spectrum_display::Key {
            source: view
                .live_eq
                .filter(|(layer, _, _)| *layer == id)
                .map(|(_, key, _)| key)
                .or_else(|| {
                    view.analysis_source_ref(id)
                        .ok()
                        .map(|(_, audio)| audio.key)
                }),
            seek: desired.seek_revision,
            paired,
            audition: view
                .eq_band_audition
                .filter(|(layer, _)| *layer == id)
                .map(|(_, band)| band),
            resolution: display.resolution,
            window: display.window,
            smoothing: display.smoothing_millioctaves,
        },
        (pre, post),
    );
    let hover = editor.inspection.borrow().hover;
    let hover_hz = hover.map(|x| domain.frequency_at(x));
    let hover_text = hover_hz.map(|hz| {
        let value = |s: &Option<Arc<super::super::spectrum::SpectrumReading>>| {
            s.as_ref()
                .and_then(|s| super::super::spectrum_display::db_at(s, hz as f32))
                .map_or_else(|| "—".into(), |db| format!("{db:.1} dBFS"))
        };
        {
            format!(
                "{hz:.0} Hz · In {} · Out {}",
                value(&live.0),
                value(&live.1)
            )
        }
    });
    let spectra = [
        (
            display.show_pre.then_some(peaks.0).flatten(),
            rgb(0xd7bc90).opacity(if display.show_post { 0.38 } else { 0.7 }),
            false,
        ),
        (
            display.show_post.then_some(peaks.1).flatten(),
            rgb(0x98b9ad).opacity(0.7),
            false,
        ),
        (
            display.show_pre.then_some(live.0).flatten(),
            rgb(0xd7bc90).opacity(if display.show_post { 0.38 } else { 0.7 }),
            true,
        ),
        (
            display.show_post.then_some(live.1).flatten(),
            rgb(0x98b9ad).opacity(0.7),
            true,
        ),
    ];
    let bounds = editor.graph_bounds.clone();
    let selected = editor.popup.selected();
    let disabled = view.import.loading;
    let focus = editor.graph_focus.clone();
    let click_focus = focus.clone();
    let mut bands = state.bands.clone();
    bands.sort_by_key(|band| Some(band.id) == selected);
    div()
        .id("eq-graph")
        .test_support()
        .flex_1()
        .min_h_0()
        .flex()
        .flex_col()
        .gap(px(4.0))
        .child(
            div()
                .h(px(24.0))
                .flex()
                .items_center()
                .justify_between()
                .flex_shrink_0()
                .text_size(px(10.0))
                .text_color(rgb(0x929899))
                .child({
                    format!(
                        "Input: {}  ·  Output: {}{}",
                        view.layers
                            .records()
                            .iter()
                            .find(|row| row.id == id)
                            .and_then(|row| row.parent)
                            .map(|id| view.layers.name(id))
                            .unwrap_or_else(|| "Original".into()),
                        view.layers.name(id),
                        if view.eq_band_audition.is_some_and(|(layer, _)| layer == id) {
                            " · Audition"
                        } else {
                            ""
                        }
                    )
                })
                .when_some(hover_text, |el, text| {
                    el.child(
                        div()
                            .font_family(".AppleSystemUIFontMonospaced")
                            .child(text),
                    )
                })
                .when_some(
                    hover.filter(|_| {
                        !disabled
                            && state.bands.len() < super::super::settings::MAX_BANDS
                            && !editor.graph_dragging()
                    }),
                    |el, x| {
                        el.child(
                            div()
                                .text_size(px(10.0))
                                .child(format!("Drag curve: {}", creation_kind(x).label())),
                        )
                    },
                )
                .child(super::super::spectrum_ui::inspection(view, id, cx)),
        )
        .child(
            div()
                .flex()
                .flex_1()
                .min_h_0()
                .gap(px(5.0))
                .child(
                    div()
                        .w(px(38.0))
                        .flex()
                        .flex_col()
                        .justify_between()
                        .text_size(px(9.0))
                        .text_color(rgb(0x999da0))
                        .child("+24 dB")
                        .child("0")
                        .child("−24"),
                )
                .child(
                    div()
                        .id("eq-plot")
                        .test_support()
                        .key_context("EqGraph")
                        .track_focus(&focus)
                        .tab_index(0)
                        .flex_1()
                        .min_w_0()
                        .relative()
                        .rounded(px(5.0))
                        .bg(rgba(0x00000022))
                        .border_1()
                        .border_color(rgba(0xffffff0c))
                        .on_mouse_move(cx.listener(
                            move |v, event: &gpui_kit::MouseMoveEvent, _, cx| {
                                if let Some(e) = v.filter_editor(id)
                                    && let Some(b) = e.graph_bounds.get()
                                {
                                    let x = ((event.position.x - b.left()) / b.size.width)
                                        .clamp(0.0, 1.0);
                                    let mut state = e.inspection.borrow_mut();
                                    if state.hover != Some(x) {
                                        state.hover = Some(x);
                                        cx.notify();
                                    }
                                }
                            },
                        ))
                        .on_hover(cx.listener(move |v, inside: &bool, _, cx| {
                            if !inside && let Some(e) = v.filter_editor_mut(id) {
                                e.inspection.borrow_mut().hover = None;
                                cx.notify();
                            }
                        }))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |v, event: &gpui_kit::MouseDownEvent, w, cx| {
                                click_focus.focus(w, cx);
                                if let Some(e) = v.filter_editor_mut(id) {
                                    e.popup.hide();
                                }
                                if !disabled && event.click_count == 2 {
                                    v.add_eq_band_at(id, event.position, w, cx);
                                    cx.stop_propagation();
                                } else if !disabled && event.click_count == 1 {
                                    v.arm_eq_creation(id, event.position, w, cx);
                                }
                            }),
                        )
                        .on_action(cx.listener(move |v, _: &DeleteCue, w, cx| {
                            if let Some(band) = v.filter_editor(id).and_then(|e| e.popup.selected())
                            {
                                v.finish_eq_gesture(w, cx);
                                v.remove_eq_band(id, band, w, cx);
                            }
                            cx.stop_propagation();
                        }))
                        .child(
                            canvas(
                                move |b, _, _| {
                                    bounds.set(Some(b));
                                },
                                move |b, _, w, _| {
                                    for gain in [-24.0, -12.0, 0.0, 12.0, 24.0] {
                                        let y = y_at(gain);
                                        w.paint_quad(fill(
                                            Bounds::new(
                                                point(b.left(), b.top() + b.size.height * y),
                                                size(b.size.width, px(1.0)),
                                            ),
                                            rgba(if gain == 0.0 { 0xffffff22 } else { 0xffffff09 }),
                                        ));
                                    }
                                    for hz in [20.0, 50.0, 100.0, 500.0, 1000.0, 5000.0, 10000.0] {
                                        if hz >= domain.min_hz && hz <= domain.max_hz {
                                            w.paint_quad(fill(
                                                Bounds::new(
                                                    point(
                                                        b.left() + b.size.width * domain.x_at(hz),
                                                        b.top(),
                                                    ),
                                                    size(px(1.0), b.size.height),
                                                ),
                                                rgba(0xffffff09),
                                            ));
                                        }
                                    }
                                    let mut cache = spectrum_cache.borrow_mut();
                                    for (slot, (spectrum, color, area)) in
                                        spectra.iter().enumerate()
                                    {
                                        if let Some(geometry) = cache.get(
                                            slot,
                                            spectrum.as_ref(),
                                            domain,
                                            display,
                                            f32::from(b.size.width),
                                        ) {
                                            spectrum_path(&geometry, b, (*color).into(), *area, w);
                                        }
                                    }
                                    if let Some(x) = hover {
                                        w.paint_quad(fill(
                                            Bounds::new(
                                                point(b.left() + b.size.width * x, b.top()),
                                                size(px(1.0), b.size.height),
                                            ),
                                            rgba(0xffffff30),
                                        ));
                                    }
                                },
                            )
                            .absolute()
                            .size_full(),
                        )
                        .when_some(response_scene, |el, scene| {
                            el.child(scene.cached(
                                gpui_kit::StyleRefinement::default().absolute().size_full(),
                            ))
                        })
                        .children(bands.into_iter().map(|band| {
                            let band_id = band.id;
                            let x = domain.x_at(f64::from(band.frequency_hz()));
                            let y = band_y(band);
                            div()
                                .id(format!("eq-handle-{}", band_id.0))
                                .test_support()
                                .absolute()
                                .left(relative(x))
                                .top(relative(y))
                                .ml(px(-6.0))
                                .mt(px(-6.0))
                                .size(px(12.0))
                                .when(
                                    f64::from(band.frequency_hz()) < domain.min_hz
                                        || f64::from(band.frequency_hz()) > domain.max_hz,
                                    |el| {
                                        el.child(
                                            div()
                                                .text_size(px(7.0))
                                                .text_color(rgb(0x202024))
                                                .child(
                                                    if f64::from(band.frequency_hz())
                                                        < domain.min_hz
                                                    {
                                                        "‹"
                                                    } else {
                                                        "›"
                                                    },
                                                ),
                                        )
                                    },
                                )
                                .rounded_full()
                                .border_2()
                                .border_color(if Some(band_id) == selected {
                                    rgb(0xf4f1e9)
                                } else {
                                    rgb(0x27272b)
                                })
                                .bg(band_color(band_id))
                                .opacity(if band.enabled { 1.0 } else { 0.35 })
                                .cursor_pointer()
                                .shadow_sm()
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(
                                        move |v, event: &gpui_kit::MouseDownEvent, w, cx| {
                                            if !disabled {
                                                v.begin_eq_drag(id, band_id, event.position, w, cx);
                                            }
                                            cx.stop_propagation();
                                        },
                                    ),
                                )
                                .on_scroll_wheel(cx.listener(
                                    move |v, event: &gpui_kit::ScrollWheelEvent, w, cx| {
                                        if !disabled {
                                            v.wheel_eq_band(
                                                id,
                                                band_id,
                                                f32::from(event.delta.pixel_delta(px(16.0)).y),
                                                w,
                                                cx,
                                            );
                                            cx.stop_propagation();
                                        }
                                    },
                                ))
                        }))
                        .when(editor.popup.is_open(), |el| {
                            if let Some(band) = state.bands.iter().find(|b| Some(b.id) == selected)
                            {
                                el.child(gpui_kit::deferred(super::super::popup::view(
                                    view, id, *band, domain, cx,
                                )))
                            } else {
                                el
                            }
                        }),
                )
                .child(
                    div()
                        .w(px(42.0))
                        .flex()
                        .flex_col()
                        .justify_between()
                        .text_size(px(9.0))
                        .text_color(rgb(0x929d97))
                        .child("+12 dBFS")
                        .child(format!("{:.0}", 12.0 - f32::from(display.range_db) / 2.0))
                        .child(format!("{}", 12_i32 - i32::from(display.range_db))),
                ),
        )
        .child(
            div()
                .flex()
                .gap(px(5.0))
                .flex_shrink_0()
                .child(div().w(px(38.0)).flex_shrink_0())
                .child(
                    div()
                        .relative()
                        .flex_1()
                        .min_w_0()
                        .h(px(12.0))
                        .text_size(px(9.0))
                        .text_color(rgb(0x909397))
                        .children(
                            [
                                (20.0, "20"),
                                (50.0, "50"),
                                (100.0, "100"),
                                (500.0, "500"),
                                (1000.0, "1k"),
                                (5000.0, "5k"),
                                (10000.0, "10k"),
                            ]
                            .into_iter()
                            .filter(move |(hz, _)| *hz >= domain.min_hz && domain.x_at(*hz) < 0.90)
                            .map(move |(hz, label)| {
                                div()
                                    .absolute()
                                    .left(relative(domain.x_at(hz)))
                                    .ml(px(-5.0))
                                    .child(label)
                            }),
                        )
                        .child(
                            div()
                                .absolute()
                                .right_0()
                                .child(if domain.max_hz >= 1000.0 {
                                    format!("{:.1}k Hz", domain.max_hz / 1000.0)
                                } else {
                                    format!("{:.1} Hz", domain.max_hz)
                                }),
                        ),
                )
                .child(div().w(px(42.0)).flex_shrink_0()),
        )
        .into_any_element()
}
