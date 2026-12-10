use super::*;

#[gpui_kit::test]
fn eq_ui_new_shapes_drag_frequency_gain_and_wheel_q(cx: &mut TestAppContext) {
    use gpui_kit::{Modifiers, MouseButton, point, px};
    let (view, cx, _) = setup(cx);
    let (_dir, id) = add(&view, cx);
    for kind in [BandKind::Notch, BandKind::BandPass, BandKind::TiltShelf] {
        cx.update(|w, cx| view.update(cx, |v, cx| v.add_eq_band(id, kind, w, cx)));
        cx.run_until_parked();
        let before = view.read_with(cx, |v, _| (*v.layers.eq(id).unwrap()).clone());
        let band = *before.bands.last().unwrap();
        let origin = cx.update(|w, cx| {
            w.render_frame(cx);
            w.find(format!("eq-handle-{}", band.id.0)).bounds().center()
        });
        let end = origin + point(px(30.0), px(-8.0));
        cx.simulate_mouse_down(origin, MouseButton::Left, Modifiers::default());
        cx.simulate_mouse_move(end, MouseButton::Left, Modifiers::default());
        cx.simulate_mouse_up(end, MouseButton::Left, Modifiers::default());
        cx.run_until_parked();
        view.read_with(cx, |v, _| {
            let changed = *v.layers.eq(id).unwrap().bands.last().unwrap();
            assert!(
                changed.frequency_millihz > band.frequency_millihz,
                "{kind:?}"
            );
            if kind == BandKind::TiltShelf {
                assert!(changed.gain_millidb > band.gain_millidb);
            } else {
                assert_eq!(changed.gain_millidb, band.gain_millidb);
            }
            assert!(v.filter_output_is_current(id));
        });
        cx.update(|w, cx| {
            view.update(cx, |v, cx| {
                v.undo_cue(&UndoCue, w, cx);
                assert_eq!((*v.layers.eq(id).unwrap()), before);
                v.wheel_eq_band(id, band.id, -16.0, w, cx);
            })
        });
        cx.run_until_parked();
        cx.executor().advance_clock(Duration::from_millis(200));
        cx.run_until_parked();
        cx.update(|w, cx| {
            view.update(cx, |v, cx| {
                assert!(v.layers.eq(id).unwrap().bands.last().unwrap().q_milli > band.q_milli);
                v.undo_cue(&UndoCue, w, cx);
                assert_eq!((*v.layers.eq(id).unwrap()), before);
            })
        });
        cx.run_until_parked();
    }
}

#[gpui_kit::test]
fn eq_ui_cut_handle_accumulates_small_scrolls_into_steps_and_undo_as_one_gesture(
    cx: &mut TestAppContext,
) {
    use gpui_kit::{InputEvent, Modifiers, ScrollDelta, ScrollWheelEvent, TouchPhase, point, px};
    let (view, cx, _) = setup(cx);
    let (_dir, id) = add(&view, cx);
    for index in [0, 1] {
        let before = view.read_with(cx, |v, _| (*v.layers.eq(id).unwrap()).clone());
        let band = before.bands[index];
        for event in 0..4 {
            cx.update(|w, cx| {
                w.render_frame(cx);
                let position = w.find(format!("eq-handle-{}", band.id.0)).bounds().center();
                w.dispatch_event(
                    ScrollWheelEvent {
                        position,
                        delta: ScrollDelta::Pixels(point(px(0.0), px(-4.0))),
                        modifiers: Modifiers::default(),
                        touch_phase: TouchPhase::Moved,
                    }
                    .to_platform_input(),
                    cx,
                );
            });
            cx.run_until_parked();
            view.read_with(cx, |v, _| {
                let current = v.layers.eq(id).unwrap().bands[index];
                let db = current.rolloff.db_per_octave();
                assert_eq!(db, if event < 3 { 24.0 } else { 30.0 });
                assert_eq!(current.q_milli, band.q_milli);
                assert_eq!(current.frequency_millihz, band.frequency_millihz);
                assert!(v.jobs.get(&id).unwrap().token().is_none());
            });
        }
        cx.update(|w, cx| {
            w.render_frame(cx);
            assert!(
                w.find("eq-slope-select")
                    .label()
                    .unwrap()
                    .ends_with(" dB/oct")
            );
        });
        cx.executor().advance_clock(Duration::from_millis(200));
        cx.run_until_parked();
        cx.update(|w, cx| {
            view.update(cx, |v, cx| {
                assert!(v.filter_output_is_current(id));
                v.undo_cue(&UndoCue, w, cx);
                assert_eq!((*v.layers.eq(id).unwrap()), before);
            })
        });
        cx.run_until_parked();
    }
}

