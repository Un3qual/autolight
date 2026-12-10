use crate::{
    layers::{LayerId, LayerKind, Layers, Placement},
    processing::{
        energy_detection::methods::{Aggregation, Config},
        event_detection::{DetectorKind, DetectorSettings, PeakSettings},
        inputs::curves::CurveProducerSettings,
    },
    tests::support::{Gate, Wait, import_tone, install_energy_scene, setup},
};
use autolight_analysis::signal_curve::SignalCurve;
use gpui_kit::TestAppContext;
use std::sync::{Arc, atomic::Ordering};

#[test]
fn event_cancellation_preserves_current_feedback_and_drop_cancels_the_next_job() {
    let mut state =
        crate::tests::support::Task::<crate::processing::event_detection::EventAnalysis>::default();
    let token = state.begin().unwrap();
    state.owner.message = Some("Current feedback".into());
    state.cancel();
    assert_eq!(state.owner.message.as_deref(), Some("Current feedback"));
    let _ = state.finish(&token, Err("worker cancelled".into()));
    assert_eq!(state.owner.message.as_deref(), Some("Current feedback"));
    assert!(state.owner.token().is_none());
    assert_eq!(state.run, 0);

    let token = state.begin().unwrap();
    let mut duplicate =
        crate::tests::support::Task::<crate::processing::event_detection::EventAnalysis>::default();
    duplicate.restore_completed(state.completed.clone());
    assert!(duplicate.owner.token().is_none());
    assert!(duplicate.owner.message.is_none());
    drop(state);
    assert!(token.load(Ordering::Relaxed));
}

#[test]
fn curve_events_state_requires_immediate_curve_parent() {
    let mut layers = Layers::default();
    assert!(
        layers
            .insert(
                LayerKind::Events,
                Placement {
                    parent: None,
                    before: None
                }
            )
            .is_err()
    );
    for kind in LayerKind::ALL {
        assert_eq!(
            LayerKind::Events.accepts_parent(Some(kind)),
            matches!(
                kind,
                LayerKind::Energy
                    | LayerKind::OnsetStrength
                    | LayerKind::Density
                    | LayerKind::FrequencyBalance
            )
        );
    }
    assert!(LayerKind::Events.accepts_parent(Some(LayerKind::Energy)));
}

#[gpui_kit::test]
fn curve_events_state_add_derives_from_current_energy_without_audio_scan(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    let (id, curve, run) = cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            import_tone(v);
            let curve = install_energy_scene(v, LayerId::Energy, Config::default(), None);
            let id = v
                .add_child_layer(LayerKind::Events, LayerId::Energy, w, cx)
                .unwrap();
            (
                id,
                curve,
                v.layers.energy_result(&LayerId::Energy).unwrap().run,
            )
        })
    });
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        assert_eq!(v.layers.events_result(&id).unwrap().run, 1);
        let output = v
            .layers
            .events_result(&id)
            .unwrap()
            .output
            .as_ref()
            .unwrap();
        assert!(Arc::ptr_eq(&curve, output.root_curve().1));
        assert_eq!(output.settings, DetectorSettings::default());
        assert_eq!(v.layers.energy_result(&LayerId::Energy).unwrap().run, run);
        assert!(v.jobs.get(&LayerId::Energy).unwrap().token().is_none());
        assert!(!v.input_stale(id));
    });
}

