use super::*;
use crate::{processing::event_detection::DetectorKind, tests::support::install_strength_scene};

#[gpui_kit::test]
fn peak_and_region_selection_reuse_their_layer_preparation(cx: &mut TestAppContext) {
    for kind in [
        DetectorKind::AdaptivePeaks,
        DetectorKind::Peaks,
        DetectorKind::Regions,
    ] {
        let (view, cx, _) = setup(cx);
        let curve = prepare(&view, cx);
        let id = cx.update(|w, cx| {
            view.update(cx, |v, cx| {
                if kind == DetectorKind::Regions {
                    v.add_child_layer(LayerKind::Regions, LayerId::OnsetStrength, w, cx)
                        .unwrap()
                } else {
                    v.set_event_detector(LayerId::Events, kind, cx);
                    v.analyze_selected_events(cx);
                    LayerId::Events
                }
            })
        });
        cx.run_until_parked();
        let first = view.read_with(cx, |v, _| {
            v.jobs
                .get(&id)
                .unwrap()
                .queue()
                .prepared
                .as_ref()
                .unwrap()
                .clone()
        });
        cx.update(|_w, cx| {
            view.update(cx, |v, cx| {
                match kind {
                    DetectorKind::AdaptivePeaks => v.set_numeric_value(id, "sensitivity", 80.0, cx),
                    DetectorKind::Peaks => v.set_numeric_value(id, "minimum_height", 60.0, cx),
                    DetectorKind::Regions => v.set_numeric_value(id, "minimum_duration", 0.1, cx),
                    _ => unreachable!(),
                }
                v.queue_live_update(id, true, cx).unwrap();
            })
        });
        cx.run_until_parked();
        view.read_with(cx, |v, _cx| {
            let cached = v.jobs.get(&id).unwrap().queue().prepared.as_ref().unwrap();
            assert!(Arc::ptr_eq(&first, cached), "{kind:?}");
            let output = v
                .layers
                .events_result(&id)
                .unwrap()
                .output
                .as_ref()
                .unwrap();
            assert_eq!(
                output.events,
                crate::processing::event_detection::dsp::detect(
                    &curve,
                    v.detector_settings(id).unwrap(),
                    &AtomicBool::new(false),
                    &crate::processing::job_progress::JobProgress::default()
                )
                .unwrap()
            );
        });
        // Numerical preparation is unchanged; the new result still captures current provenance.
        cx.update(|_, cx| {
            view.update(cx, |v, cx| {
                install_strength_scene(v, LayerId::OnsetStrength, curve.clone());
                v.reconcile_dependents(LayerId::OnsetStrength, cx);
            })
        });
        cx.run_until_parked();
        view.read_with(cx, |v, _| {
            assert!(Arc::ptr_eq(
                &first,
                v.jobs.get(&id).unwrap().queue().prepared.as_ref().unwrap()
            ));
            let output = v
                .layers
                .events_result(&id)
                .unwrap()
                .output
                .as_ref()
                .unwrap();
            let input = output.root_curve().0;
            assert_eq!(input.binding, v.layers.binding(id).unwrap());
            assert_eq!(
                input.parent_run,
                v.layers
                    .onset_strength_result(&LayerId::OnsetStrength)
                    .unwrap()
                    .run
            );
            assert_eq!(
                input.audio_input,
                v.analysis_source(id).unwrap().provenance()
            );
            assert!(v.computation_current(id));
        });
        // Equal samples in a different immutable publication cannot match by pointer.
        cx.update(|_, cx| {
            view.update(cx, |v, cx| {
                install_strength_scene(
                    v,
                    LayerId::OnsetStrength,
                    Arc::new(
                        Strength::new(
                            curve.values().to_vec(),
                            curve.step_seconds(),
                            curve.duration(),
                        )
                        .unwrap(),
                    ),
                );
                v.reconcile_dependents(LayerId::OnsetStrength, cx);
            })
        });
        cx.run_until_parked();
        view.read_with(cx, |v, _| {
            assert!(!Arc::ptr_eq(
                &first,
                v.jobs.get(&id).unwrap().queue().prepared.as_ref().unwrap()
            ))
        });
    }
}