#[gpui_kit::test]
fn eq_ui_cut_slope_wheel_bounds_reverse_and_cancel(cx: &mut TestAppContext) {
    use crate::processing::eq::Rolloff;
    use crate::processing::eq::settings::BandId;
    let (view, cx, _) = setup(cx);
    let (_dir, id) = add(&view, cx);
    let before = view.read_with(cx, |v, _| (*v.layers.eq(id).unwrap()).clone());
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            v.wheel_eq_band(id, BandId(1), -f32::MAX, w, cx);
            assert_eq!(
                v.layers.eq(id).unwrap().bands[0].rolloff,
                Rolloff::Brickwall
            );
            v.wheel_eq_band(id, BandId(1), 16.0, w, cx);
            assert_eq!(
                v.layers.eq(id).unwrap().bands[0].rolloff.db_per_octave(),
                96.0
            );
            v.wheel_eq_band(id, BandId(1), f32::MAX, w, cx);
            assert_eq!(v.layers.eq(id).unwrap().bands[0].rolloff, Rolloff::Db6);
            v.wheel_eq_band(id, BandId(1), -16.0, w, cx);
            assert_eq!(
                v.layers.eq(id).unwrap().bands[0].rolloff.db_per_octave(),
                12.0
            );
            v.cancel_eq_gesture(w, cx);
            assert_eq!((*v.layers.eq(id).unwrap()), before);
            for delta in [f32::NAN, f32::INFINITY, 0.0] {
                v.wheel_eq_band(id, BandId(1), delta, w, cx);
                assert_eq!((*v.layers.eq(id).unwrap()), before);
            }
            v.wheel_eq_band(id, BandId(1), -16.0, w, cx);
            assert_eq!(
                v.layers.eq(id).unwrap().bands[0].rolloff.db_per_octave(),
                30.0
            );
            assert_eq!(v.layers.eq(id).unwrap().bands[1], before.bands[1]);
            v.cancel_eq_gesture(w, cx);
        })
    });
    cx.run_until_parked();
    cx.executor().advance_clock(Duration::from_millis(200));
    cx.run_until_parked();
    view.read_with(cx, |v, _| assert_eq!((*v.layers.eq(id).unwrap()), before));
}

#[gpui_kit::test]
fn eq_ui_cut_wheel_during_drag_preserves_slope_and_commits_one_undo(cx: &mut TestAppContext) {
    use crate::processing::eq::settings::BandId;
    use gpui_kit::{Modifiers, MouseButton, point, px};
    let (view, cx, _) = setup(cx);
    let (_dir, id) = add(&view, cx);
    let before = view.read_with(cx, |v, _| (*v.layers.eq(id).unwrap()).clone());
    let origin = cx.update(|w, cx| {
        w.render_frame(cx);
        w.find("eq-handle-1").bounds().center()
    });
    cx.simulate_mouse_down(origin, MouseButton::Left, Modifiers::default());
    cx.update(|w, cx| view.update(cx, |v, cx| v.wheel_eq_band(id, BandId(1), -32.0, w, cx)));
    let end = origin + point(px(30.0), px(0.0));
    cx.simulate_mouse_move(end, MouseButton::Left, Modifiers::default());
    cx.run_until_parked();
    cx.executor().advance_clock(Duration::from_millis(250));
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        assert_eq!(v.eq_drag_layer(), Some(id));
        let b = v.layers.eq(id).unwrap().bands[0];
        assert_eq!(b.rolloff.db_per_octave(), 36.0);
        assert!(b.frequency_millihz > before.bands[0].frequency_millihz);
        assert_eq!(b.q_milli, before.bands[0].q_milli);
    });
    cx.simulate_mouse_up(end, MouseButton::Left, Modifiers::default());
    cx.run_until_parked();
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            assert!(v.filter_output_is_current(id));
            v.undo_cue(&UndoCue, w, cx);
            assert_eq!((*v.layers.eq(id).unwrap()), before);
        })
    });
    cx.run_until_parked();
}