#[gpui_kit::test]
fn curve_events_state_waits_for_first_parent_analysis_and_refreshes_both_presets(
    cx: &mut TestAppContext,
) {
    let (view, cx, _) = setup(cx);
    let id = cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            import_tone(v);
            let id = v
                .add_child_layer(LayerKind::Events, LayerId::OnsetStrength, w, cx)
                .unwrap();
            v.set_event_detector(id, DetectorKind::Peaks, cx);
            assert!(v.layers.events_result(&id).unwrap().output.is_none());
            assert!(v.curve_input(id).is_err());
            v.select_layer(LayerId::OnsetStrength, w, cx);
            v.analyze_onsets(w, cx);
            id
        })
    });
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        let curve = &v
            .layers
            .onset_strength_result(&LayerId::OnsetStrength)
            .unwrap()
            .output
            .as_ref()
            .unwrap()
            .curve;
        for child in [LayerId::Events, id] {
            let output = v
                .layers
                .events_result(&child)
                .unwrap()
                .output
                .as_ref()
                .unwrap();
            assert!(Arc::ptr_eq(curve, output.root_curve().1));
            assert_eq!(output.root_curve().0.clone().parent_run, 1);
            assert!(!v.input_stale(child));
        }
        assert_eq!(
            v.layers
                .events_result(&LayerId::Events)
                .unwrap()
                .output
                .as_ref()
                .unwrap()
                .settings
                .kind(),
            DetectorKind::AdaptivePeaks
        );
        assert_eq!(
            v.layers
                .events_result(&id)
                .unwrap()
                .output
                .as_ref()
                .unwrap()
                .settings
                .kind(),
            DetectorKind::Peaks
        );
    });
}

#[gpui_kit::test]
fn curve_events_state_latest_request_keeps_one_worker_and_instance_isolation(
    cx: &mut TestAppContext,
) {
    let (view, cx, _) = setup(cx);
    let gate = Arc::new(Gate::default());
    let (id, curve) = cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            import_tone(v);
            let curve =
                Arc::new(SignalCurve::new(vec![0.0, 0.8, 0.0, 0.6, 0.0], 0.2, 1.0).unwrap());
            crate::tests::support::install_strength_scene(v, LayerId::OnsetStrength, curve.clone());
            v.jobs.gate = Some(Box::pin(Wait(gate.clone())));
            (
                v.add_child_layer(LayerKind::Events, LayerId::OnsetStrength, w, cx)
                    .unwrap(),
                curve,
            )
        })
    });
    cx.run_until_parked();
    let old_token = view.read_with(cx, |v, _| {
        v.jobs.get(&id).unwrap().token().cloned().unwrap()
    });
    let copy = cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            let copy = v.duplicate_layer(id, w, cx).unwrap();
            v.request_curve_events(
                id,
                DetectorSettings::Peaks(PeakSettings {
                    minimum_height: 70.0,
                    spacing_ms: 20.0,
                    ..PeakSettings::default()
                }),
                cx,
            )
            .unwrap();
            v.request_curve_events(
                id,
                DetectorSettings::Peaks(PeakSettings {
                    minimum_height: 90.0,
                    spacing_ms: 20.0,
                    ..PeakSettings::default()
                }),
                cx,
            )
            .unwrap();
            assert!(Arc::ptr_eq(
                &old_token,
                v.jobs.get(&id).unwrap().token().unwrap()
            ));
            assert!(old_token.load(Ordering::Relaxed));
            copy
        })
    });
    cx.run_until_parked();
    gate.release();
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        let latest = v
            .layers
            .events_result(&id)
            .unwrap()
            .output
            .as_ref()
            .unwrap();
        assert_eq!(
            latest.settings,
            DetectorSettings::Peaks(PeakSettings {
                minimum_height: 90.0,
                spacing_ms: 20.0,
                ..PeakSettings::default()
            })
        );
        assert!(latest.events.times().is_empty());
        assert!(Arc::ptr_eq(latest.root_curve().1, &curve));
        let copied = v
            .layers
            .events_result(&copy)
            .unwrap()
            .output
            .as_ref()
            .unwrap();
        assert_eq!(
            copied.settings,
            DetectorSettings::AdaptivePeaks(Default::default())
        );
        assert_eq!(copied.events.times(), vec![0.2, 0.6]);
        assert_eq!(
            v.layers
                .onset_strength_result(&LayerId::OnsetStrength)
                .unwrap()
                .run,
            1
        );
        assert_eq!(v.layers.selected, copy);
    });
}

