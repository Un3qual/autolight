use crate::{
    layers::{LayerId, LayerKind, Layers, Placement},
    processing::{
        energy_detection::methods::{Aggregation, Band, Config, Method},
        event_detection::{ChangeSettings, DetectorSettings},
    },
    tests::support::{
        gate_pair, import_tone, install_energy_scene, install_energy_steps as publish,
        install_grid_energy, setup,
    },
};
use gpui_kit::TestAppContext;
use std::sync::{Arc, atomic::Ordering};

#[test]
fn energy_changes_state_parent_compatibility() {
    let mut layers = Layers::default();
    assert_eq!(
        layers.binding(LayerId::Changes).unwrap().parent,
        Some(LayerId::Energy)
    );
    assert!(LayerId::Changes.is_curve_event());
    assert!(!LayerId::Changes.is_energy());
    for kind in LayerKind::ALL {
        assert_eq!(
            LayerKind::Changes.accepts_parent(Some(kind)),
            matches!(
                kind,
                LayerKind::Energy | LayerKind::Density | LayerKind::FrequencyBalance
            )
        );
    }
    assert!(
        layers
            .insert(
                LayerKind::Changes,
                Placement {
                    parent: None,
                    before: None
                }
            )
            .is_err()
    );
}

#[gpui_kit::test]
fn energy_changes_state_default_and_first_parent_publication(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            assert!(v.layers.energy_result(&LayerId::Changes).is_none());
            assert!(
                v.layers
                    .events_result(&LayerId::Changes)
                    .unwrap()
                    .output
                    .is_none()
            );
            assert!(v.curve_input(LayerId::Changes).is_err());
            import_tone(v);
            v.select_layer(LayerId::Energy, w, cx);
            v.analyze_energy(w, cx);
        })
    });
    cx.run_until_parked();
    view.read_with(cx, |v, _cx| {
        let child = v
            .layers
            .events_result(&LayerId::Changes)
            .unwrap()
            .output
            .as_ref()
            .unwrap();
        assert!(Arc::ptr_eq(
            child.root_curve().1,
            &v.layers
                .energy_result(&LayerId::Energy)
                .unwrap()
                .output
                .as_ref()
                .unwrap()
                .curve
        ));
        assert_eq!(
            child.root_curve().0.clone().parent_run,
            v.layers.energy_result(&LayerId::Energy).unwrap().run
        );
        assert_eq!(
            child.settings,
            v.layers.detector_settings(LayerId::Changes).unwrap()
        );
        assert_eq!(
            child.settings,
            DetectorSettings::Changes(ChangeSettings::default())
        );
        assert!(!v.input_stale(LayerId::Changes));
        for settings in [
            DetectorSettings::default(),
            DetectorSettings::AdaptivePeaks(Default::default()),
        ] {
            assert_ne!(settings.kind(), child.settings.kind());
        }
    });
    view.update(cx, |v, cx| {
        assert!(
            v.set_and_submit_events(LayerId::Changes, DetectorSettings::default(), cx)
                .is_err()
        );
        assert!(
            v.set_and_submit_events(
                LayerId::Events,
                DetectorSettings::Changes(Default::default()),
                cx
            )
            .is_err()
        );
    });
}

fn pending_copy(cx: &mut TestAppContext, subtree: bool, flush: bool) {
    let (view, cx, _) = setup(cx);
    let curve = view.update(cx, |v, cx| {
        let curve = publish(v);
        v.reconcile_dependents(LayerId::Energy, cx);
        curve
    });
    cx.run_until_parked();
    let (release, wait) = gate_pair();
    let (release_copy_gate, wait_copy_gate) = gate_pair();
    let (copy, desired) = cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            v.set_numeric_value(LayerId::Changes, "window", 2.5, cx);
            let desired = v.layers.detector_settings(LayerId::Changes).unwrap();
            if flush {
                v.jobs.gate = Some(wait);
            }
            v.queue_live_update(LayerId::Changes, flush, cx).unwrap();
            v.jobs.gate = Some(wait_copy_gate);
            let root = v
                .duplicate_layer(
                    if subtree {
                        LayerId::Energy
                    } else {
                        LayerId::Changes
                    },
                    w,
                    cx,
                )
                .unwrap();
            let copy = if subtree {
                v.layers.subtree_ids(root)[1]
            } else {
                root
            };
            assert!(v.layer_processing(copy));
            assert_eq!(v.layers.detector_settings(copy).unwrap(), desired);
            assert!(
                v.editors
                    .numeric
                    .as_ref()
                    .is_some_and(|(owner, _)| *owner == v.layers.selected)
            );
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
        release();
    } else {
        cx.executor()
            .advance_clock(std::time::Duration::from_millis(90));
    }
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        assert_eq!(
            v.layers
                .events_result(&LayerId::Changes)
                .unwrap()
                .output
                .as_ref()
                .unwrap()
                .settings,
            desired
        );
        assert!(v.layer_processing(copy));
    });
    release_copy_gate();
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        let child = v
            .layers
            .events_result(&copy)
            .unwrap()
            .output
            .as_ref()
            .unwrap();
        assert_eq!(child.settings, desired);
        assert!(Arc::ptr_eq(child.root_curve().1, &curve));
        assert_eq!(
            child.root_curve().0.clone().parent,
            v.layers.binding(copy).unwrap().parent.unwrap()
        );
        assert!(!v.input_stale(copy));
        assert_eq!(v.layers.energy_result(&LayerId::Energy).unwrap().run, 1);
    });
}
#[gpui_kit::test]
fn energy_changes_state_pending_child_and_subtree_copies(cx: &mut TestAppContext) {
    pending_copy(cx, false, true);
}
#[gpui_kit::test]
fn energy_changes_state_queued_subtree_copy(cx: &mut TestAppContext) {
    pending_copy(cx, true, false);
}

