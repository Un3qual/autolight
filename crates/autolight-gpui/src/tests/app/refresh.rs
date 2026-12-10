//! Owner notifications must update their UI without flushing unrelated window caches.
use crate::{
    layers::{LayerId, LayerKind},
    tests::support::{install_energy_steps, setup},
};
use gpui_kit::{
    AnyWindowHandle, AppContext, Context, Entity, InputEvent, IntoElement, Modifiers, PinchEvent,
    Render, ScrollDelta, ScrollWheelEvent, StyleRefinement, TestAppContext, TouchPhase, Window,
    WindowOptions, div, point, prelude::*, px, test::TestWindowExt,
};
use std::{cell::Cell, rc::Rc};

struct CachedContent(Rc<Cell<usize>>);
impl Render for CachedContent {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        self.0.set(self.0.get() + 1);
        div().size_full()
    }
}
struct OtherWindow(Entity<CachedContent>);
impl Render for OtherWindow {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        self.0
            .clone()
            .cached(StyleRefinement::default().size_full())
    }
}
fn unrelated_window(cx: &mut gpui_kit::VisualTestContext) -> (AnyWindowHandle, Rc<Cell<usize>>) {
    let renders = Rc::new(Cell::new(0));
    let counter = renders.clone();
    let window: AnyWindowHandle = cx.update(|_, cx| {
        cx.open_window(WindowOptions::default(), move |_, cx| {
            let content = cx.new(|_| CachedContent(counter));
            cx.new(|_| OtherWindow(content))
        })
        .unwrap()
        .into()
    });
    cx.run_until_parked();
    window.update(cx, |_, w, cx| w.draw(cx).clear(cx)).unwrap();
    window.update(cx, |_, w, cx| w.draw(cx).clear(cx)).unwrap();
    assert!(renders.get() > 0);
    (window, renders)
}

#[gpui_kit::test]
fn continuous_navigation_preserves_cached_controls_after_queued_effects(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            for _ in 0..64 {
                v.add_child_layer(LayerKind::Energy, LayerId::Audio, w, cx)
                    .unwrap();
            }
            v.reveal_layer = None;
            v.layer_offset = 0.0;
            v.viewport.zoom(4.0, v.width() / 2.0, v.width());
            cx.notify();
        });
    });
    cx.run_until_parked();
    let focus = cx.update(|w, cx| {
        w.render_frame(cx);
        for _ in 0..64 {
            w.focus_next(cx);
            w.draw(cx).clear(cx);
            if w.find("collapse-audio").focused() == Some(true) {
                break;
            }
        }
        assert_eq!(w.find("collapse-audio").focused(), Some(true));
        w.render_frame(cx);
        w.focused(cx).unwrap()
    });
    let (other, renders) = unrelated_window(cx);
    for kind in ["pan", "pinch", "scrub"] {
        let before = view.read_with(cx, |v, _| v.perf.borrow().rail_row_builds);
        let unrelated_before = renders.get();
        cx.update(|w, cx| {
            let bounds = view.read(cx).timeline_bounds;
            let position = point(bounds.center().x, bounds.top() + px(12.0));
            if kind == "pan" {
                w.dispatch_event(
                    ScrollWheelEvent {
                        position,
                        delta: ScrollDelta::Pixels(point(px(-32.0), px(0.0))),
                        ..Default::default()
                    }
                    .to_platform_input(),
                    cx,
                );
            } else if kind == "pinch" {
                w.dispatch_event(
                    PinchEvent {
                        position,
                        delta: 0.1,
                        phase: TouchPhase::Moved,
                        ..Default::default()
                    }
                    .to_platform_input(),
                    cx,
                );
            } else {
                view.update(cx, |v, cx| {
                    v.timeline_mouse_down(position, Modifiers::default(), w, cx)
                });
            }
        });
        // Drain RefreshWindows effects before drawing, as the native event loop does.
        cx.run_until_parked();
        cx.update(|w, cx| {
            w.draw(cx).clear(cx);
            if kind != "scrub" {
                assert!(focus.is_focused(w));
                assert_eq!(
                    view.read(cx).perf.borrow().rail_row_builds - before,
                    0,
                    "{kind} rebuilt unchanged rail controls"
                );
            } else {
                assert!(view.read(cx).scrubbing);
                assert!(view.read(cx).focus.is_focused(w));
                assert!(view.read(cx).preview_seconds > 0.0);
            }
        });
        other.update(cx, |_, w, cx| w.draw(cx).clear(cx)).unwrap();
        assert_eq!(
            renders.get(),
            unrelated_before,
            "{kind} flushed another window"
        );
    }
}

