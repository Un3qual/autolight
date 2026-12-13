use super::*;
use crate::layers::LayerId;

#[gpui_kit::test]
fn explicit_analysis_reruns_the_active_draft_and_preserves_inactive_controls(
    cx: &mut TestAppContext,
) {
    let (view, cx, _) = setup(cx);
    prepare(&view, cx);
    let id = LayerId::Events;
    let draft = view.update(cx, |v, cx| {
        v.layers.detector_mut(id).unwrap().prominence = 37.0;
        let draft = *v.layers.detector(id).unwrap();
        v.analyze_events_for(id, cx);
        draft
    });
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        assert_eq!(v.layers.detector(id), Some(&draft));
        assert_eq!(v.layers.events_result(&id).unwrap().run, 2);
    });
}

#[gpui_kit::test]
fn explicit_events_require_a_ready_parent_and_a_compatible_draft(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    let id = LayerId::Events;
    view.update(cx, |v, cx| {
        let generation = v.job(id).unwrap().queue().generation;
        assert_eq!(
            v.submit_events(id, cx).unwrap_err(),
            "Analyze the parent Onset Strength layer first"
        );
        assert_eq!(v.job(id).unwrap().queue().generation, generation);
    });
    prepare(&view, cx);
    view.update(cx, |v, cx| {
        let generation = v.job(id).unwrap().queue().generation;
        let published = v.layers.events_result(&id).unwrap().output.clone().unwrap();
        v.layers.edit_settings(id, |draft| {
            let crate::document::settings::Settings::Detector(c) = draft else {
                panic!()
            };
            c.detector = crate::processing::event_detection::DetectorKind::Changes;
        });
        assert_eq!(
            v.submit_events(id, cx).unwrap_err(),
            "Detector is incompatible with this layer"
        );
        assert_eq!(v.job(id).unwrap().queue().generation, generation);
        assert!(Arc::ptr_eq(
            &published,
            v.layers
                .events_result(&id)
                .unwrap()
                .output
                .as_ref()
                .unwrap()
        ));
    });
}

#[gpui_kit::test]
fn all_zero_band_weights_supersede_pending_energy_edits(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    let id = LayerId::Energy;
    let previous = view.update(cx, |v, cx| {
        crate::tests::support::install_energy_steps(v);
        let previous = v.layers.energy_result(&id).unwrap().output.clone().unwrap();
        let config = v.layers.energy_mut(id).unwrap();
        config.method = methods::Method::Multiband;
        config.band = methods::Band::Weighted;
        v.set_numeric_value(id, "weight-low", 0.0, cx);
        v.set_numeric_value(id, "weight-mid", 0.0, cx);
        v.queue_live_update(id, false, cx).unwrap();
        assert!(v.job(id).unwrap().queue().pending.is_some());

        v.set_numeric_value(id, "weight-high", 0.0, cx);
        assert!(v.queue_live_update(id, true, cx).is_err());
        let queue = v.job(id).unwrap().queue();
        assert!(matches!(queue.intent, Some(Intent::Invalid)));
        assert!(queue.pending.is_none());
        previous
    });
    cx.executor().advance_clock(Duration::from_millis(150));
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        assert!(Arc::ptr_eq(
            &previous,
            v.layers
                .energy_result(&id)
                .unwrap()
                .output
                .as_ref()
                .unwrap()
        ));
        assert!(!v.live_running(id));
    });
}