fn pending_parent_copy(cx: &mut TestAppContext, flush: bool) {
    let (view, cx, _) = setup(cx);
    view.update(cx, |v, cx| {
        publish(v);
        v.reconcile_dependents(LayerId::Energy, cx);
    });
    cx.run_until_parked();
    let (release, wait) = gate_pair();
    let (release_copy_gate, wait_copy_gate) = gate_pair();
    let (copy, child, desired) = cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            v.layers.energy_mut(LayerId::Energy).unwrap().method = Method::Envelope;
            let desired = v.layers.energy_config(LayerId::Energy).unwrap();
            if flush {
                v.jobs.gate = Some(wait);
            }
            v.queue_live_update(LayerId::Energy, flush, cx).unwrap();
            v.jobs.gate = Some(wait_copy_gate);
            let copy = v.duplicate_layer(LayerId::Energy, w, cx).unwrap();
            let child = v.layers.subtree_ids(copy)[1];
            assert!(
                v.live_running(copy),
                "copied Energy must derive its desired method independently"
            );
            assert!(v.curve_input(child).is_err());
            assert!(v.layers.events_result(&child).unwrap().output.is_none());
            v.layers.event = Some(crate::annotations::events::EventSelection::single(
                child,
                v.layers.events_result(&child).unwrap().run,
                0,
            ));
            v.accept_event(w, cx);
            assert!(v.layers.active_cues().unwrap().items().is_empty());
            (copy, child, desired)
        })
    });
    cx.run_until_parked();
    if flush {
        release();
    } else {
        cx.executor()
            .advance_clock(std::time::Duration::from_millis(90));
    }
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        assert_eq!(
            v.layers
                .energy_result(&LayerId::Energy)
                .unwrap()
                .output
                .as_ref()
                .unwrap()
                .energy()
                .unwrap()
                .config,
            desired
        );
        assert!(
            v.live_running(copy),
            "original completion cannot publish the copy"
        );
    });
    release_copy_gate();
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        let original = v
            .layers
            .energy_result(&LayerId::Energy)
            .unwrap()
            .output
            .as_ref()
            .unwrap();

        let output = v
            .layers
            .energy_result(&copy)
            .unwrap()
            .output
            .as_ref()
            .unwrap();
        let events = v
            .layers
            .events_result(&child)
            .unwrap()
            .output
            .as_ref()
            .unwrap();
        assert_eq!(output.energy().unwrap().config, desired);
        assert!(Arc::ptr_eq(
            output.features().unwrap(),
            original.features().unwrap()
        ));
        assert!(!Arc::ptr_eq(&output.curve, &original.curve));
        assert!(Arc::ptr_eq(events.root_curve().1, &output.curve));
        assert_eq!(events.root_curve().0.clone().parent, copy);
        assert_eq!(
            events.root_curve().0.clone().parent_run,
            v.layers.energy_result(&copy).unwrap().run
        );
        assert_eq!(
            events.root_curve().0.clone().parent_binding,
            v.layers.binding(copy).unwrap()
        );
        assert!(!v.input_stale(child));
    });
}
#[gpui_kit::test]
fn energy_changes_state_copy_during_queued_parent_method_update(cx: &mut TestAppContext) {
    pending_parent_copy(cx, false);
}
#[gpui_kit::test]
fn energy_changes_state_copy_during_running_parent_method_update(cx: &mut TestAppContext) {
    pending_parent_copy(cx, true);
}