#[gpui_kit::test]
fn authored_edits_notify_the_workspace_without_refreshing_other_windows(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    let (other, renders) = unrelated_window(cx);
    for edit in ["select", "visibility", "grid", "theme", "undo"] {
        let before = renders.get();
        cx.update(|w, cx| {
            view.update(cx, |v, cx| match edit {
                "select" => v.select_layer(LayerId::Energy, w, cx),
                "visibility" => v.change_layer(LayerId::Energy, false, w, cx),
                "grid" => {
                    v.set_grid(120.0, 0.25, w, cx).unwrap();
                }
                "theme" => v.select_layer_theme(
                    LayerId::Audio,
                    crate::timeline::waveform::theme::by_id("rgb").unwrap(),
                    cx,
                ),
                "undo" => v.undo_document(false, w, cx),
                _ => unreachable!(),
            });
        });
        cx.run_until_parked();
        cx.update(|w, cx| {
            w.draw(cx).clear(cx);
            assert!(w.find("select-layer-audio").bounds().size.width > px(0.0));
        });
        other.update(cx, |_, w, cx| w.draw(cx).clear(cx)).unwrap();
        assert_eq!(renders.get(), before, "{edit} flushed another window");
    }
}

#[gpui_kit::test]
fn numeric_entry_notifies_its_reader_without_refreshing_other_windows(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            install_energy_steps(v);
            v.select_layer(LayerId::Energy, w, cx);
        });
    });
    cx.run_until_parked();
    let (other, renders) = unrelated_window(cx);
    let before = renders.get();
    cx.update(|w, cx| w.double_click("energy-smoothing-value", cx));
    cx.run_until_parked();
    cx.update(|w, cx| {
        w.draw(cx).clear(cx);
        assert!(w.try_find("energy-smoothing-input").is_some());
    });
    other.update(cx, |_, w, cx| w.draw(cx).clear(cx)).unwrap();
    assert_eq!(
        renders.get(),
        before,
        "numeric entry flushed another window"
    );
    cx.simulate_keystrokes("cmd-a");
    cx.simulate_input("0.375");
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    cx.update(|w, cx| {
        w.draw(cx).clear(cx);
        assert_eq!(w.find("energy-smoothing-value").label(), Some("0.375 s"));
    });
    other.update(cx, |_, w, cx| w.draw(cx).clear(cx)).unwrap();
    assert_eq!(
        renders.get(),
        before,
        "numeric commit flushed another window"
    );
}

#[gpui_kit::test]
#[ignore = "frozen release navigation comparison including queued application effects"]
fn navigation_comparison(cx: &mut TestAppContext) {
    use crate::tests::support::measure::measure;
    for (count, focused) in [(8, false), (160, false), (160, true)] {
        let (view, cx, _) = setup(cx);
        cx.update(|w, cx| {
            view.update(cx, |v, cx| {
                for _ in 0..count {
                    v.add_child_layer(LayerKind::Energy, LayerId::Audio, w, cx)
                        .unwrap();
                }
                v.reveal_layer = None;
                v.layer_offset = 0.0;
                v.viewport.zoom(4.0, v.width() / 2.0, v.width());
                cx.notify();
            });
        });
        cx.run_until_parked();
        cx.update(|w, cx| {
            w.render_frame(cx);
            if focused {
                for _ in 0..64 {
                    w.focus_next(cx);
                    w.draw(cx).clear(cx);
                    if w.find("collapse-audio").focused() == Some(true) {
                        break;
                    }
                }
                assert_eq!(w.find("collapse-audio").focused(), Some(true));
            }
        });
        for kind in ["pan", "pinch", "scrub"] {
            let mut step = 0;
            measure(
                &format!("navigate-{kind}-{count}-focus{focused}"),
                8,
                || {
                    step += 1;
                    let direction = if step % 2 == 0 { 1.0 } else { -1.0 };
                    cx.update(|w, cx| {
                        view.update(cx, |v, cx| {
                            let bounds = v.timeline_bounds;
                            let position = point(
                                bounds.center().x + px(direction * 16.0),
                                bounds.top() + px(12.0),
                            );
                            match kind {
                                "pan" => v.scroll(
                                    &ScrollWheelEvent {
                                        position,
                                        delta: ScrollDelta::Pixels(point(
                                            px(direction * 32.0),
                                            px(0.0),
                                        )),
                                        ..Default::default()
                                    },
                                    w,
                                    cx,
                                ),
                                "pinch" => v.pinch(
                                    &PinchEvent {
                                        position,
                                        delta: if step % 2 == 0 { 0.1 } else { 1.0 / 1.1 - 1.0 },
                                        phase: TouchPhase::Moved,
                                        ..Default::default()
                                    },
                                    w,
                                    cx,
                                ),
                                "scrub" => {
                                    v.timeline_mouse_down(position, Modifiers::default(), w, cx)
                                }
                                _ => unreachable!(),
                            }
                        });
                    });
                    cx.run_until_parked();
                    cx.update(|w, cx| w.draw(cx).clear(cx));
                },
            );
        }
    }
}