#[gpui_kit::test]
fn live_settings_instance_routing(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    let parent = prepare(&view, cx);
    let (release, wait) = gate_pair();
    let (duplicate, before) = cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            let duplicate = v.duplicate_layer(LayerId::Events, w, cx).unwrap();
            v.jobs.gate = Some(wait);
            change(v, LayerId::Events, 30.0, true, w, cx);
            (duplicate, (v.playback.desired().revision, v.viewport))
        })
    });
    cx.run_until_parked();
    let token = view.read_with(cx, |v, _| {
        v.analysis_token(LayerId::Events).cloned().unwrap()
    });
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            change(v, LayerId::Events, 70.0, false, w, cx);
            change(v, LayerId::Events, 90.0, true, w, cx);
            v.select_layer(duplicate, w, cx);
        })
    });
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        assert!(
            Arc::ptr_eq(&token, v.analysis_token(LayerId::Events).unwrap()),
            "superseding settings must not spawn another worker"
        );
        assert!(
            v.jobs
                .get(&LayerId::Events)
                .unwrap()
                .queue()
                .pending
                .is_some()
        );
        assert_eq!(v.layers.events_result(&LayerId::Events).unwrap().run, 1);
    });
    release();
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        let output = v
            .layers
            .events_result(&LayerId::Events)
            .unwrap()
            .output
            .as_ref()
            .unwrap();
        assert_eq!(
            crate::tests::support::onset_settings(output.settings).sensitivity,
            90.0
        );
        assert_eq!(
            v.layers.events_result(&LayerId::Events).unwrap().run,
            2,
            "obsolete worker must never publish"
        );
        assert_eq!(
            crate::tests::support::onset_settings(
                v.layers
                    .events_result(&duplicate)
                    .unwrap()
                    .output
                    .as_ref()
                    .unwrap()
                    .settings
            )
            .sensitivity,
            50.0
        );
        assert!(Arc::ptr_eq(&parent, output.root_curve().1));
        assert_eq!(v.layers.selected, duplicate);
        assert_eq!(v.playback.desired().revision, before.0);
        assert_eq!(v.viewport.start_seconds, before.1.start_seconds);
        assert_eq!(v.viewport.pixels_per_second, before.1.pixels_per_second);
    });
}

#[gpui_kit::test]
fn live_settings_parameter_effects_and_cached_features(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    let source = changing_audio();
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            v.sources.set_original(0, source);
            v.select_layer(LayerId::Energy, w, cx);
            v.analyze_energy(w, cx);
        })
    });
    cx.run_until_parked();
    let (features, before) = view.read_with(cx, |v, _| {
        let o = v
            .layers
            .energy_result(&LayerId::Energy)
            .unwrap()
            .output
            .as_ref()
            .unwrap();
        (o.features().unwrap().clone(), o.curve.values().to_vec())
    });
    cx.update(|_w, cx| {
        view.update(cx, |v, cx| {
            v.layers.energy_mut(LayerId::Energy).unwrap().method = methods::Method::Envelope;
            v.set_numeric_value(LayerId::Energy, "attack", 0.005, cx);
            v.set_numeric_value(LayerId::Energy, "release", 3.0, cx);
            v.set_numeric_value(LayerId::Energy, "smoothing", 0.05, cx);
            v.queue_live_update(LayerId::Energy, true, cx).unwrap();
        })
    });
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        let o = v
            .layers
            .energy_result(&LayerId::Energy)
            .unwrap()
            .output
            .as_ref()
            .unwrap();
        assert!(Arc::ptr_eq(&features, o.features().unwrap()));
        assert_ne!(o.curve.values(), before);
        assert_eq!(o.energy().unwrap().config.release_seconds, 3.0);
    });
    let last = view.read_with(cx, |v, _| {
        v.layers
            .energy_result(&LayerId::Energy)
            .unwrap()
            .output
            .clone()
            .unwrap()
    });
    cx.update(|_w, cx| {
        view.update(cx, |v, cx| {
            v.layers.energy_mut(LayerId::Energy).unwrap().method = methods::Method::Multiband;
            v.layers.energy_mut(LayerId::Energy).unwrap().band = methods::Band::Weighted;
            v.layers.energy_mut(LayerId::Energy).unwrap().band_weights = [0.0; 3];
            assert!(v.queue_live_update(LayerId::Energy, true, cx).is_err());
        })
    });
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        assert!(Arc::ptr_eq(
            &last,
            v.layers
                .energy_result(&LayerId::Energy)
                .unwrap()
                .output
                .as_ref()
                .unwrap()
        ))
    });
    cx.update(|_w, cx| {
        view.update(cx, |v, cx| {
            v.set_numeric_value(LayerId::Energy, "weight-low", 1.0, cx);
            v.queue_live_update(LayerId::Energy, true, cx).unwrap();
        })
    });
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        let o = v
            .layers
            .energy_result(&LayerId::Energy)
            .unwrap()
            .output
            .as_ref()
            .unwrap();
        assert_eq!(o.energy().unwrap().config.band_weights, [1.0, 0.0, 0.0]);
        assert!(Arc::ptr_eq(&features, o.features().unwrap()));
    });
}