#[gpui_kit::test]
fn energy_changes_state_hidden_grid_keeps_parent_input_available(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    view.update(cx, |v, cx| {
        install_grid_energy(v);
        v.reconcile_dependents(LayerId::Energy, cx);
    });
    cx.run_until_parked();
    view.update(cx, |v, cx| {
        v.grid_visible = false;
        v.reconcile_grid(true, cx);
        assert!(
            v.curve_input(LayerId::Changes).is_ok(),
            "hiding the grid must not invalidate its beat-aggregated curve"
        );
        assert!(
            v.set_and_submit_events(
                LayerId::Changes,
                DetectorSettings::Changes(Default::default()),
                cx
            )
            .is_ok()
        );
    });
    cx.run_until_parked();
    view.read_with(cx, |v, _| assert!(!v.input_stale(LayerId::Changes)));
}

#[gpui_kit::test]
fn energy_changes_state_invalid_parent_settings_block_derivation_until_corrected(
    cx: &mut TestAppContext,
) {
    let (view, cx, _) = setup(cx);
    view.update(cx, |v, cx| {
        publish(v);
        v.reconcile_dependents(LayerId::Energy, cx);
    });
    cx.run_until_parked();
    cx.update(|_w, cx| {
        view.update(cx, |v, cx| {
            v.layers.energy_mut(LayerId::Energy).unwrap().method = Method::Multiband;
            v.layers.energy_mut(LayerId::Energy).unwrap().band = Band::Weighted;
            v.layers.energy_mut(LayerId::Energy).unwrap().band_weights = [0.0; 3];
            assert!(v.queue_live_update(LayerId::Energy, true, cx).is_err());
            assert!(
                v.layers
                    .events_result(&LayerId::Changes)
                    .unwrap()
                    .output
                    .is_none()
            );
            assert!(v.curve_input(LayerId::Changes).is_err());
            assert!(
                v.set_and_submit_events(
                    LayerId::Changes,
                    DetectorSettings::Changes(Default::default()),
                    cx
                )
                .is_err()
            );
            v.set_numeric_value(LayerId::Energy, "weight-low", 1.0, cx);
            v.queue_live_update(LayerId::Energy, true, cx).unwrap();
        })
    });
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        let parent = v
            .layers
            .energy_result(&LayerId::Energy)
            .unwrap()
            .output
            .as_ref()
            .unwrap();
        let child = v
            .layers
            .events_result(&LayerId::Changes)
            .unwrap()
            .output
            .as_ref()
            .unwrap();
        assert_eq!(parent.energy().unwrap().config.method, Method::Multiband);
        assert_eq!(
            parent.energy().unwrap().config.band_weights,
            [1.0, 0.0, 0.0]
        );
        assert!(Arc::ptr_eq(&parent.curve, child.root_curve().1));
        assert!(!v.input_stale(LayerId::Changes));
    });
}

#[gpui_kit::test]
fn energy_changes_state_queued_method_and_grid_replacement(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    view.update(cx, |v, cx| {
        import_tone(v);
        install_energy_scene(v, LayerId::Energy, Config::default(), None);
        v.reconcile_dependents(LayerId::Energy, cx);
    });
    cx.run_until_parked();
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            let (release, wait) = gate_pair();
            v.jobs.gate = Some(wait);
            v.set_and_submit_events(
                LayerId::Changes,
                DetectorSettings::Changes(Default::default()),
                cx,
            )
            .unwrap();
            let token = v
                .jobs
                .get(&LayerId::Changes)
                .unwrap()
                .token()
                .cloned()
                .unwrap();
            v.layers.energy_mut(LayerId::Energy).unwrap().method = Method::Envelope;
            v.queue_live_update(LayerId::Energy, false, cx).unwrap();
            assert!(token.load(Ordering::Relaxed));
            assert!(
                v.layers
                    .events_result(&LayerId::Changes)
                    .unwrap()
                    .output
                    .is_none()
            );
            assert!(v.curve_input(LayerId::Changes).is_err());
            release();
            v.select_layer(LayerId::Energy, w, cx);
            v.grid_visible = true;
            v.grid.bpm = 140.0;
            v.layers.energy_mut(LayerId::Energy).unwrap().aggregation = Aggregation::Beat;
            v.queue_live_update(LayerId::Energy, true, cx).unwrap();
        })
    });
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        let child = v
            .layers
            .events_result(&LayerId::Changes)
            .unwrap()
            .output
            .as_ref()
            .unwrap();
        assert_eq!(
            child.root_curve().0.clone().parent_run,
            v.layers.energy_result(&LayerId::Energy).unwrap().run
        );
        assert_eq!(
            v.layers
                .energy_result(&LayerId::Energy)
                .unwrap()
                .output
                .as_ref()
                .unwrap()
                .energy()
                .unwrap()
                .config
                .method,
            Method::Envelope
        );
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
        assert!(Arc::ptr_eq(
            child.root_curve().1,
            &v.layers
                .energy_result(&LayerId::Energy)
                .unwrap()
                .output
                .as_ref()
                .unwrap()
                .curve
        ));
    });
}

