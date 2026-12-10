use crate::{
    app::workspace::Workspace,
    layers::{LayerId, LayerKind},
    processing::event_detection::{DetectorKind, DetectorSettings, Direction, EventKind},
    tests::support::{import_tone, install_energy_scene, setup},
};
use autolight_analysis::signal_curve::SignalCurve;
use gpui_kit::{
    Entity, Modifiers, MouseButton, TestAppContext, VisualTestContext, point, px,
    test::TestWindowExt,
};
use std::{sync::Arc, time::Duration};

fn add_events(
    view: &Entity<Workspace>,
    cx: &mut VisualTestContext,
    parent: LayerId,
) -> (LayerId, Arc<SignalCurve>) {
    let result = add_default_events(view, cx, parent);
    if parent.kind() == LayerKind::Energy {
        return result;
    }
    cx.update(|_w, cx| {
        view.update(cx, |v, cx| {
            v.set_event_detector(result.0, DetectorKind::Peaks, cx);
            v.set_numeric_value(result.0, "spacing", 500.0, cx);
            v.queue_live_update(result.0, true, cx).unwrap();
        })
    });
    cx.run_until_parked();
    result
}

fn add_default_events(
    view: &Entity<Workspace>,
    cx: &mut VisualTestContext,
    parent: LayerId,
) -> (LayerId, Arc<SignalCurve>) {
    let result = cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            import_tone(v);
            let curve = Arc::new(
                SignalCurve::new(vec![0.0, 1.0, 0.0, 0.8, 0.0, 0.9, 0.0], 0.5, 3.5).unwrap(),
            );
            if parent.kind() == LayerKind::Energy {
                install_energy_scene(v, parent, Default::default(), None);
                Arc::get_mut(
                    v.layers
                        .energy_result_mut(&parent)
                        .unwrap()
                        .output
                        .as_mut()
                        .unwrap(),
                )
                .unwrap()
                .curve = curve.clone();
            } else {
                crate::tests::support::install_strength_scene(v, parent, curve.clone());
            }
            (
                v.add_child_layer(LayerKind::Events, parent, w, cx).unwrap(),
                curve,
            )
        })
    });
    cx.run_until_parked();
    result
}

#[gpui_kit::test]
fn curve_events_ui_adaptive_peaks_is_an_events_mode_under_strength(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    let (id, curve) = add_default_events(&view, cx, LayerId::OnsetStrength);
    view.read_with(cx, |v, _| {
        assert_eq!(
            v.layers.detector(id).unwrap().detector,
            DetectorKind::AdaptivePeaks
        );
    });
    cx.update(|w, cx| {
        w.render_frame(cx);
        assert!(w.try_find("events-detector-button").is_some());
        w.click("events-detector-button", cx);
    });
    cx.update(|w, cx| w.click("events-detector-0", cx));
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        assert_eq!(v.layers.detector(id).unwrap().detector, DetectorKind::Peaks);
    });
    cx.update(|w, cx| w.click("events-detector-button", cx));
    cx.update(|w, cx| w.click("events-detector-2", cx));
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        let output = v
            .layers
            .events_result(&id)
            .unwrap()
            .output
            .as_ref()
            .unwrap();
        assert_eq!(output.settings.kind(), DetectorKind::AdaptivePeaks);
        assert!(Arc::ptr_eq(output.root_curve().1, &curve));
    });
}

#[gpui_kit::test]
fn curve_events_ui_adaptive_peaks_is_unavailable_under_energy(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    let (id, _) = add_default_events(&view, cx, LayerId::Energy);
    cx.update(|w, cx| w.click("events-detector-button", cx));
    cx.update(|w, _| assert!(w.try_find("events-detector-2").is_none()));
    cx.simulate_keystrokes("escape");
    cx.update(|_, cx| {
        view.update(cx, |v, cx| {
            v.set_event_detector(id, DetectorKind::AdaptivePeaks, cx);
            assert_eq!(v.layers.detector(id).unwrap().detector, DetectorKind::Peaks);
            assert!(
                v.request_curve_events(id, DetectorSettings::AdaptivePeaks(Default::default()), cx)
                    .is_err()
            );

            assert_eq!(
                v.detector_settings(id).ok(),
                Some(
                    v.layers
                        .events_result(&id)
                        .unwrap()
                        .output
                        .clone()
                        .unwrap()
                        .settings
                )
            );
            assert!(Arc::ptr_eq(
                v.layers
                    .events_result(&id)
                    .unwrap()
                    .output
                    .as_ref()
                    .unwrap(),
                &v.layers.events_result(&id).unwrap().output.clone().unwrap()
            ));
            assert!(!v.input_stale(id));
        })
    });
}

