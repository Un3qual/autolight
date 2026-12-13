use super::*;
use crate::layers::LayerId;

#[gpui_kit::test]
fn live_settings_grid_replacement_uses_latest_grid_and_one_worker(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    let source = changing_audio();
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            v.sources.set_original(0, source);
            v.select_layer(LayerId::Energy, w, cx);
            v.set_numeric_value(LayerId::Energy, "smoothing", 0.05, cx);
            v.analyze_energy(w, cx);
        })
    });
    cx.run_until_parked();
    let (release, wait) = gate_pair();
    cx.update(|_, cx| {
        view.update(cx, |v, cx| {
            v.grid_visible = true;
            v.layers.energy_mut(LayerId::Energy).unwrap().aggregation = methods::Aggregation::Beat;
            v.jobs.gate = Some(wait);
            v.queue_live_update(LayerId::Energy, true, cx).unwrap();
        })
    });
    cx.run_until_parked();
    let token = view.read_with(cx, |v, _| {
        v.analysis_token(LayerId::Energy).cloned().unwrap()
    });
    cx.update(|w, cx| view.update(cx, |v, cx| v.set_grid(100.0, 0.0, w, cx).unwrap()));
    assert!(token.load(Ordering::Relaxed));
    release();
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        assert_eq!(v.layers.energy_result(&LayerId::Energy).unwrap().run, 2);
        let curve = &v
            .layers
            .energy_result(&LayerId::Energy)
            .unwrap()
            .output
            .as_ref()
            .unwrap()
            .curve;
        assert!(
            (curve.values()[9] - curve.values()[10]).abs() < 1e-5,
            "the first beat extends past 0.5 s at 100 BPM"
        );
        assert!(
            (curve.values()[12] - curve.values()[11]).abs() > 0.01,
            "the next beat starts at 0.6 s"
        );
    });
}

#[gpui_kit::test]
fn live_settings_grid_cancellation_rederives_published_preview(cx: &mut TestAppContext) {
    use gpui_kit::{Modifiers, MouseButton, point, px, size, test::TestWindowExt};
    let (view, cx, _) = setup(cx);
    let source = changing_audio();
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            v.sources.set_original(0, source);
            v.viewport = autolight_audio::viewport::Viewport::new(2.0, v.width());
            v.select_layer(LayerId::Energy, w, cx);
            v.set_grid(120.0, 0.0, w, cx).unwrap();
            v.grid_visible = true;
            v.grid_edit_mode = true;
            v.layers.energy_mut(LayerId::Energy).unwrap().aggregation = methods::Aggregation::Beat;
            v.set_numeric_value(LayerId::Energy, "smoothing", 0.05, cx);
            v.analyze_energy(w, cx);
        })
    });
    cx.run_until_parked();
    let original = view.read_with(cx, |v, _| {
        v.layers
            .energy_result(&LayerId::Energy)
            .unwrap()
            .output
            .clone()
            .unwrap()
    });
    for cancellation in ["escape", "blur", "resize"] {
        let (start, moved) = view.read_with(cx, |v, _| {
            let position = |seconds| {
                point(
                    v.timeline_bounds.origin.x
                        + px(
                            ((seconds - v.viewport.start_seconds) * v.viewport.pixels_per_second)
                                as f32,
                        ),
                    v.timeline_bounds.origin.y + px(27.0),
                )
            };
            (position(1.0), position(1.2))
        });
        let shift = Modifiers {
            shift: true,
            ..Modifiers::default()
        };
        cx.simulate_mouse_down(start, MouseButton::Left, shift);
        cx.simulate_mouse_move(moved, MouseButton::Left, shift);
        cx.run_until_parked();
        cx.executor().advance_clock(Duration::from_millis(80));
        cx.run_until_parked();
        view.read_with(cx, |v, _| {
            assert!(v.grid_drag.is_some());
            assert!((v.grid.bpm - 100.0).abs() < 0.001);
            assert_ne!(
                v.layers
                    .energy_result(&LayerId::Energy)
                    .unwrap()
                    .output
                    .as_ref()
                    .unwrap()
                    .curve
                    .values(),
                original.curve.values()
            );
        });
        match cancellation {
            "escape" => cx.simulate_keystrokes("escape"),
            "blur" => cx.update(|w, cx| {
                w.blur(cx);
                w.render_frame(cx);
            }),
            "resize" => cx.simulate_resize(size(px(1000.0), px(700.0))),
            _ => unreachable!(),
        }
        cx.run_until_parked();
        view.read_with(cx, |v, _| {
            assert!(v.grid_drag.is_none());
            assert_eq!(v.grid.bpm, 120.0);
            let result = v
                .layers
                .energy_result(&LayerId::Energy)
                .unwrap()
                .output
                .as_ref()
                .unwrap();
            assert_eq!(
                result.curve.values(),
                original.curve.values(),
                "{cancellation}"
            );
            assert!(Arc::ptr_eq(
                result.features().unwrap(),
                original.features().unwrap()
            ));
        });
        cx.simulate_mouse_up(moved, MouseButton::Left, Modifiers::default());
    }
}

