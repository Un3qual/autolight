use crate::{
    app::workspace::Workspace,
    layers::{LayerId, LayerKind},
    processing::event_detection::{DetectorKind, DetectorSettings},
    tests::support::{install_energy_steps as publish, setup},
};
use autolight_analysis::signal_curve::SignalCurve;
use gpui_kit::{
    Entity, Modifiers, MouseButton, TestAppContext, VisualTestContext, point, px,
    test::TestWindowExt,
};
use std::{sync::Arc, time::Duration};
fn add_changes(
    view: &Entity<Workspace>,
    cx: &mut VisualTestContext,
) -> (LayerId, Arc<SignalCurve>) {
    let curve = cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            let curve = publish(v);
            v.reconcile_dependents(LayerId::Energy, cx);
            v.select_layer(LayerId::Changes, w, cx);
            curve
        })
    });
    cx.run_until_parked();
    (LayerId::Changes, curve)
}
#[gpui_kit::test]
fn grid_visibility_preserves_energy_children_and_selection(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    let curve = cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            let curve = crate::tests::support::install_grid_energy(v);
            v.reconcile_dependents(LayerId::Energy, cx);
            v.select_layer(LayerId::Changes, w, cx);
            curve
        })
    });
    cx.run_until_parked();
    let (parent, child, selection, runs) = cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            v.select_event_at(LayerId::Changes, 5.0 * v.viewport.pixels_per_second, w, cx);
            assert!(v.event_selection().is_some());
            v.grid_edit_mode = true;
            v.snap_enabled = true;

            (
                v.layers
                    .energy_result(&LayerId::Energy)
                    .unwrap()
                    .output
                    .clone()
                    .unwrap(),
                v.layers
                    .events_result(&LayerId::Changes)
                    .unwrap()
                    .output
                    .clone()
                    .unwrap(),
                v.event_selection().cloned(),
                (
                    v.layers.energy_result(&LayerId::Energy).unwrap().run,
                    v.layers.events_result(&LayerId::Changes).unwrap().run,
                ),
            )
        })
    });
    for visible in [false, true] {
        cx.update(|w, cx| w.click("grid-toggle", cx));
        cx.run_until_parked();
        view.read_with(cx, |v, _| {
            assert_eq!(v.grid_visible, visible);
            assert!(v.grid_edit_mode && v.snap_enabled);
            assert!(Arc::ptr_eq(
                &parent,
                v.layers
                    .energy_result(&LayerId::Energy)
                    .unwrap()
                    .output
                    .as_ref()
                    .unwrap()
            ));
            assert!(Arc::ptr_eq(
                &child,
                v.layers
                    .events_result(&LayerId::Changes)
                    .unwrap()
                    .output
                    .as_ref()
                    .unwrap()
            ));
            assert!(Arc::ptr_eq(&curve, &parent.curve));
            assert_eq!(
                (
                    v.layers.energy_result(&LayerId::Energy).unwrap().run,
                    v.layers.events_result(&LayerId::Changes).unwrap().run
                ),
                runs
            );
            assert_eq!(v.event_selection(), selection.as_ref());
            assert!(!v.input_stale(LayerId::Changes));
        });
    }
}
#[gpui_kit::test]
fn energy_changes_ui_pending_has_one_shared_row_overlay_and_measured_button(
    cx: &mut TestAppContext,
) {
    let (view, cx, _) = setup(cx);
    let (id, _) = add_changes(&view, cx);
    crate::tests::support::assert_pending_event_row(
        &view,
        cx,
        id,
        DetectorSettings::Changes(Default::default()),
    );
}

#[gpui_kit::test]
fn energy_changes_ui_rows_share_geometry_through_resize_collapse_hide_and_reorder(
    cx: &mut TestAppContext,
) {
    let (view, cx, _) = setup(cx);
    let (id, _) = add_changes(&view, cx);
    crate::tests::support::assert_event_row_geometry(&view, cx, id);
}

#[gpui_kit::test]
fn energy_changes_ui_unavailable_parent_status_is_concise(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            v.add_child_layer(LayerKind::Changes, LayerId::Energy, w, cx)
                .unwrap();
        })
    });
    cx.update(|w, cx| {
        w.render_frame(cx);
        assert_eq!(
            w.find("layer-status").label(),
            Some("Analyze the parent Energy layer first")
        );
        assert!(w.try_find("layer-analyze").is_none());
    });
}

#[gpui_kit::test]
fn energy_changes_ui_attached_menus_and_fixed_preset(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    cx.update(|w, cx| w.click("add-layer", cx));
    cx.update(|w, _| assert!(w.try_find("add-layer-changes").is_none()));
    cx.simulate_keystrokes("escape");
    for parent in ["audio", "onset-strength", "energy"] {
        cx.update(|w, cx| w.click(format!("add-child-layer-{parent}"), cx));
        cx.update(|w, _| {
            assert_eq!(
                w.try_find("add-child-changes").is_some(),
                parent == "energy"
            )
        });
        cx.simulate_keystrokes("escape");
    }
    add_changes(&view, cx);
    view.update(cx, |v, cx| {
        v.set_event_detector(LayerId::Changes, DetectorKind::Peaks, cx)
    });
    cx.update(|w, cx| {
        w.render_frame(cx);
        assert!(w.try_find("events-detector-button").is_none());
        assert!(w.try_find("changes-window").is_some());
    });
}