#[gpui_kit::test]
fn frequency_filter_ui_gesture_history_and_text_keys(cx: &mut TestAppContext) {
    use gpui_kit::{Modifiers, MouseButton, point};
    let (view, cx, _) = setup(cx);
    let (_dir, id) = add(&view, cx);
    cx.update(|w, cx| view.update(cx, |v, cx| v.add_eq_band(id, BandKind::Bell, w, cx)));
    cx.run_until_parked();
    let before = view.read_with(cx, |v, _| (*v.layers.eq(id).unwrap()).clone());
    let b = cx.update(|w, cx| {
        w.render_frame(cx);
        w.find("eq-gain-value").bounds()
    });
    let pos = |f: f32| point(b.center().x, b.center().y - gpui_kit::px(f * 100.0));
    cx.simulate_mouse_down(pos(0.0), MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_move(pos(0.35), MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_move(pos(0.45), MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_up(pos(0.45), MouseButton::Left, Modifiers::default());
    cx.run_until_parked();
    let after = view.read_with(cx, |v, _| (*v.layers.eq(id).unwrap()).clone());
    assert_ne!(before, after);
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            v.undo_cue(&UndoCue, w, cx);
            assert_eq!((*v.layers.eq(id).unwrap()).clone(), before);
            v.redo_cue(&RedoCue, w, cx);
            assert_eq!((*v.layers.eq(id).unwrap()).clone(), after);
        })
    });
    cx.run_until_parked();
    cx.update(|w, cx| w.double_click("eq-frequency-value", cx));
    cx.simulate_keystrokes("cmd-a");
    cx.simulate_input("123");
    cx.simulate_keystrokes("space");
    view.read_with(cx, |v, _| assert!(!v.playback.desired().playing));
    cx.simulate_keystrokes("escape");
}
#[gpui_kit::test]
fn eq_ui_graph_gestures_and_history(cx: &mut TestAppContext) {
    use gpui_kit::{Modifiers, MouseButton, point, px};
    let (view, cx, _) = setup(cx);
    let (_dir, id) = add(&view, cx);
    cx.update(|w, cx| view.update(cx, |v, cx| v.add_eq_band(id, BandKind::Bell, w, cx)));
    cx.run_until_parked();
    let (before, handle, plot) = cx.update(|w, cx| {
        w.render_frame(cx);
        let before = view.read_with(cx, |v, _| (*v.layers.eq(id).unwrap()).clone());
        (
            before,
            w.find("eq-handle-3").bounds().center(),
            w.find("eq-plot").bounds(),
        )
    });
    cx.simulate_mouse_down(handle, MouseButton::Left, Modifiers::default());
    let position = point(
        plot.left() + plot.size.width * 0.72,
        plot.top() + plot.size.height * 0.25,
    );
    cx.simulate_mouse_move(position, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_move(
        point(plot.right() + px(30.0), position.y),
        MouseButton::Left,
        Modifiers::default(),
    );
    cx.simulate_mouse_up(position, MouseButton::Left, Modifiers::default());
    cx.run_until_parked();
    let after = view.read_with(cx, |v, cx| {
        assert!(!v.filter_editor(id).unwrap().gesture_active(cx));
        let s = (*v.layers.eq(id).unwrap()).clone();
        assert!(s.bands[2].gain_millidb > 0);
        assert!(s.bands[2].frequency_millihz > before.bands[2].frequency_millihz);
        s
    });
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            v.undo_cue(&UndoCue, w, cx);
            assert_eq!((*v.layers.eq(id).unwrap()), before);
            v.redo_cue(&RedoCue, w, cx);
            assert_eq!((*v.layers.eq(id).unwrap()), after);
        })
    });
    cx.run_until_parked();
}

#[gpui_kit::test]
fn eq_ui_graph_wheel_has_one_idle_boundary_and_history(cx: &mut TestAppContext) {
    use gpui_kit::{InputEvent, Modifiers, ScrollDelta, ScrollWheelEvent, TouchPhase, point, px};
    let (view, cx, _) = setup(cx);
    let (_dir, id) = add(&view, cx);
    cx.update(|w, cx| view.update(cx, |v, cx| v.add_eq_band(id, BandKind::Bell, w, cx)));
    cx.run_until_parked();
    let before = view.read_with(cx, |v, _| (*v.layers.eq(id).unwrap()).clone());
    cx.update(|w, cx| {
        w.render_frame(cx);
        let position = w.find("eq-handle-3").bounds().center();
        for _ in 0..3 {
            w.dispatch_event(
                ScrollWheelEvent {
                    position,
                    delta: ScrollDelta::Pixels(point(px(0.0), px(-16.0))),
                    modifiers: Modifiers::default(),
                    touch_phase: TouchPhase::Moved,
                }
                .to_platform_input(),
                cx,
            );
        }
    });
    cx.run_until_parked();
    view.read_with(cx, |v, cx| {
        assert!(v.filter_editor(id).unwrap().gesture_active(cx));
        assert!(v.jobs.get(&id).unwrap().token().is_none());
        assert!(!v.processing_visible(id));
    });
    cx.executor().advance_clock(Duration::from_millis(199));
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        assert!(v.jobs.get(&id).unwrap().token().is_none())
    });
    cx.executor().advance_clock(Duration::from_millis(1));
    cx.run_until_parked();
    view.read_with(cx, |v, cx| {
        assert!(!v.filter_editor(id).unwrap().gesture_active(cx));
        assert!(v.filter_output_is_current(id));
        assert_ne!(
            v.layers.eq(id).unwrap().bands[2].q_milli,
            before.bands[2].q_milli
        );
    });
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            v.undo_cue(&UndoCue, w, cx);
            assert_eq!((*v.layers.eq(id).unwrap()), before);
        })
    });
    cx.run_until_parked();
}
#[gpui_kit::test]
fn eq_ui_graph_double_click_delete_and_removal_during_wheel(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    cx.update(|_, cx| cx.bind_keys(crate::app::workspace::editing_bindings()));
    let (_dir, id) = add(&view, cx);
    for key in ["backspace", "delete"] {
        cx.update(|w, cx| {
            w.render_frame(cx);
            w.double_click("eq-plot", cx);
        });
        cx.run_until_parked();
        view.read_with(cx, |v, _| {
            assert_eq!(v.layers.eq(id).unwrap().bands.len(), 3)
        });
        cx.simulate_keystrokes(key);
        cx.run_until_parked();
        view.read_with(cx, |v, _| {
            assert_eq!(v.layers.eq(id).unwrap().bands.len(), 2)
        });
    }
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            v.add_eq_band(id, BandKind::Bell, w, cx);
            let band = v.filter_editor(id).unwrap().popup.selected().unwrap();
            v.wheel_eq_band(id, band, -20.0, w, cx);
            v.remove_layer(id, w, cx);
        })
    });
    cx.run_until_parked();
    cx.executor().advance_clock(Duration::from_secs(1));
    cx.run_until_parked();
    view.read_with(cx, |v, cx| {
        assert!(v.filter_editor(id).is_none());
        assert!(!v.history_parameter_dragging(cx));
    });
}