#[gpui_kit::test]
fn curve_events_ui_mode_history_restores_spacing_and_beat_filter_results(cx: &mut TestAppContext) {
    use crate::app::workspace::RedoCue;
    use crate::app::workspace::UndoCue;
    let (view, cx, _) = setup(cx);
    let id = cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            v.sources
                .set_original(0, crate::tests::support::readable_source());
            crate::tests::support::install_strength_scene(
                v,
                LayerId::OnsetStrength,
                Arc::new(
                    SignalCurve::new(vec![0.0, 1.0, 0.0, 0.8, 0.0, 0.9, 0.0], 0.5, 3.5).unwrap(),
                ),
            );
            v.add_child_layer(LayerKind::Events, LayerId::OnsetStrength, w, cx)
                .unwrap()
        })
    });
    cx.run_until_parked();
    let filter = cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            v.grid_visible = true;
            v.add_child_layer(LayerKind::BeatFilter, id, w, cx).unwrap()
        })
    });
    cx.run_until_parked();
    let original = view.read_with(cx, |v, _| {
        assert!(
            v.layers.events_result(&filter).unwrap().output.is_some(),
            "filter failed: {:?}, input duration {}",
            v.jobs.get(&filter).unwrap().message,
            v.sources.original_source().unwrap().duration_seconds()
        );
        (
            v.layers.events_result(&id).unwrap().output.clone().unwrap(),
            v.layers
                .events_result(&filter)
                .unwrap()
                .output
                .clone()
                .unwrap(),
        )
    });
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            v.record_history(cx);
            v.select_layer(id, w, cx);
            v.set_event_detector(id, DetectorKind::Peaks, cx);
            let editor = v.numeric_controls_for(id).unwrap();
            assert_eq!(editor["spacing"].state.read(cx).max_value(), 30000.0);
            v.set_numeric_value(id, "spacing", 2500.0, cx);
            v.queue_live_update(id, true, cx).unwrap();
        })
    });
    cx.run_until_parked();
    let changed = view.read_with(cx, |v, _| {
        v.layers.events_result(&id).unwrap().output.clone().unwrap()
    });
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            v.record_history(cx);
            v.undo_cue(&UndoCue, w, cx);
            let editor = v.numeric_controls_for(id).unwrap();
            assert_eq!(
                v.layers.detector(id).unwrap().detector,
                DetectorKind::AdaptivePeaks
            );
            assert_eq!(editor["spacing"].value(cx), 80.0);
            assert_eq!(editor["spacing"].state.read(cx).max_value(), 2000.0);
            assert!(Arc::ptr_eq(
                v.layers
                    .events_result(&id)
                    .unwrap()
                    .output
                    .as_ref()
                    .unwrap(),
                &original.0
            ));
            assert!(Arc::ptr_eq(
                v.layers
                    .events_result(&filter)
                    .unwrap()
                    .output
                    .as_ref()
                    .unwrap(),
                &original.1
            ));
            assert!(!v.input_stale(filter));
            v.redo_cue(&RedoCue, w, cx);
            let editor = v.numeric_controls_for(id).unwrap();
            assert_eq!(v.layers.detector(id).unwrap().detector, DetectorKind::Peaks);
            assert_eq!(editor["spacing"].value(cx), 2500.0);
            assert_eq!(editor["spacing"].state.read(cx).max_value(), 30000.0);
            assert!(Arc::ptr_eq(
                v.layers
                    .events_result(&id)
                    .unwrap()
                    .output
                    .as_ref()
                    .unwrap(),
                &changed
            ));
            assert!(!v.input_stale(filter));
            v.set_event_detector(id, DetectorKind::AdaptivePeaks, cx);
            let editor = v.numeric_controls_for(id).unwrap();
            assert_eq!(editor["spacing"].value(cx), 2000.0);
            assert!(v.detector_settings(id).is_ok());
        })
    });
    cx.run_until_parked();
    view.read_with(cx, |v, _| assert!(!v.input_stale(filter)));
}

#[gpui_kit::test]
fn curve_events_ui_empty_adaptive_events_cannot_move_to_energy(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    let id = cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            v.add_child_layer(LayerKind::Events, LayerId::OnsetStrength, w, cx)
                .unwrap()
        })
    });
    view.read_with(cx, |v, _| {
        assert!(v.layers.events_result(&id).unwrap().output.is_none());
        let result = v.validate_layer_move(
            id,
            crate::layers::Placement {
                parent: Some(LayerId::Energy),
                before: None,
            },
        );
        assert_eq!(
            result.unwrap_err(),
            "Adaptive Peaks requires an Onset Strength parent"
        );
    });
}