#[gpui_kit::test]
fn energy_changes_state_failed_cancelled_removed_and_reimported_parent(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    view.update(cx, |v, cx| {
        publish(v);
        v.reconcile_dependents(LayerId::Energy, cx);
    });
    cx.run_until_parked();
    let (release, wait) = gate_pair();
    view.update(cx, |v, cx| {
        v.jobs.gate = Some(wait);
        v.set_and_submit_events(
            LayerId::Changes,
            DetectorSettings::Changes(Default::default()),
            cx,
        )
        .unwrap();
    });
    cx.run_until_parked();
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            let other = v.add_layer(LayerKind::Energy, w, cx).unwrap();
            assert!(
                v.reparent_layer(
                    LayerId::Changes,
                    Placement {
                        parent: Some(other),
                        before: None
                    },
                    cx
                )
                .is_err()
            );
            v.layers.energy_mut(LayerId::Energy).unwrap().method =
                crate::processing::energy_detection::methods::Method::Envelope;
            v.queue_live_update(LayerId::Energy, false, cx).unwrap();
            v.cancel_live_update(LayerId::Energy);

            let token = v.begin_job(LayerId::Energy).unwrap();
            v.publish_result(
                LayerId::Energy,
                &token,
                Err("failed replacement".into()),
                |v, id| v.energy_result_mut(&id),
            );
            assert!(
                v.layers
                    .events_result(&LayerId::Changes)
                    .unwrap()
                    .output
                    .is_none()
            );
        })
    });
    release();
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        assert!(
            v.layers
                .events_result(&LayerId::Changes)
                .unwrap()
                .output
                .is_none()
        )
    });
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            publish(v);
            v.reconcile_dependents(LayerId::Energy, cx);
            let token = v
                .jobs
                .get(&LayerId::Changes)
                .unwrap()
                .token()
                .cloned()
                .unwrap();
            let revision = v.import.begin();
            v.finish_import(
                revision,
                Ok(crate::tests::support::metadata_source("replacement.wav")),
                std::time::Duration::ZERO,
                cx,
            );
            assert!(token.load(Ordering::Relaxed));
            assert!(
                v.layers
                    .events_result(&LayerId::Changes)
                    .unwrap()
                    .output
                    .is_none()
            );
            v.remove_layer(LayerId::Energy, w, cx);
            assert!(v.layers.events_result(&LayerId::Changes).is_none());
            assert!(v.numeric_controls_for(LayerId::Changes).is_none());
        })
    });
    cx.run_until_parked();
}

#[gpui_kit::test]
fn energy_changes_state_nested_input_and_all_methods(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    let (_dir, source) = crate::tests::support::pcm_fixture(1, 48001);
    let (p, _) = crate::tests::support::pair(&view, cx, Arc::new(source));
    let (energy, child) = cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            let energy = v.add_child_layer(LayerKind::Energy, p, w, cx).unwrap();
            let child = v
                .add_child_layer(LayerKind::Changes, energy, w, cx)
                .unwrap();
            v.select_layer(energy, w, cx);
            v.analyze_energy(w, cx);
            (energy, child)
        })
    });
    cx.run_until_parked();
    let features = view.read_with(cx, |v, _| {
        v.layers
            .energy_result(&energy)
            .unwrap()
            .output
            .as_ref()
            .unwrap()
            .features()
            .unwrap()
            .clone()
    });
    for method in Method::ALL {
        view.update(cx, |v, cx| {
            v.layers.energy_mut(energy).unwrap().method = method;
            v.queue_live_update(energy, true, cx).unwrap();
        });
        cx.run_until_parked();
        view.read_with(cx, |v, _| {
            let output = v
                .layers
                .energy_result(&energy)
                .unwrap()
                .output
                .as_ref()
                .unwrap();
            let child = v
                .layers
                .events_result(&child)
                .unwrap()
                .output
                .as_ref()
                .unwrap();
            assert_eq!(output.energy().unwrap().config.method, method);
            assert_eq!(
                child.root_curve().0.clone().parent_run,
                v.layers.energy_result(&energy).unwrap().run
            );
            assert!(Arc::ptr_eq(child.root_curve().1, &output.curve));
            // Same cached extraction for every method and no child's audio scan.
            assert_eq!(
                child.root_curve().0.clone().audio_input.key.provider,
                crate::processing::inputs::audio::AudioInput::Layer(p)
            );
            assert_eq!(
                child.settings,
                DetectorSettings::Changes(Default::default())
            );
            assert!(Arc::ptr_eq(output.features().unwrap(), &features));
        });
    }
}

#[gpui_kit::test]
fn energy_changes_state_queued_child_copy(cx: &mut TestAppContext) {
    pending_copy(cx, false, false);
}
#[gpui_kit::test]
fn energy_changes_state_running_subtree_copy(cx: &mut TestAppContext) {
    pending_copy(cx, true, true);
}