#[gpui_kit::test]
fn eq_ui_curve_drag_creation_threshold_history_and_escape(cx: &mut TestAppContext) {
    use crate::processing::eq::graph::GraphDomain;
    use crate::processing::eq::graph::y_at;
    use gpui_kit::{Modifiers, MouseButton, point, px};
    let (view, cx, _) = setup(cx);
    let (_dir, id) = add(&view, cx);
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            let mut settings = Settings::default();
            settings.bands.clear();
            settings.add_band(BandKind::Bell, 1000.0, 48000).unwrap();
            settings.bands[0].gain_millidb = 6000;
            v.request_frequency_filter(id, settings, true, cx).unwrap();
            v.sync_filter_editor(id, w, cx);
        })
    });
    cx.run_until_parked();
    cx.update(|w, cx| {
        w.render_frame(cx);
        w.click("eq-close-popup", cx);
    });
    let (before, plot, origin) = cx.update(|w, cx| {
        w.render_frame(cx);
        let plot = view.read_with(cx, |v, _| {
            v.filter_editor(id).unwrap().graph_bounds.get().unwrap()
        });
        let before = view.read_with(cx, |v, _| (*v.layers.eq(id).unwrap()).clone());
        let domain = GraphDomain::new(48000).unwrap();
        let x = 0.68;
        let gain = before
            .compile(48000)
            .unwrap()
            .response_db(domain.frequency_at(x)) as f32;
        (
            before,
            plot,
            point(
                plot.left() + plot.size.width * x,
                plot.top() + plot.size.height * y_at(gain),
            ),
        )
    });
    cx.simulate_mouse_down(origin, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_move(
        point(origin.x + px(2.0), origin.y),
        MouseButton::Left,
        Modifiers::default(),
    );
    cx.simulate_mouse_up(origin, MouseButton::Left, Modifiers::default());
    cx.run_until_parked();
    view.read_with(cx, |v, _| assert_eq!((*v.layers.eq(id).unwrap()), before));
    cx.simulate_mouse_down(origin, MouseButton::Left, Modifiers::default());
    // Move along the curve first: a new bell starts flat, preserving existing response.
    cx.simulate_mouse_move(
        point(origin.x + px(5.0), origin.y),
        MouseButton::Left,
        Modifiers::default(),
    );
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        let state = v.layers.eq(id).unwrap();
        assert_eq!(state.bands.len(), 2);
        assert_eq!(state.bands[1].gain_millidb, 0);
        assert!(v.jobs.get(&id).unwrap().token().is_none());
    });
    let end = point(origin.x + px(30.0), origin.y - plot.size.height * 0.15);
    cx.simulate_mouse_move(end, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_up(end, MouseButton::Left, Modifiers::default());
    cx.run_until_parked();
    let after = view.read_with(cx, |v, _| {
        let s = v.layers.eq(id).unwrap();
        assert!(v.filter_output_is_current(id));
        assert!(
            (s.bands[1].gain_db() - 7.2).abs() < 0.01,
            "gain {} plot {:?} current {:?}",
            s.bands[1].gain_db(),
            plot,
            v.filter_editor(id).unwrap().graph_bounds.get()
        );
        s.clone()
    });
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            v.undo_cue(&UndoCue, w, cx);
            assert_eq!((*v.layers.eq(id).unwrap()), before);
            v.redo_cue(&RedoCue, w, cx);
            assert_eq!((*v.layers.eq(id).unwrap()), after);
            v.undo_cue(&UndoCue, w, cx);
        })
    });
    cx.run_until_parked();
    cx.simulate_mouse_down(origin, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_move(end, MouseButton::Left, Modifiers::default());
    cx.simulate_keystrokes("escape");
    cx.simulate_mouse_up(end, MouseButton::Left, Modifiers::default());
    cx.run_until_parked();
    view.read_with(cx, |v, cx| {
        assert_eq!((*v.layers.eq(id).unwrap()), before);
        assert!(!v.filter_editor(id).unwrap().gesture_active(cx));
    });
}