fn duplicate_during_settings_update(cx: &mut TestAppContext, flush: bool) {
    let (view, cx, _) = setup(cx);
    let original_gate = Arc::new(Gate::default());
    let copy_gate = Arc::new(Gate::default());
    let (id, curve) = cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            import_tone(v);
            let curve =
                Arc::new(SignalCurve::new(vec![0.0, 0.8, 0.0, 0.6, 0.0], 0.5, 2.5).unwrap());
            crate::tests::support::install_strength_scene(v, LayerId::OnsetStrength, curve.clone());
            let id = v
                .add_child_layer(LayerKind::Events, LayerId::OnsetStrength, w, cx)
                .unwrap();
            v.set_event_detector(id, DetectorKind::Peaks, cx);
            (id, curve)
        })
    });
    cx.run_until_parked();
    let previous = view.read_with(cx, |v, _| {
        v.layers.events_result(&id).unwrap().output.clone().unwrap()
    });
    assert_eq!(previous.events.times(), vec![0.5, 1.5]);
    let (copy, desired) = cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            let _editor = v.numeric_controls_mut(id).unwrap();
            if flush {
                v.layers.detector_mut(id).unwrap().detector = DetectorKind::Crossings;
                v.layers.detector_mut(id).unwrap().direction =
                    crate::processing::event_detection::Direction::Both;
                v.set_numeric_value(id, "spacing", 20.0, cx);
            } else {
                v.set_numeric_value(id, "minimum_height", 90.0, cx);
            }
            let desired = v.detector_settings(id).unwrap();
            if flush {
                v.jobs.gate = Some(Box::pin(Wait(original_gate.clone())));
            }
            v.queue_live_update(id, flush, cx).unwrap();
            assert_eq!(v.jobs.get(&id).unwrap().token().is_some(), flush);
            v.jobs.gate = Some(Box::pin(Wait(copy_gate.clone())));
            let copy = v.duplicate_layer(id, w, cx).unwrap();
            assert_eq!(v.detector_settings(copy).unwrap(), desired);
            assert!(
                v.layer_processing(copy),
                "copy must derive its changed settings"
            );
            // Even an old selection must not accept the retained suggestions while pending.
            v.layers.event = Some(crate::annotations::events::EventSelection::single(
                copy,
                v.layers.events_result(&copy).unwrap().run,
                0,
            ));
            v.accept_event(w, cx);
            assert!(v.layers.active_cues().unwrap().items().is_empty());
            (copy, desired)
        })
    });
    cx.run_until_parked();
    if flush {
        original_gate.release();
    } else {
        cx.executor()
            .advance_clock(std::time::Duration::from_millis(90));
    }
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        assert_eq!(
            v.layers
                .events_result(&id)
                .unwrap()
                .output
                .as_ref()
                .unwrap()
                .settings,
            desired
        );
        assert!(
            v.layer_processing(copy),
            "original completion must not finish the copy"
        );
    });
    copy_gate.release();
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        let copied = v
            .layers
            .events_result(&copy)
            .unwrap()
            .output
            .as_ref()
            .unwrap();
        assert_eq!(copied.settings, desired);
        assert!(Arc::ptr_eq(copied.root_curve().1, &curve));
        assert_eq!(copied.events.times().len(), if flush { 4 } else { 0 });
        assert!(!v.layer_processing(copy));
        assert!(!v.input_stale(copy));
        assert_eq!(
            v.layers
                .onset_strength_result(&LayerId::OnsetStrength)
                .unwrap()
                .run,
            1
        );
    });
}

#[gpui_kit::test]
fn curve_events_state_duplicate_during_queued_settings_update(cx: &mut TestAppContext) {
    duplicate_during_settings_update(cx, false);
}

#[gpui_kit::test]
fn curve_events_state_duplicate_during_running_detector_change(cx: &mut TestAppContext) {
    duplicate_during_settings_update(cx, true);
}