#[gpui_kit::test]
fn curve_events_ui_attached_menus_require_a_curve_parent(cx: &mut TestAppContext) {
    let (_, cx, _) = setup(cx);
    cx.update(|w, cx| w.click("add-layer", cx));
    cx.update(|w, _| assert!(w.try_find("add-layer-events").is_none()));
    cx.simulate_keystrokes("escape");
    for parent in ["energy", "onset-strength", "audio"] {
        cx.update(|w, cx| w.click(format!("add-child-layer-{parent}"), cx));
        cx.update(|w, _| {
            assert_eq!(w.try_find("add-child-events").is_some(), parent != "audio");
            assert!(w.try_find("add-child-onsets").is_none());
        });
        cx.simulate_keystrokes("escape");
    }
}

#[gpui_kit::test]
fn curve_events_ui_modes_defaults_and_dynamic_rearm_limits(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    let (id, curve) = add_events(&view, cx, LayerId::Energy);
    cx.update(|w, cx| {
        w.render_frame(cx);
        for key in ["events-height", "events-prominence", "events-spacing"] {
            assert!(w.try_find(key).is_some());
        }
        assert!(w.try_find("events-threshold").is_none());
        w.click("events-detector-button", cx);
    });
    cx.update(|w, cx| w.click("events-detector-1", cx));
    cx.run_until_parked();
    view.read_with(cx, |v, _cx| {
        assert_eq!(
            v.detector_settings(id).unwrap(),
            DetectorSettings::Crossings(Default::default())
        );
        assert!(Arc::ptr_eq(
            v.layers
                .events_result(&id)
                .unwrap()
                .output
                .as_ref()
                .unwrap()
                .root_curve()
                .1,
            &curve
        ));
        assert_eq!(v.layers.energy_result(&LayerId::Energy).unwrap().run, 1);
    });
    cx.update(|w, cx| w.click("events-direction-button", cx));
    cx.update(|w, cx| w.click("events-direction-2", cx));
    let threshold = view.read_with(cx, |v, _| {
        v.numeric_controls_for(id).unwrap()["threshold"]
            .state
            .clone()
    });
    cx.update(|w, cx| {
        threshold.update(cx, |s, cx| {
            s.set_value(2.0, w, cx);
            cx.emit(gpui_kit::component::slider::SliderEvent::Change(2.0.into()));
            cx.emit(gpui_kit::component::slider::SliderEvent::Release(
                2.0.into(),
            ));
        })
    });
    cx.run_until_parked();
    view.read_with(cx, |v, cx| {
        let editor = v.numeric_controls_for(id).unwrap();
        assert_eq!(editor["rearm"].value(cx), 2.0);
        assert_eq!(editor["rearm"].state.read(cx).max_value(), 2.0);
        let DetectorSettings::Crossings(settings) = v
            .layers
            .events_result(&id)
            .unwrap()
            .output
            .as_ref()
            .unwrap()
            .settings
        else {
            panic!()
        };
        assert_eq!(
            (settings.threshold, settings.rearm, settings.direction),
            (2.0, 2.0, Direction::Both)
        );
    });
    cx.update(|_, cx| {
        view.update(cx, |v, cx| {
            v.set_event_detector(id, DetectorKind::Peaks, cx)
        })
    });
    cx.run_until_parked();
    view.read_with(cx, |v, cx| {
        assert_eq!(v.numeric_value(id, "minimum_height", cx), 50.0)
    });
    cx.update(|_, cx| {
        view.update(cx, |v, cx| {
            v.set_event_detector(id, DetectorKind::Crossings, cx)
        })
    });
    cx.run_until_parked();
    view.read_with(cx, |v, cx| {
        assert_eq!(v.numeric_value(id, "threshold", cx), 2.0)
    });
}

#[gpui_kit::test]
fn curve_events_ui_automatic_results_only_offer_retry_after_failure(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    let (id, _) = add_events(&view, cx, LayerId::Energy);
    cx.update(|w, _| assert!(w.try_find("layer-analyze").is_none()));
    view.update(cx, |v, cx| {
        v.jobs.get_mut(&id).unwrap().message = Some("Detection failed".into());
        cx.notify();
    });
    cx.update(|w, cx| {
        w.render_frame(cx);
        w.click("layer-analyze", cx);
    });
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        assert!(v.jobs.get(&id).unwrap().message.is_none());
        assert_eq!(v.layers.events_result(&id).unwrap().run, 2);
    });
    cx.update(|w, _| assert!(w.try_find("layer-analyze").is_none()));
}