#[gpui_kit::test]
fn eq_ui_edge_handle_click_preserves_exact_frequency_and_drag_is_relative(cx: &mut TestAppContext) {
    use gpui_kit::{Modifiers, MouseButton, point, px};
    let (view, cx, _) = setup(cx);
    let (_dir, id) = add(&view, cx);
    for hz in [10.0, 23000.0] {
        cx.update(|w, cx| {
            view.update(cx, |v, cx| {
                let mut b = v.layers.eq(id).unwrap().bands[0];
                b.frequency_millihz = (hz * 1000.0) as u64;
                v.edit_eq_band(id, b, true, w, cx).unwrap();
                v.filter_editor_mut(id).unwrap().popup.hide();
            })
        });
        cx.run_until_parked();
        let (position, width, before) = cx.update(|w, cx| {
            w.render_frame(cx);
            let position = w.find("eq-handle-1").bounds().center();
            view.read_with(cx, |v, _| {
                (
                    position,
                    v.filter_editor(id)
                        .unwrap()
                        .graph_bounds
                        .get()
                        .unwrap()
                        .size
                        .width,
                    (*v.layers.eq(id).unwrap()).clone(),
                )
            })
        });
        cx.simulate_mouse_down(position, MouseButton::Left, Modifiers::default());
        cx.simulate_mouse_up(position, MouseButton::Left, Modifiers::default());
        cx.run_until_parked();
        view.read_with(cx, |v, _| assert_eq!((*v.layers.eq(id).unwrap()), before));
        let end = point(
            position.x + px(if hz < 20.0 { 5.0 } else { -5.0 }),
            position.y,
        );
        cx.simulate_mouse_down(position, MouseButton::Left, Modifiers::default());
        cx.simulate_mouse_move(end, MouseButton::Left, Modifiers::default());
        cx.simulate_mouse_up(end, MouseButton::Left, Modifiers::default());
        cx.run_until_parked();
        let expected = hz * 1000.0_f32.powf(f32::from(end.x - position.x) / f32::from(width));
        view.read_with(cx, |v, _| {
            let actual = v.layers.eq(id).unwrap().bands[0].frequency_hz();
            assert!((actual - expected).abs() < 0.01, "{actual} {expected}");
        });
    }
}

#[gpui_kit::test]
fn eq_ui_wheel_during_pointer_drag_preserves_q_and_pointer_owner(cx: &mut TestAppContext) {
    use gpui_kit::{Modifiers, MouseButton, point, px};
    let (view, cx, _) = setup(cx);
    let (_dir, id) = add(&view, cx);
    cx.update(|w, cx| view.update(cx, |v, cx| v.add_eq_band(id, BandKind::Bell, w, cx)));
    cx.run_until_parked();
    let origin = cx.update(|w, cx| {
        w.render_frame(cx);
        w.find("eq-handle-3").bounds().center()
    });
    cx.simulate_mouse_down(origin, MouseButton::Left, Modifiers::default());
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            v.wheel_eq_band(id, crate::processing::eq::settings::BandId(3), -16.0, w, cx)
        })
    });
    cx.run_until_parked();
    let q = view.read_with(cx, |v, _| v.layers.eq(id).unwrap().bands[2].q_milli);
    assert!(q > 1000);
    cx.simulate_mouse_move(
        point(origin.x + px(10.0), origin.y - px(5.0)),
        MouseButton::Left,
        Modifiers::default(),
    );
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        assert_eq!(v.layers.eq(id).unwrap().bands[2].q_milli, q)
    });
    cx.executor().advance_clock(Duration::from_millis(250));
    cx.run_until_parked();
    view.read_with(cx, |v, _| assert_eq!(v.eq_drag_layer(), Some(id)));
    cx.simulate_mouse_up(origin, MouseButton::Left, Modifiers::default());
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        assert_eq!(v.eq_drag_layer(), None);
        assert!(v.filter_output_is_current(id));
    });
}

#[gpui_kit::test]
fn eq_ui_graph_creation_chooses_type_from_position(cx: &mut TestAppContext) {
    use gpui_kit::point;
    let (view, cx, _) = setup(cx);
    let (_dir, id) = add(&view, cx);
    for (x, kind) in [
        (0.01, BandKind::HighPass),
        (0.12, BandKind::LowShelf),
        (0.5, BandKind::Bell),
        (0.88, BandKind::HighShelf),
        (0.99, BandKind::LowPass),
    ] {
        cx.update(|w, cx| {
            w.render_frame(cx);
            let b = w.find("eq-plot").bounds();
            view.update(cx, |v, cx| {
                v.add_eq_band_at(id, point(b.left() + b.size.width * x, b.center().y), w, cx);
                assert_eq!(v.layers.eq(id).unwrap().bands.last().unwrap().kind, kind);
                let band = v.filter_editor(id).unwrap().popup.selected().unwrap();
                v.remove_eq_band(id, band, w, cx);
            });
        });
        cx.run_until_parked();
    }
}