#[gpui_kit::test]
fn cancelled_preparation_cannot_replace_the_completed_cache(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    let curve = prepare(&view, cx);
    cx.update(|_, cx| view.update(cx, |v, cx| v.analyze_selected_events(cx)));
    cx.run_until_parked();
    let good = view.read_with(cx, |v, _| {
        v.layers
            .events_result(&LayerId::Events)
            .unwrap()
            .output
            .clone()
            .unwrap()
    });
    let gate = Arc::new(Gate::default());
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            v.jobs.gate = Some(Box::pin(Wait(gate.clone())));
            v.set_event_detector(LayerId::Events, DetectorKind::Peaks, cx);
            v.queue_live_update(LayerId::Events, true, cx).unwrap();
            v.cancel_live_update(LayerId::Events);
            assert!(
                v.jobs
                    .get(&LayerId::Events)
                    .unwrap()
                    .queue()
                    .prepared
                    .is_none()
            );
            assert!(Arc::ptr_eq(&curve, good.root_curve().1));
            v.focus.focus(w, cx);
        })
    });
    gate.release();
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        assert!(
            v.jobs
                .get(&LayerId::Events)
                .unwrap()
                .queue()
                .prepared
                .is_none()
        );
        assert!(Arc::ptr_eq(
            &good,
            v.layers
                .events_result(&LayerId::Events)
                .unwrap()
                .output
                .as_ref()
                .unwrap()
        ));
    });
}

#[gpui_kit::test]
fn regions_threshold_changes_replace_raw_spans(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    prepare(&view, cx);
    let id = cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            v.add_child_layer(LayerKind::Regions, LayerId::OnsetStrength, w, cx)
                .unwrap()
        })
    });
    cx.run_until_parked();
    let first = view.read_with(cx, |v, _| {
        v.jobs
            .get(&id)
            .unwrap()
            .queue()
            .prepared
            .as_ref()
            .unwrap()
            .clone()
    });
    cx.update(|_w, cx| {
        view.update(cx, |v, cx| {
            v.set_numeric_value(id, "entry", 80.0, cx);
            v.queue_live_update(id, true, cx).unwrap();
        })
    });
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        assert!(!Arc::ptr_eq(
            &first,
            v.jobs.get(&id).unwrap().queue().prepared.as_ref().unwrap()
        ))
    });
}

#[gpui_kit::test]
fn changes_reuse_selection_but_rebuild_a_changed_window(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    let id = cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            crate::tests::support::import_tone(v);
            crate::tests::support::install_energy_scene(
                v,
                LayerId::Energy,
                Default::default(),
                None,
            );
            v.select_layer(LayerId::Energy, w, cx);
            v.add_child_layer(LayerKind::Changes, LayerId::Energy, w, cx)
                .unwrap()
        })
    });
    cx.run_until_parked();
    let first = view.read_with(cx, |v, _| {
        v.jobs
            .get(&id)
            .unwrap()
            .queue()
            .prepared
            .as_ref()
            .unwrap()
            .clone()
    });
    cx.update(|_w, cx| {
        view.update(cx, |v, cx| {
            v.set_numeric_value(id, "sensitivity", 80.0, cx);
            v.queue_live_update(id, true, cx).unwrap();
        })
    });
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        assert!(Arc::ptr_eq(
            &first,
            v.jobs.get(&id).unwrap().queue().prepared.as_ref().unwrap()
        ))
    });
    cx.update(|_w, cx| {
        view.update(cx, |v, cx| {
            v.set_numeric_value(id, "window", 0.5, cx);
            v.queue_live_update(id, true, cx).unwrap();
        })
    });
    cx.run_until_parked();
    view.read_with(cx, |v, _cx| {
        assert!(!Arc::ptr_eq(
            &first,
            v.jobs.get(&id).unwrap().queue().prepared.as_ref().unwrap()
        ));
        let output = v
            .layers
            .events_result(&id)
            .unwrap()
            .output
            .as_ref()
            .unwrap();
        assert_eq!(
            output.events,
            crate::processing::event_detection::dsp::detect(
                output.root_curve().1,
                v.detector_settings(id).unwrap(),
                &AtomicBool::new(false),
                &crate::processing::job_progress::JobProgress::default()
            )
            .unwrap()
        );
    });
}