#[gpui_kit::test]
fn curve_events_state_queued_parent_invalidates_old_worker_before_timer_and_failed_scan(
    cx: &mut TestAppContext,
) {
    let (view, cx, _) = setup(cx);
    let id = cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            import_tone(v);
            install_energy_scene(v, LayerId::Energy, Config::default(), None);
            v.add_child_layer(LayerKind::Events, LayerId::Energy, w, cx)
                .unwrap()
        })
    });
    cx.run_until_parked();
    let gate = Arc::new(Gate::default());
    view.update(cx, |v, cx| {
        v.jobs.gate = Some(Box::pin(Wait(gate.clone())));
        v.request_curve_events(id, DetectorSettings::default(), cx)
            .unwrap();
    });
    cx.run_until_parked();
    let token = view.read_with(cx, |v, _| {
        v.jobs.get(&id).unwrap().token().cloned().unwrap()
    });
    view.update(cx, |v, cx| {
        v.layers.energy_mut(LayerId::Energy).unwrap().method =
            crate::processing::energy_detection::methods::Method::Envelope;
        v.queue_live_update(LayerId::Energy, false, cx).unwrap();
        assert!(v.jobs.get(&LayerId::Energy).unwrap().token().is_none());
        assert!(token.load(Ordering::Relaxed));
        assert!(v.layers.events_result(&id).unwrap().output.is_none());
        assert!(v.layers.event_data(id).is_none());
        assert!(v.input_stale(id));
        v.cancel_live_update(LayerId::Energy);
        let parent_token = v.begin_job(LayerId::Energy).unwrap();
        v.publish_result(
            LayerId::Energy,
            &parent_token,
            Err("failed replacement".into()),
            |v, id| v.energy_result_mut(&id),
        );
    });
    gate.release();
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        assert!(v.layers.events_result(&id).unwrap().output.is_none());
        assert_eq!(v.layers.events_result(&id).unwrap().run, 1);
        assert!(v.jobs.get(&id).unwrap().token().is_none());
    });
}

#[gpui_kit::test]
fn curve_events_state_grid_replacement_publishes_current_applied_parent_revision(
    cx: &mut TestAppContext,
) {
    let (view, cx, _) = setup(cx);
    let id = cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            import_tone(v);
            v.grid_visible = true;
            install_energy_scene(v, LayerId::Energy, Config::default(), None);
            v.add_child_layer(LayerKind::Events, LayerId::Energy, w, cx)
                .unwrap()
        })
    });
    cx.run_until_parked();
    view.update(cx, |v, cx| {
        v.grid.bpm = 140.0;
        v.layers.energy_mut(LayerId::Energy).unwrap().aggregation = Aggregation::Beat;
        v.queue_live_update(LayerId::Energy, true, cx).unwrap();
        assert!(v.layers.events_result(&id).unwrap().output.is_none());
    });
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        let output = v
            .layers
            .events_result(&id)
            .unwrap()
            .output
            .as_ref()
            .unwrap();

        let producer = v
            .layers
            .energy_result(&LayerId::Energy)
            .unwrap()
            .output
            .as_ref()
            .unwrap();
        assert_eq!(
            output.root_curve().0.clone().parent_run,
            v.layers.energy_result(&LayerId::Energy).unwrap().run
        );
        assert_eq!(
            output.root_curve().0.clone().producer,
            CurveProducerSettings::Energy {
                config: producer.config(),
                grid: producer.applied_grid()
            }
        );
        assert_eq!(producer.applied_grid(), Some(v.grid));
        assert!(Arc::ptr_eq(output.root_curve().1, &producer.curve));
        assert!(!v.input_stale(id));
    });
}

#[gpui_kit::test]
fn curve_events_state_removal_reparent_and_reimport_reject_old_results(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    let id = cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            import_tone(v);
            install_energy_scene(v, LayerId::Energy, Config::default(), None);
            v.add_child_layer(LayerKind::Events, LayerId::Energy, w, cx)
                .unwrap()
        })
    });
    cx.run_until_parked();
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            assert!(
                v.reparent_layer(
                    id,
                    Placement {
                        parent: Some(LayerId::OnsetStrength),
                        before: None
                    },
                    cx
                )
                .is_err()
            );

            v.sources
                .set_original(1, v.sources.original_source().cloned().unwrap());
            assert!(v.input_stale(id));
            assert!(!v.curve_input(id).is_ok_and(|s| {
                &s.input
                    == v.layers
                        .events_result(&id)
                        .unwrap()
                        .output
                        .clone()
                        .unwrap()
                        .root_curve()
                        .0
            }));
            let token = v.begin_job(id).unwrap();
            v.remove_layer(LayerId::Energy, w, cx);
            assert!(token.load(Ordering::Relaxed));
            assert!(v.layers.events_result(&id).is_none());
            assert!(v.numeric_controls_for(id).is_none());
            assert!(v.curve_input(id).is_err());
        })
    });
}