#[gpui_kit::test]
fn energy_changes_ui_live_sliders_before_release_and_captured_id(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    let (id, curve) = add_changes(&view, cx);
    cx.simulate_resize(gpui_kit::size(px(820.0), px(460.0)));
    let before = view.read_with(cx, |v, _| (v.playback.desired().revision, v.viewport));
    for key in ["changes-sensitivity", "changes-window", "changes-spacing"] {
        let before_run = view.read_with(cx, |v, _| v.layers.events_result(&id).unwrap().run);
        let bounds = cx.update(|w, cx| {
            w.render_frame(cx);
            let outer = w.find("layer-inspector").bounds();
            let b = w.find(key).bounds();
            assert!(
                b.left() >= outer.left()
                    && b.right() <= outer.right()
                    && b.bottom() <= outer.bottom()
            );
            b
        });
        let position = |f| point(bounds.left() + bounds.size.width * f, bounds.center().y);
        cx.simulate_mouse_down(position(0.1), MouseButton::Left, Modifiers::default());
        for f in [0.3, 0.6, 0.8] {
            cx.simulate_mouse_move(position(f), MouseButton::Left, Modifiers::default());
            cx.update(|w, cx| w.render_frame(cx));
            cx.run_until_parked();
            cx.executor().advance_clock(Duration::from_millis(90));
            cx.run_until_parked();
        }
        view.read_with(cx, |v, _cx| {
            let output = v
                .layers
                .events_result(&id)
                .unwrap()
                .output
                .as_ref()
                .unwrap();
            assert!(v.layers.events_result(&id).unwrap().run > before_run);
            assert_eq!(output.settings, v.layers.detector_settings(id).unwrap());
            assert!(Arc::ptr_eq(&curve, output.root_curve().1));
            assert_eq!(v.layers.energy_result(&LayerId::Energy).unwrap().run, 1);
            assert_eq!(v.playback.desired().revision, before.0);
            assert_eq!(v.viewport.start_seconds, before.1.start_seconds);
        });
        cx.simulate_mouse_up(position(0.8), MouseButton::Left, Modifiers::default());
    }
    let (copy, copy_settings) = crate::tests::support::duplicate_then_edit_original(
        &view,
        cx,
        id,
        |editor| &editor["window"],
        0.5,
    );
    view.read_with(cx, |v, cx| {
        assert_eq!(v.layers.selected, copy);
        assert_eq!(v.layers.detector_settings(copy).unwrap(), copy_settings);
        assert_eq!(v.numeric_value(id, "window", cx), 0.5);
        assert_eq!(v.layers.energy_result(&LayerId::Energy).unwrap().run, 1);
    });
}