#[gpui_kit::test]
fn eq_ui_q_handle_drag_preserves_frequency_wheel_and_history(cx: &mut TestAppContext) {
    use gpui_kit::{Modifiers, MouseButton, point, px};
    let (view, cx, _) = setup(cx);
    let (_dir, id) = add(&view, cx);
    for kind in [
        BandKind::Notch,
        BandKind::BandPass,
        BandKind::LowPass,
        BandKind::HighPass,
    ] {
        cx.update(|w, cx| view.update(cx, |v, cx| v.add_eq_band(id, kind, w, cx)));
        cx.run_until_parked();
        let before = view.read_with(cx, |v, _| (*v.layers.eq(id).unwrap()).clone());
        let band = *before.bands.last().unwrap();
        let origin = cx.update(|w, cx| {
            w.render_frame(cx);
            w.find(format!("eq-handle-{}", band.id.0)).bounds().center()
        });
        cx.simulate_mouse_down(origin, MouseButton::Left, Modifiers::default());
        cx.simulate_mouse_move(
            origin + point(px(0.0), px(-30.0)),
            MouseButton::Left,
            Modifiers::default(),
        );
        cx.run_until_parked();
        let q = view.read_with(cx, |v, _| {
            let b = *v.layers.eq(id).unwrap().bands.last().unwrap();
            assert!(
                b.q_milli > band.q_milli,
                "{kind:?}: vertical drag must change Q"
            );
            assert_eq!(b.frequency_millihz, band.frequency_millihz);
            assert_eq!(b.gain_millidb, band.gain_millidb);
            b.q_milli
        });
        cx.update(|w, cx| view.update(cx, |v, cx| v.wheel_eq_band(id, band.id, -16.0, w, cx)));
        cx.run_until_parked();
        cx.simulate_mouse_move(
            origin + point(px(0.0), px(-60.0)),
            MouseButton::Left,
            Modifiers::default(),
        );
        cx.run_until_parked();
        view.read_with(cx, |v, _| {
            let b = *v.layers.eq(id).unwrap().bands.last().unwrap();
            assert!(b.q_milli > q);
            if kind.is_cut() {
                assert_eq!(b.rolloff, crate::processing::eq::Rolloff::Db30);
            }
        });
        cx.simulate_mouse_up(
            origin + point(px(0.0), px(-60.0)),
            MouseButton::Left,
            Modifiers::default(),
        );
        cx.run_until_parked();
        cx.update(|w, cx| {
            view.update(cx, |v, cx| {
                assert!(v.filter_output_is_current(id));
                v.undo_cue(&UndoCue, w, cx);
                assert_eq!((*v.layers.eq(id).unwrap()), before);
            })
        });
        cx.run_until_parked();
    }
}

#[gpui_kit::test]
fn eq_ui_cut_q_one_pole_and_drag_limits_cancel(cx: &mut TestAppContext) {
    use crate::processing::eq::Rolloff;
    use crate::processing::eq::settings::BandId;
    use gpui_kit::{point, px};
    let (view, cx, _) = setup(cx);
    let (_dir, id) = add(&view, cx);
    let band_id = BandId(1);
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            v.select_eq_band(id, band_id, w, cx);
            v.choose_eq_settings(id, None, Some(Rolloff::Db6), false, w, cx);
        });
    });
    cx.run_until_parked();
    let origin = cx.update(|w, cx| {
        w.render_frame(cx);
        w.double_click("eq-q-value", cx);
        w.find("eq-handle-1").bounds().center()
    });
    cx.run_until_parked();
    cx.update(|w, cx| {
        w.render_frame(cx);
        assert!(w.try_find("eq-q-input").is_none(), "One-pole Q is disabled");
        view.update(cx, |v, cx| {
            let before = (*v.layers.eq(id).unwrap()).clone();
            v.begin_eq_drag(id, band_id, origin, w, cx);
            v.move_eq_drag(origin + point(px(0.0), px(-50.0)), w, cx);
            assert_eq!((*v.layers.eq(id).unwrap()), before);
            v.cancel_eq_gesture(w, cx);
            v.choose_eq_settings(id, None, Some(Rolloff::Db12), false, w, cx);
        });
    });
    cx.run_until_parked();
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            let before = (*v.layers.eq(id).unwrap()).clone();
            v.begin_eq_drag(id, band_id, origin, w, cx);
            let high = origin + point(px(0.0), px(-10000.0));
            v.move_eq_drag(high, w, cx);
            assert_eq!(v.layers.eq(id).unwrap().bands[0].q_milli, 20000);
            v.move_eq_drag(high, w, cx);
            assert_eq!(v.layers.eq(id).unwrap().bands[0].q_milli, 20000);
            v.move_eq_drag(high + point(px(0.0), px(5.0)), w, cx);
            assert!(v.layers.eq(id).unwrap().bands[0].q_milli < 20000);
            let low = origin + point(px(0.0), px(10000.0));
            v.move_eq_drag(low, w, cx);
            assert_eq!(v.layers.eq(id).unwrap().bands[0].q_milli, 100);
            v.move_eq_drag(low - point(px(0.0), px(5.0)), w, cx);
            assert!(v.layers.eq(id).unwrap().bands[0].q_milli > 100);
            v.cancel_eq_gesture(w, cx);
            assert_eq!((*v.layers.eq(id).unwrap()), before);
        });
    });
    cx.run_until_parked();
    view.read_with(cx, |v, _| assert!(v.filter_output_is_current(id)));
}