#[gpui_kit::test]
fn curve_events_ui_captured_id_and_copied_editors_remain_independent(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    let (id, _) = add_events(&view, cx, LayerId::OnsetStrength);
    let (copy, state) = cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            let state = v.numeric_controls_for(id).unwrap()["minimum_height"]
                .state
                .clone();
            let copy = v.duplicate_layer(id, w, cx).unwrap();
            assert!(!v.layer_processing(copy));
            assert!(Arc::ptr_eq(
                v.layers
                    .events_result(&id)
                    .unwrap()
                    .output
                    .as_ref()
                    .unwrap()
                    .root_curve()
                    .1,
                v.layers
                    .events_result(&copy)
                    .unwrap()
                    .output
                    .as_ref()
                    .unwrap()
                    .root_curve()
                    .1,
            ));
            assert_ne!(
                state.entity_id(),
                v.numeric_controls_for(copy).unwrap()["minimum_height"]
                    .state
                    .entity_id()
            );
            (copy, state)
        })
    });
    cx.update(|w, cx| {
        state.update(cx, |s, cx| {
            s.set_value(95.0, w, cx);
            cx.emit(gpui_kit::component::slider::SliderEvent::Change(
                95.0.into(),
            ));
            cx.emit(gpui_kit::component::slider::SliderEvent::Release(
                95.0.into(),
            ));
        })
    });
    cx.run_until_parked();
    view.read_with(cx, |v, cx| {
        assert_eq!(v.layers.selected, copy);
        assert_eq!(v.numeric_value(copy, "minimum_height", cx), 50.0);
        assert_eq!(
            v.layers
                .events_result(&copy)
                .unwrap()
                .output
                .as_ref()
                .unwrap()
                .events
                .times(),
            vec![0.5, 1.5, 2.5]
        );
        assert_eq!(
            v.layers
                .events_result(&id)
                .unwrap()
                .output
                .as_ref()
                .unwrap()
                .events
                .times(),
            vec![0.5]
        );
    });
}

#[gpui_kit::test]
fn curve_events_ui_live_drag_publishes_before_release_and_preserves_audio(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    let (id, curve) = add_events(&view, cx, LayerId::OnsetStrength);
    let before = view.read_with(cx, |v, _| (v.playback.desired().revision, v.viewport));
    let bounds = cx.update(|w, cx| {
        w.render_frame(cx);
        w.find("events-height").bounds()
    });
    let position = |f| point(bounds.left() + bounds.size.width * f, bounds.center().y);
    cx.simulate_mouse_down(position(0.1), MouseButton::Left, Modifiers::default());
    for f in [0.2, 0.4, 0.6, 0.8, 0.9] {
        cx.simulate_mouse_move(position(f), MouseButton::Left, Modifiers::default());
        cx.update(|w, cx| w.render_frame(cx));
        cx.run_until_parked();
        cx.executor().advance_clock(Duration::from_millis(90));
        cx.run_until_parked();
    }
    view.read_with(cx, |v, cx| {
        let editor = v.numeric_controls_for(id).unwrap();
        let output = v
            .layers
            .events_result(&id)
            .unwrap()
            .output
            .as_ref()
            .unwrap();
        assert_eq!(output.settings, v.detector_settings(id).unwrap());
        assert!(editor["minimum_height"].value(cx) >= 80.0);
        assert!(Arc::ptr_eq(output.root_curve().1, &curve));
        assert_eq!(
            v.layers
                .onset_strength_result(&LayerId::OnsetStrength)
                .unwrap()
                .run,
            1
        );
        assert_eq!(v.playback.desired().revision, before.0);
        assert_eq!(v.viewport.start_seconds, before.1.start_seconds);
    });
    cx.simulate_mouse_up(position(0.9), MouseButton::Left, Modifiers::default());
}