#[gpui_kit::test]
fn energy_changes_ui_review_kinds_history_clipboard_and_heard_clock(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    let (id, _) = add_changes(&view, cx);
    let applied = view.read_with(cx, |v, _| {
        v.layers.events_result(&id).unwrap().output.clone().unwrap()
    });
    assert_eq!(applied.events.times(), vec![5.0, 10.0, 15.0]);
    let row = cx.update(|w, cx| {
        w.render_frame(cx);
        w.find("lane-changes").bounds()
    });
    for (i, index) in [0, 2, 0].into_iter().enumerate() {
        let time = applied.events.times()[index];
        let pps = view.read_with(cx, |v, _| v.viewport.pixels_per_second);
        let position = point(
            row.left() + px((f64::from(time) * pps) as f32),
            row.center().y,
        );
        let modifiers = if i == 1 {
            Modifiers {
                platform: true,
                ..Default::default()
            }
        } else if i == 2 {
            Modifiers {
                shift: true,
                ..Default::default()
            }
        } else {
            Modifiers::default()
        };
        cx.simulate_mouse_down(position, MouseButton::Left, modifiers);
        cx.simulate_mouse_up(position, MouseButton::Left, modifiers);
    }
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            v.record_history(cx);
            let window = v.numeric_value(id, "window", cx);
            let method = v.layers.energy(LayerId::Energy).unwrap().method;
            // Unsubmitted edits cannot replace applied detector/parent provenance.
            v.set_numeric_value(id, "window", 3.0, cx);
            v.layers.energy_mut(LayerId::Energy).unwrap().method =
                crate::processing::energy_detection::methods::Method::Envelope;
            for (i, kind) in applied.events.kinds().iter().enumerate() {
                assert_eq!(v.layers.event_name_at(id, i), kind.name());
                assert_ne!(kind.color(0), 0);
            }
            assert_eq!(v.event_selection().unwrap().count(), 3);
            v.accept_event(w, cx);
            assert_eq!(v.layers.active_cues().unwrap().items().len(), 3);
            for (cue, kind) in v
                .layers
                .active_cues()
                .unwrap()
                .items()
                .iter()
                .zip(applied.events.kinds())
            {
                let typed = cue
                    .provenance
                    .as_ref()
                    .unwrap()
                    .curve_event
                    .as_ref()
                    .unwrap();
                assert_eq!(typed.input, applied.root_curve().0.clone());
                assert_eq!(typed.settings, applied.settings);
                assert_eq!(typed.kind, *kind);
                assert_eq!(cue.name, kind.name());
            }
            // Global history reconciles processor settings; keep this roundtrip on applied controls.
            v.set_numeric_value(id, "window", window, cx);
            v.layers.energy_mut(LayerId::Energy).unwrap().method = method;
            v.undo_cue(&crate::app::workspace::UndoCue, w, cx);
            assert!(v.layers.active_cues().unwrap().items().is_empty());
            v.redo_cue(&crate::app::workspace::RedoCue, w, cx);
            assert_eq!(v.layers.active_cues().unwrap().items().len(), 3);
            let cue = v.layers.active_cues().unwrap().items().last().unwrap().id;
            v.layers.active_cues_mut().unwrap().select(cue);
            let original = v
                .layers
                .active_cues()
                .unwrap()
                .selected()
                .unwrap()
                .provenance
                .clone()
                .unwrap();
            crate::tests::support::assert_cue_clipboard(v, &original, 30.0, w, cx);
            v.playback = autolight_playback::Playback::offline(
                v.sources.original_source().cloned().unwrap(),
            );
            v.playback.set_playing(true);
            let desired = v.playback.desired();
            v.accept_audio(autolight_playback::Snapshot {
                revision: desired.revision,
                source_revision: desired.source_revision,
                seek_revision: desired.seek_revision,
                seconds: 5.0,
                playing: true,
                error: None,
            });
            assert_eq!(v.layer_brightness(id, cx), 1.0);
            assert_eq!(
                v.layer_brightness(LayerId::Energy, cx),
                applied.root_curve().1.value_at(5.0)
            );
            let left = v.timeline_bounds.left();
            let y = v.timeline_bounds.center().y;
            v.begin_event_drag(id, point(left, y), Modifiers::default(), w, cx);
            v.preview_event_drag(
                point(left + px((20.0 * v.viewport.pixels_per_second) as f32), y),
                cx,
            );
            v.finish_event_drag();
            assert_eq!(v.event_selection().unwrap().count(), 3);
            v.record_history(cx);
            v.accept_event(w, cx);
            assert_eq!(v.layers.active_cues().unwrap().items().len(), 4);
        })
    });
}

#[gpui_kit::test]
fn energy_changes_ui_invalid_requests_keep_output_and_cues_survive_live_edits(
    cx: &mut TestAppContext,
) {
    let (view, cx, _) = setup(cx);
    let (id, curve) = add_changes(&view, cx);
    let original = view.read_with(cx, |v, _| {
        v.layers.events_result(&id).unwrap().output.clone().unwrap()
    });
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            v.select_event_at(id, 5.0 * v.viewport.pixels_per_second, w, cx);
            v.accept_event(w, cx);
            v.set_numeric_value(id, "window", f32::NAN, cx);
            assert_eq!(v.numeric_value(id, "window", cx), 1.0);
            assert!(
                v.set_and_submit_events(
                    id,
                    DetectorSettings::Changes(crate::processing::event_detection::ChangeSettings {
                        window_seconds: f32::NAN,
                        ..Default::default()
                    }),
                    cx
                )
                .is_err()
            );
            assert!(Arc::ptr_eq(
                &original,
                v.layers
                    .events_result(&id)
                    .unwrap()
                    .output
                    .as_ref()
                    .unwrap()
            ));
            v.set_numeric_value(id, "window", 2.0, cx);
            v.queue_live_update(id, true, cx).unwrap();
        })
    });
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        assert_eq!(v.layers.active_cues().unwrap().items().len(), 1);
        assert!(Arc::ptr_eq(
            &curve,
            v.layers
                .events_result(&id)
                .unwrap()
                .output
                .as_ref()
                .unwrap()
                .root_curve()
                .1
        ));
        assert_eq!(v.layers.energy_result(&LayerId::Energy).unwrap().run, 1);
        assert_eq!(
            v.layers.active_cues().unwrap().items()[0]
                .provenance
                .as_ref()
                .unwrap()
                .curve_event
                .as_ref()
                .unwrap()
                .settings,
            original.settings
        );
    });
}

#[gpui_kit::test]
fn energy_changes_ui_nested_provenance_survives_real_clipboard_and_legacy_payloads(
    cx: &mut TestAppContext,
) {
    crate::tests::support::assert_nested_event_clipboard(cx, LayerKind::Changes);
}