#[gpui_kit::test]
fn sibling_detectors_share_complete_preparation_with_independent_selection(
    cx: &mut TestAppContext,
) {
    for (kind, layer_kind) in [
        (DetectorKind::AdaptivePeaks, LayerKind::Events),
        (DetectorKind::Peaks, LayerKind::Events),
        (DetectorKind::Regions, LayerKind::Regions),
        (DetectorKind::Changes, LayerKind::Changes),
    ] {
        let (view, cx, _) = setup(cx);
        prepare(&view, cx);
        let parent = view.update(cx, |v, _| {
            if kind == DetectorKind::Changes {
                crate::tests::support::install_energy_scene(
                    v,
                    LayerId::Energy,
                    Default::default(),
                    None,
                );
                LayerId::Energy
            } else {
                LayerId::OnsetStrength
            }
        });
        let donor = cx.update(|w, cx| {
            view.update(cx, |v, cx| {
                let id = v.add_child_layer(layer_kind, parent, w, cx).unwrap();
                v.set_event_detector(id, kind, cx);
                id
            })
        });
        cx.run_until_parked();
        let prepared = view.read_with(cx, |v, _| {
            v.jobs
                .get(&donor)
                .unwrap()
                .queue()
                .prepared
                .as_ref()
                .unwrap()
                .clone()
        });
        let consumer = cx.update(|w, cx| {
            view.update(cx, |v, cx| {
                let id = v.add_child_layer(layer_kind, parent, w, cx).unwrap();
                let temporary_parent = v
                    .add_child_layer(parent.kind(), LayerId::Audio, w, cx)
                    .unwrap();
                for parent in [temporary_parent, parent] {
                    v.layers
                        .move_subtree(
                            id,
                            crate::layers::Placement {
                                parent: Some(parent),
                                before: None,
                            },
                        )
                        .unwrap();
                }
                v.set_event_detector(id, kind, cx);

                match kind {
                    DetectorKind::Peaks => v.set_numeric_value(id, "minimum_height", 80.0, cx),
                    DetectorKind::Regions => v.set_numeric_value(id, "minimum_duration", 0.5, cx),
                    _ => v.set_numeric_value(id, "sensitivity", 80.0, cx),
                }
                v.queue_live_update(id, true, cx).unwrap();
                id
            })
        });
        cx.run_until_parked();
        view.read_with(cx, |v, _cx| {
            assert!(
                Arc::ptr_eq(
                    &prepared,
                    v.jobs
                        .get(&consumer)
                        .unwrap()
                        .queue()
                        .prepared
                        .as_ref()
                        .unwrap()
                ),
                "{kind:?} repeated extraction"
            );
            let output = v
                .layers
                .events_result(&consumer)
                .unwrap()
                .output
                .as_ref()
                .unwrap();
            let settings = v.detector_settings(consumer).unwrap();
            let expected = crate::processing::event_detection::dsp::detect(
                output.root_curve().1,
                settings,
                &AtomicBool::new(false),
                &Default::default(),
            )
            .unwrap();
            assert_eq!(output.events, expected);
            assert_eq!(
                output.root_curve().0.binding,
                v.layers.binding(consumer).unwrap()
            );
        });
        if parent == LayerId::OnsetStrength {
            cx.update(|_, cx| {
                view.update(cx, |v, cx| {
                    let curve = v
                        .layers
                        .events_result(&consumer)
                        .unwrap()
                        .output
                        .as_ref()
                        .unwrap()
                        .root_curve()
                        .1
                        .clone();
                    install_strength_scene(v, parent, curve);
                    v.reconcile_dependents(parent, cx);
                })
            });
            cx.run_until_parked();
            view.read_with(cx, |v, _| {
                assert!(Arc::ptr_eq(
                    &prepared,
                    v.jobs
                        .get(&consumer)
                        .unwrap()
                        .queue()
                        .prepared
                        .as_ref()
                        .unwrap()
                ))
            });
        }
    }
}