#[gpui_kit::test]
fn curve_events_ui_controls_fit_and_keyboard_stays_local(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    let (id, _) = add_events(&view, cx, LayerId::Energy);
    cx.simulate_resize(gpui_kit::size(px(820.0), px(460.0)));
    for detector in [DetectorKind::Peaks, DetectorKind::Crossings] {
        cx.update(|_, cx| view.update(cx, |v, cx| v.set_event_detector(id, detector, cx)));
        cx.run_until_parked();
        cx.update(|w, cx| {
            w.render_frame(cx);
            let outer = w.find("layer-inspector").bounds();
            for key in if detector == DetectorKind::Peaks {
                vec!["events-height", "events-prominence", "events-spacing"]
            } else {
                vec![
                    "events-threshold",
                    "events-rearm",
                    "events-spacing",
                    "events-direction-button",
                ]
            } {
                let b = w.find(key).bounds();
                assert!(
                    b.left() >= outer.left()
                        && b.right() <= outer.right()
                        && b.bottom() <= outer.bottom(),
                    "{key}: {b:?}"
                );
            }
        });
    }
    let before = view.read_with(cx, |v, _| v.playback.desired().revision);
    let focus = view.read_with(cx, |v, _| {
        v.numeric_controls_for(id).unwrap()["threshold"]
            .focus
            .clone()
    });
    cx.update(|w, cx| focus.focus(w, cx));
    cx.simulate_keystrokes("right space delete cmd-z");
    view.read_with(cx, |v, cx| {
        assert_eq!(v.numeric_value(id, "threshold", cx), 51.0);
        assert_eq!(v.playback.desired().revision, before);
        assert!(v.layers.active_cues().unwrap().items().is_empty());
    });
}

#[gpui_kit::test]
fn curve_events_ui_pending_has_one_shared_row_overlay_and_measured_button(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    let (id, _) = add_events(&view, cx, LayerId::Energy);
    crate::tests::support::assert_pending_event_row(&view, cx, id, DetectorSettings::default());
}

#[gpui_kit::test]
fn curve_events_ui_grouped_acceptance_uses_applied_typed_provenance_and_history(
    cx: &mut TestAppContext,
) {
    let (view, cx, _) = setup(cx);
    let (id, _) = add_events(&view, cx, LayerId::Energy);
    let applied = view.read_with(cx, |v, _| {
        v.layers.events_result(&id).unwrap().output.clone().unwrap()
    });
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            // Dormant/unsubmitted edits must never enter accepted provenance.
            v.set_numeric_value(id, "minimum_height", 99.0, cx);
            v.grid.bpm = 137.0;
            let pps = v.viewport.pixels_per_second;
            v.select_event_at(id, 0.5 * pps, w, cx);
            v.layers.event.as_mut().unwrap().ranges = Arc::new(std::iter::once(0..3).collect());
            v.record_history(cx);
            v.accept_event(w, cx);
            assert_eq!(v.layers.active_cues().unwrap().items().len(), 3);
            for cue in v.layers.active_cues().unwrap().items() {
                let origin = cue.provenance.as_ref().unwrap();
                let typed = origin.curve_event.as_ref().unwrap();
                assert_eq!(typed.input, applied.root_curve().0.clone());
                assert_eq!(typed.settings, applied.settings);
                assert_eq!(typed.kind, EventKind::Peak);
                assert_eq!(origin.event, "Peak");
                assert!(cue.is_point());
            }
            v.undo_cue(&crate::app::workspace::UndoCue, w, cx);
            assert!(v.layers.active_cues().unwrap().items().is_empty());
            v.redo_cue(&crate::app::workspace::RedoCue, w, cx);
            assert_eq!(v.layers.active_cues().unwrap().items().len(), 3);
            let cue = v
                .layers
                .active_cues()
                .unwrap()
                .items()
                .last()
                .unwrap()
                .clone();
            v.layers.active_cues_mut().unwrap().select(cue.id);
            v.layers
                .active_cues_mut()
                .unwrap()
                .rename(cue.id, "Reviewed peak")
                .unwrap();
            v.select_event_at(id, 0.5 * pps, w, cx);
            assert!(v.event_accepted(id, 0.5));
            v.record_history(cx);
            v.accept_event(w, cx);
            assert_eq!(v.layers.active_cues().unwrap().items().len(), 3);
        })
    });
}