#[gpui_kit::test]
fn grid_visibility_keeps_full_and_live_energy_scans_current(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    let source = changing_audio();
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            v.sources.set_original(0, source);
            v.select_layer(LayerId::Energy, w, cx);
            v.grid_visible = true;
            v.layers.energy_mut(LayerId::Energy).unwrap().aggregation = methods::Aggregation::Beat;
            v.analyze_energy(w, cx);
            v.toggle_grid(w, cx);
        })
    });
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        assert!(!v.grid_visible);

        assert_eq!(v.layers.energy_result(&LayerId::Energy).unwrap().run, 1);
        assert_eq!(
            v.layers
                .energy_result(&LayerId::Energy)
                .unwrap()
                .output
                .as_ref()
                .unwrap()
                .energy()
                .unwrap()
                .grid,
            Some(v.grid)
        );
        assert!(
            v.layers
                .events_result(&LayerId::Changes)
                .unwrap()
                .output
                .is_some()
        );
    });
    let (release, wait) = gate_pair();
    let token = cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            v.grid_visible = true;
            v.set_numeric_value(LayerId::Energy, "smoothing", 0.4, cx);
            v.jobs.gate = Some(wait);
            v.queue_live_update(LayerId::Energy, true, cx).unwrap();
            let token = v
                .jobs
                .get(&LayerId::Energy)
                .unwrap()
                .token()
                .cloned()
                .unwrap();
            v.toggle_grid(w, cx);
            token
        })
    });
    assert!(!token.load(Ordering::Relaxed));
    release();
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        assert!(!v.grid_visible);

        assert_eq!(v.layers.energy_result(&LayerId::Energy).unwrap().run, 2);
        let output = v
            .layers
            .energy_result(&LayerId::Energy)
            .unwrap()
            .output
            .as_ref()
            .unwrap();
        assert_eq!(output.energy().unwrap().config.smoothing_seconds, 0.4);
        assert_eq!(output.energy().unwrap().grid, Some(v.grid));
        assert!(!v.input_stale(LayerId::Changes));
    });
}

#[gpui_kit::test]
fn live_settings_full_scan_rejects_a_replaced_grid_before_publication(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    let source = changing_audio();
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            v.sources.set_original(0, source);
            v.select_layer(LayerId::Energy, w, cx);
            v.grid_visible = true;
            v.layers.energy_mut(LayerId::Energy).unwrap().aggregation = methods::Aggregation::Beat;
            v.analyze_energy(w, cx);
            v.set_grid(100.0, 0.0, w, cx).unwrap();
        })
    });
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        assert_eq!(v.layers.energy_result(&LayerId::Energy).unwrap().run, 0);
        assert!(
            v.layers
                .energy_result(&LayerId::Energy)
                .unwrap()
                .output
                .is_none()
        );
    });
    cx.update(|w, cx| view.update(cx, |v, cx| v.analyze_energy(w, cx)));
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        assert_eq!(v.layers.energy_result(&LayerId::Energy).unwrap().run, 1)
    });
}