#[gpui_kit::test]
fn eq_ui_nonuniform_response_samples_and_segments_hit_the_drawn_curve(cx: &mut TestAppContext) {
    use crate::processing::eq::graph::Curves;
    use gpui_kit::point;
    let (view, cx, _) = setup(cx);
    let (_dir, id) = add(&view, cx);
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            let mut settings = Settings::default();
            settings.bands.clear();
            for i in 0..14 {
                settings
                    .add_band(BandKind::Bell, 50.0 + i as f32 * 20.0, 48000)
                    .unwrap();
            }
            settings.add_band(BandKind::Notch, 6000.0, 48000).unwrap();
            settings.bands.last_mut().unwrap().q_milli = 20000;
            v.request_frequency_filter(id, settings, true, cx).unwrap();
            v.sync_filter_editor(id, w, cx);
            v.filter_editor_mut(id).unwrap().popup.hide();
        })
    });
    cx.run_until_parked();
    cx.update(|w, cx| {
        w.render_frame(cx);
        view.update(cx, |v, cx| {
            let plot = v.filter_editor(id).unwrap().graph_bounds.get().unwrap();
            let settings = (*v.layers.eq(id).unwrap()).clone();
            let curves = Curves::new(&settings, v.eq_sample_rate(id)).unwrap();
            let samples = &curves.combined;
            // The right shoulder of the narrow notch is displaced by the extra
            // center samples far to its left in the former index-based lookup.
            let index = samples
                .iter()
                .position(|&(x, _)| x == 424.0 / 511.0)
                .unwrap();
            let sample = samples[index];
            let next = samples[index + 1];
            let segment_midpoint = ((sample.0 + next.0) / 2.0, (sample.1 + next.1) / 2.0);
            let screen = |(x, y)| {
                point(
                    plot.left() + plot.size.width * x,
                    plot.top() + plot.size.height * y,
                )
            };
            for target in [sample, segment_midpoint] {
                v.arm_eq_creation(id, screen(target), w, cx);
                assert!(
                    v.filter_editor(id)
                        .unwrap()
                        .graph_drag
                        .as_ref()
                        .is_some_and(|d| d.band.is_none()),
                    "drawn curve point {target:?}"
                );
                v.finish_eq_gesture(w, cx);
                assert_eq!((*v.layers.eq(id).unwrap()), settings);
            }
            // This is the displaced line produced by the former uniform-index lookup.
            let f = sample.0 * (samples.len() - 1) as f32;
            let i = f.floor() as usize;
            let displaced_y = samples[i].1 + (samples[i + 1].1 - samples[i].1) * (f - i as f32);
            assert!((displaced_y - sample.1).abs() * f32::from(plot.size.height) > 8.0);
            v.arm_eq_creation(id, screen((sample.0, displaced_y)), w, cx);
            assert!(v.filter_editor(id).unwrap().graph_drag.is_none());
        });
    });
}

#[gpui_kit::test]
fn eq_ui_handle_and_wheel_deactivation_preserves_edits_as_one_undo(cx: &mut TestAppContext) {
    use crate::processing::eq::settings::BandId;
    use gpui_kit::{Modifiers, MouseButton, point, px};
    let (view, cx, _) = setup(cx);
    let (_dir, id) = add(&view, cx);
    cx.update(|w, cx| {
        w.activate_window();
        view.update(cx, |v, cx| {
            v.add_eq_band(id, BandKind::Bell, w, cx);
            v.history.clear();
            v.record_history(cx);
        });
    });
    cx.run_until_parked();
    let before = view.read_with(cx, |v, _| (*v.layers.eq(id).unwrap()).clone());
    let origin = cx.update(|w, cx| {
        w.render_frame(cx);
        w.find("eq-handle-3").bounds().center()
    });
    cx.simulate_mouse_down(origin, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_move(
        point(origin.x + px(30.0), origin.y - px(10.0)),
        MouseButton::Left,
        Modifiers::default(),
    );
    cx.update(|w, cx| view.update(cx, |v, cx| v.wheel_eq_band(id, BandId(3), -20.0, w, cx)));
    cx.run_until_parked();
    let (after, generation) = view.read_with(cx, |v, cx| {
        assert!(v.filter_editor(id).unwrap().gesture_active(cx));
        let after = (*v.layers.eq(id).unwrap()).clone();
        assert_ne!(
            after.bands[2].frequency_millihz,
            before.bands[2].frequency_millihz
        );
        assert_ne!(after.bands[2].gain_millidb, before.bands[2].gain_millidb);
        assert_ne!(after.bands[2].q_milli, before.bands[2].q_milli);
        (after, v.filter_editor(id).unwrap().wheel_generation)
    });
    cx.deactivate_window();
    cx.run_until_parked();
    view.read_with(cx, |v, cx| {
        assert_graph_gesture_finished(v, id, cx);
        assert_ne!(v.filter_editor(id).unwrap().wheel_generation, generation);
        assert_eq!((*v.layers.eq(id).unwrap()), after);
        assert!(v.filter_output_is_current(id));
    });
    cx.executor().advance_clock(Duration::from_secs(1));
    cx.run_until_parked();
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            v.undo_cue(&UndoCue, w, cx);
            assert_eq!((*v.layers.eq(id).unwrap()), before);
            assert!(!v.history.can_undo());
            v.redo_cue(&RedoCue, w, cx);
            assert_eq!((*v.layers.eq(id).unwrap()), after);
        })
    });
}