#[gpui_kit::test]
fn live_settings_new_onsets_derive_from_current_parent(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    let id = cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            v.sources
                .set_original(0, crate::tests::support::readable_source());
            crate::tests::support::install_strength_scene(
                v,
                LayerId::OnsetStrength,
                Arc::new(Strength::new(vec![0.0; 2000], 0.05, 100.0).unwrap()),
            );
            let id = v
                .add_child_layer(LayerKind::Events, LayerId::OnsetStrength, w, cx)
                .unwrap();
            change(v, id, 90.0, true, w, cx);
            id
        })
    });
    cx.run_until_parked();
    cx.executor().advance_clock(Duration::from_millis(80));
    cx.run_until_parked();
    view.read_with(cx, |v, cx| {
        assert_eq!(v.numeric_value(id, "sensitivity", cx), 90.0);
        let result = v
            .layers
            .events_result(&id)
            .unwrap()
            .output
            .as_ref()
            .unwrap();
        assert_eq!(
            crate::tests::support::onset_settings(result.settings).sensitivity,
            90.0
        );
        assert_eq!(v.layers.events_result(&id).unwrap().run, 1);
        assert!(!v.live_running(id));
    });
    cx.update(|_, cx| view.update(cx, |v, cx| v.analyze_selected_events(cx)));
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        let result = v
            .layers
            .events_result(&id)
            .unwrap()
            .output
            .as_ref()
            .unwrap();
        assert_eq!(
            crate::tests::support::onset_settings(result.settings).sensitivity,
            90.0
        );
    });
}

#[gpui_kit::test]
fn live_settings_initial_onsets_analysis_keeps_latest_settings(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    let (release, wait) = gate_pair();
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            v.sources
                .set_original(0, crate::tests::support::readable_source());
            crate::tests::support::install_strength_scene(
                v,
                LayerId::OnsetStrength,
                Arc::new(Strength::new(vec![0.0; 2000], 0.05, 100.0).unwrap()),
            );
            v.select_layer(LayerId::Events, w, cx);
            v.jobs.gate = Some(wait);
            v.analyze_selected_events(cx);
        })
    });
    cx.run_until_parked();
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            change(v, LayerId::Events, 70.0, false, w, cx);
            change(v, LayerId::Events, 90.0, true, w, cx);
        })
    });
    release();
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        assert_eq!(
            v.layers.events_result(&LayerId::Events).unwrap().run,
            1,
            "only the latest requested settings may publish"
        );
        assert_eq!(
            crate::tests::support::onset_settings(
                v.layers
                    .events_result(&LayerId::Events)
                    .unwrap()
                    .output
                    .as_ref()
                    .unwrap()
                    .settings
            )
            .sensitivity,
            90.0
        );
    });
}

#[gpui_kit::test]
fn settings_feedback_borrows_inputs_without_capturing_work(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    prepare(&view, cx);
    view.read_with(cx, |v, _| {
        let before = v.perf.borrow().signal_snapshot_builds;
        assert_eq!(v.live_settings_error(LayerId::Events), None);
        assert_eq!(v.perf.borrow().signal_snapshot_builds, before);
    });
}