#[gpui_kit::test]
fn curve_events_ui_crossing_kinds_and_region_selection(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    let (id, _) = add_events(&view, cx, LayerId::OnsetStrength);
    cx.update(|_w, cx| {
        view.update(cx, |v, cx| {
            v.set_numeric_value(id, "spacing", 20.0, cx);
            v.layers.detector_mut(id).unwrap().direction = Direction::Both;
            v.set_event_detector(id, DetectorKind::Crossings, cx);
        })
    });
    cx.run_until_parked();
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            let left = v.timeline_bounds.left();
            let y = v.timeline_bounds.center().y;
            v.begin_event_drag(id, point(left, y), Modifiers::default(), w, cx);
            v.preview_event_drag(
                point(left + px((3.0 * v.viewport.pixels_per_second) as f32), y),
                cx,
            );
            v.finish_event_drag();
            assert_eq!(v.event_selection().unwrap().count(), 6);
            v.record_history(cx);
            v.accept_event(w, cx);
            assert_eq!(v.layers.active_cues().unwrap().items().len(), 6);
            for (index, cue) in v.layers.active_cues().unwrap().items().iter().enumerate() {
                let kind = if index % 2 == 0 {
                    EventKind::RisingCrossing
                } else {
                    EventKind::FallingCrossing
                };
                assert_eq!(
                    cue.provenance
                        .as_ref()
                        .unwrap()
                        .curve_event
                        .as_ref()
                        .unwrap()
                        .kind,
                    kind
                );
            }
            v.undo_cue(&crate::app::workspace::UndoCue, w, cx);
            assert!(v.layers.active_cues().unwrap().items().is_empty());
        })
    });
}

#[gpui_kit::test]
fn curve_events_ui_nested_provenance_survives_real_clipboard_and_legacy_payloads(
    cx: &mut TestAppContext,
) {
    crate::tests::support::assert_nested_event_clipboard(cx, LayerKind::Events);
}

#[gpui_kit::test]
fn curve_events_ui_click_command_shift_and_stale_acceptance(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    let (id, _) = add_events(&view, cx, LayerId::Energy);
    view.update(cx, |v, cx| {
        v.viewport.pixels_per_second = 100.0;
        v.viewport.start_seconds = 0.0;
        cx.notify();
    });
    let row = cx.update(|w, cx| {
        w.render_frame(cx);
        w.find(format!("lane-{}", id.key())).bounds()
    });
    let position = |seconds: f32| point(row.left() + px(seconds * 100.0), row.center().y);
    for (seconds, modifiers, count) in [
        (0.5, Modifiers::default(), 1),
        (
            2.5,
            Modifiers {
                platform: true,
                ..Default::default()
            },
            2,
        ),
        (
            0.5,
            Modifiers {
                shift: true,
                ..Default::default()
            },
            3,
        ),
    ] {
        cx.simulate_mouse_down(position(seconds), MouseButton::Left, modifiers);
        cx.simulate_mouse_up(position(seconds), MouseButton::Left, modifiers);
        view.read_with(cx, |v, _| {
            assert_eq!(v.event_selection().unwrap().count(), count)
        });
    }
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            v.layers.energy_mut(LayerId::Energy).unwrap().method =
                crate::processing::energy_detection::methods::Method::Envelope;
            v.queue_live_update(LayerId::Energy, false, cx).unwrap();
            assert!(v.event_selection().is_none());
            v.accept_event(w, cx);
            assert!(v.layers.active_cues().unwrap().items().is_empty());
        })
    });
}

#[gpui_kit::test]
fn curve_events_ui_rows_share_geometry_through_resize_collapse_hide_and_reorder(
    cx: &mut TestAppContext,
) {
    let (view, cx, _) = setup(cx);
    let (id, _) = add_events(&view, cx, LayerId::OnsetStrength);
    crate::tests::support::assert_event_row_geometry(&view, cx, id);
}

#[gpui_kit::test]
fn curve_events_ui_heard_clock_flashes_events(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    let (id, _) = add_events(&view, cx, LayerId::OnsetStrength);
    cx.update(|_, cx| {
        view.update(cx, |v, cx| {
            v.playback = autolight_playback::Playback::offline(
                v.sources.original_source().cloned().unwrap(),
            );
            v.playback.set_playing(true);
            let desired = v.playback.desired();
            v.accept_audio(autolight_playback::Snapshot {
                revision: desired.revision,
                source_revision: desired.source_revision,
                seek_revision: desired.seek_revision,
                seconds: 0.5,
                playing: true,
                error: None,
            });
            assert_eq!(v.layer_brightness(id, cx), 1.0);
        })
    });
}

#[gpui_kit::test]
fn curve_events_ui_unavailable_parent_status_is_concise(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            v.add_child_layer(LayerKind::Events, LayerId::Energy, w, cx)
                .unwrap();
        })
    });
    cx.update(|w, cx| {
        w.render_frame(cx);
        assert_eq!(
            w.find("layer-status").label(),
            Some("Analyze the parent Energy layer first")
        );
    });
}