#[gpui_kit::test]
fn eq_ui_wheel_deactivation_retires_old_idle_timers(cx: &mut TestAppContext) {
    use gpui_kit::{InputEvent, Modifiers, ScrollDelta, ScrollWheelEvent, TouchPhase, point, px};
    let (view, cx, _) = setup(cx);
    let (_dir, id) = add(&view, cx);
    cx.update(|w, cx| {
        w.activate_window();
        view.update(cx, |v, cx| {
            v.history.clear();
            v.record_history(cx)
        });
    });
    let before = view.read_with(cx, |v, _| (*v.layers.eq(id).unwrap()).clone());
    let wheel = |cx: &mut VisualTestContext| {
        cx.update(|w, cx| {
            w.render_frame(cx);
            w.dispatch_event(
                ScrollWheelEvent {
                    position: w.find("eq-handle-1").bounds().center(),
                    delta: ScrollDelta::Pixels(point(px(0.0), px(-20.0))),
                    modifiers: Modifiers::default(),
                    touch_phase: TouchPhase::Moved,
                }
                .to_platform_input(),
                cx,
            );
        })
    };
    wheel(cx);
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        assert!(v.filter_editor(id).unwrap().wheel_start.is_some());
        assert_ne!(v.filter_editor(id).unwrap().wheel_slope_remainder, 0.0);
    });
    cx.executor().advance_clock(Duration::from_millis(100));
    cx.deactivate_window();
    cx.run_until_parked();
    let first = view.read_with(cx, |v, cx| {
        assert_graph_gesture_finished(v, id, cx);
        assert!(v.filter_output_is_current(id));
        (*v.layers.eq(id).unwrap()).clone()
    });
    assert_ne!(first, before);
    cx.update(|w, _| w.activate_window());
    wheel(cx);
    cx.run_until_parked();
    cx.executor().advance_clock(Duration::from_millis(100));
    cx.run_until_parked();
    view.read_with(cx, |v, cx| {
        assert!(
            v.filter_editor(id).unwrap().gesture_active(cx),
            "old idle timer must not finish the new gesture"
        )
    });
    cx.deactivate_window();
    cx.run_until_parked();
    let second = view.read_with(cx, |v, cx| {
        assert_graph_gesture_finished(v, id, cx);
        (*v.layers.eq(id).unwrap()).clone()
    });
    assert_ne!(second, first);
    cx.executor().advance_clock(Duration::from_secs(1));
    cx.run_until_parked();
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            v.undo_cue(&UndoCue, w, cx);
            assert_eq!((*v.layers.eq(id).unwrap()), first);
            v.undo_cue(&UndoCue, w, cx);
            assert_eq!((*v.layers.eq(id).unwrap()), before);
            assert!(!v.history.can_undo());
        })
    });
}

#[gpui_kit::test]
fn eq_ui_creation_deactivation_commits_only_after_the_movement_threshold(cx: &mut TestAppContext) {
    use gpui_kit::{Modifiers, MouseButton, point, px};
    let (view, cx, _) = setup(cx);
    let (_dir, id) = add(&view, cx);
    for moved in [false, true] {
        cx.update(|w, cx| {
            w.activate_window();
            view.update(cx, |v, cx| {
                let mut settings = Settings::default();
                settings.bands.clear();
                settings.add_band(BandKind::Bell, 1000.0, 48000).unwrap();
                v.request_frequency_filter(id, settings, true, cx).unwrap();
                v.sync_filter_editor(id, w, cx);
                v.filter_editor_mut(id).unwrap().popup.hide();
                v.history.clear();
                v.record_history(cx);
            });
        });
        cx.run_until_parked();
        let before = view.read_with(cx, |v, _| (*v.layers.eq(id).unwrap()).clone());
        let origin = cx.update(|w, cx| {
            w.render_frame(cx);
            let plot = view.read_with(cx, |v, _| {
                v.filter_editor(id).unwrap().graph_bounds.get().unwrap()
            });
            point(
                plot.left() + plot.size.width * 0.65,
                plot.top() + plot.size.height * 0.5,
            )
        });
        cx.simulate_mouse_down(origin, MouseButton::Left, Modifiers::default());
        if moved {
            cx.simulate_mouse_move(
                point(origin.x + px(25.0), origin.y - px(20.0)),
                MouseButton::Left,
                Modifiers::default(),
            );
        }
        cx.run_until_parked();
        view.read_with(cx, |v, cx| {
            assert!(v.filter_editor(id).unwrap().gesture_active(cx));
            assert_eq!(
                v.layers.eq(id).unwrap().bands.len(),
                if moved { 2 } else { 1 }
            );
        });
        cx.deactivate_window();
        cx.run_until_parked();
        cx.update(|w, cx| {
            view.update(cx, |v, cx| {
                assert_graph_gesture_finished(v, id, cx);
                assert!(v.filter_output_is_current(id));
                assert_eq!(v.history.can_undo(), moved);
                if moved {
                    let after = (*v.layers.eq(id).unwrap()).clone();
                    assert_eq!(after.bands[1].kind, BandKind::Bell);
                    v.undo_cue(&UndoCue, w, cx);
                    assert_eq!((*v.layers.eq(id).unwrap()), before);
                    assert!(!v.history.can_undo());
                    v.redo_cue(&RedoCue, w, cx);
                    assert_eq!((*v.layers.eq(id).unwrap()), after);
                } else {
                    assert_eq!((*v.layers.eq(id).unwrap()), before);
                }
            })
        });
        cx.simulate_mouse_up(origin, MouseButton::Left, Modifiers::default());
        cx.run_until_parked();
    }
}
