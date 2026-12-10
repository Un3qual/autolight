use super::*;
use crate::layers::LayerId;
use crate::processing::energy_detection::EnergyAnalysis;

#[gpui_kit::test]
fn history_ui_undo_retires_live_completions_without_reprocessing_children(cx: &mut TestAppContext) {
    use crate::app::workspace::UndoCue;
    let (view, cx, _) = setup(cx);
    prepare(&view, cx);
    cx.update(|_, cx| view.update(cx, |v, cx| v.analyze_selected_events(cx)));
    cx.run_until_parked();
    let child = cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            v.set_grid(120.0, 0.0, w, cx).unwrap();
            v.grid_visible = true;
            v.add_child_layer(LayerKind::BeatFilter, LayerId::Events, w, cx)
                .unwrap()
        })
    });
    cx.run_until_parked();
    let (onsets, filtered) = view.read_with(cx, |v, _| {
        (
            v.layers
                .events_result(&LayerId::Events)
                .unwrap()
                .output
                .clone()
                .unwrap(),
            v.layers
                .events_result(&child)
                .unwrap()
                .output
                .clone()
                .unwrap_or_else(|| {
                    panic!(
                        "Filter failed: {:?}, {:?}",
                        v.jobs.get(&child).unwrap().message,
                        v.numeric_controls_for(child).unwrap().error
                    )
                }),
        )
    });
    let gate = Arc::new(Gate::default());
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            v.jobs.gate = Some(Box::pin(Wait(gate.clone())));
            change(v, LayerId::Events, 90.0, true, w, cx);
        })
    });
    cx.run_until_parked();
    let token = view.read_with(cx, |v, _| {
        v.jobs
            .get(&LayerId::Events)
            .unwrap()
            .token()
            .cloned()
            .unwrap()
    });
    cx.update(|w, cx| view.update(cx, |v, cx| v.undo_cue(&UndoCue, w, cx)));
    assert!(token.load(Ordering::Relaxed));
    gate.release();
    cx.run_until_parked();
    view.read_with(cx, |v, cx| {
        assert_eq!(v.numeric_value(LayerId::Events, "sensitivity", cx), 50.0);
        assert!(Arc::ptr_eq(
            &onsets,
            v.layers
                .events_result(&LayerId::Events)
                .unwrap()
                .output
                .as_ref()
                .unwrap()
        ));
        assert!(Arc::ptr_eq(
            &filtered,
            v.layers
                .events_result(&child)
                .unwrap()
                .output
                .as_ref()
                .unwrap()
        ));
        assert!(!v.live_running(child));
    });
}

#[gpui_kit::test]
fn history_ui_undo_retires_debounce_timer_before_a_new_edit(cx: &mut TestAppContext) {
    use crate::app::workspace::UndoCue;
    let (view, cx, _) = setup(cx);
    prepare(&view, cx);
    cx.update(|_w, cx| {
        view.update(cx, |v, cx| {
            v.set_numeric_value(LayerId::Events, "sensitivity", 30.0, cx);
            v.queue_live_update(LayerId::Events, false, cx).unwrap();
        })
    });
    cx.run_until_parked();
    cx.executor().advance_clock(Duration::from_millis(40));
    cx.update(|w, cx| view.update(cx, |v, cx| v.undo_cue(&UndoCue, w, cx)));
    cx.update(|_w, cx| {
        view.update(cx, |v, cx| {
            v.set_numeric_value(LayerId::Events, "sensitivity", 70.0, cx);
            v.queue_live_update(LayerId::Events, false, cx).unwrap();
        })
    });
    cx.run_until_parked();
    cx.executor().advance_clock(Duration::from_millis(40));
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        assert_eq!(
            v.layers.events_result(&LayerId::Events).unwrap().run,
            1,
            "the cancelled timer must not flush the newer edit early"
        );
        assert!(
            v.jobs
                .get(&LayerId::Events)
                .unwrap()
                .queue()
                .pending
                .is_some()
        );
    });
    cx.executor().advance_clock(Duration::from_millis(40));
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        assert_eq!(v.layers.events_result(&LayerId::Events).unwrap().run, 2);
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
            70.0
        );
    });
}

#[gpui_kit::test]
fn live_settings_cancellation(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    prepare(&view, cx);
    let gate = Arc::new(Gate::default());
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            v.jobs.gate = Some(Box::pin(Wait(gate.clone())));
            change(v, LayerId::Events, 20.0, true, w, cx);
        })
    });
    cx.run_until_parked();
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            change(v, LayerId::Events, 90.0, true, w, cx);
        })
    });
    cx.update(|_, cx| view.update(cx, |v, cx| v.cancel_curve_events(v.layers.selected, cx)));
    gate.release();
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        assert_eq!(v.layers.events_result(&LayerId::Events).unwrap().run, 1);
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
            50.0
        );
        assert!(!v.live_running(LayerId::Events));
    });
    cx.update(|w, cx| view.update(cx, |v, cx| change(v, LayerId::Events, 90.0, true, w, cx)));
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        assert_eq!(v.layers.events_result(&LayerId::Events).unwrap().run, 2)
    });
}

#[gpui_kit::test]
fn live_settings_parent_replacement_and_removal_retire_queued_work(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    prepare(&view, cx);
    let gate = Arc::new(Gate::default());
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            v.jobs.gate = Some(Box::pin(Wait(gate.clone())));
            change(v, LayerId::Events, 90.0, true, w, cx);
        })
    });
    cx.run_until_parked();
    view.update(cx, |v, _| {
        crate::tests::support::install_strength_scene(
            v,
            LayerId::OnsetStrength,
            Arc::new(Strength::new(vec![0.0; 2000], 0.05, 100.0).unwrap()),
        )
    });
    gate.release();
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        assert_eq!(v.layers.events_result(&LayerId::Events).unwrap().run, 1);
        assert!(v.input_stale(LayerId::Events));
    });
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            change(v, LayerId::Events, 10.0, false, w, cx);
            v.remove_layer(LayerId::OnsetStrength, w, cx);
        })
    });
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        assert!(v.layers.events_result(&LayerId::Events).is_none())
    });
}

#[gpui_kit::test]
fn live_settings_import_retirement_keeps_the_new_source(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    prepare(&view, cx);
    let gate = Arc::new(Gate::default());
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            v.jobs.gate = Some(Box::pin(Wait(gate.clone())));
            change(v, LayerId::Events, 90.0, true, w, cx);
        })
    });
    cx.run_until_parked();
    view.update(cx, |v, cx| {
        let revision = v.import.begin();
        v.finish_import(
            revision,
            Ok(crate::tests::support::readable_source()),
            Duration::ZERO,
            cx,
        );
    });
    gate.release();
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        assert!(
            v.layers
                .events_result(&LayerId::Events)
                .unwrap()
                .output
                .is_none()
        );
        assert!(v.jobs.get(&LayerId::Events).unwrap().token().is_none());
        assert!(!v.live_running(LayerId::Events));
    });
}

#[gpui_kit::test]
fn live_settings_pending_full_scan_uses_the_new_feature_cache(cx: &mut TestAppContext) {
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
    let old = view.read_with(cx, |v, _| {
        v.layers
            .energy_result(&LayerId::Energy)
            .unwrap()
            .output
            .as_ref()
            .unwrap()
            .features()
            .clone()
    });
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            v.analyze_energy(w, cx);
            v.layers.energy_mut(LayerId::Energy).unwrap().aggregation = methods::Aggregation::Beat;
            v.grid_visible = true;
            v.set_grid(100.0, 0.0, w, cx).unwrap();
        })
    });
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        let result = v
            .layers
            .energy_result(&LayerId::Energy)
            .unwrap()
            .output
            .as_ref()
            .unwrap();
        assert_eq!(v.layers.energy_result(&LayerId::Energy).unwrap().run, 3);
        assert!(!Arc::ptr_eq(&old, result.features()));
        assert_eq!(result.config().aggregation, methods::Aggregation::Beat);
        assert!((result.curve.values()[9] - result.curve.values()[10]).abs() < 1e-5);
        assert!((result.curve.values()[12] - result.curve.values()[11]).abs() > 0.01);
    });
}

#[gpui_kit::test]
fn live_typed_failures_keep_their_family_and_last_good_outputs(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    let source = changing_audio();
    let features = Arc::new(
        methods::analyze(
            &source,
            &AtomicBool::new(false),
            &crate::processing::job_progress::JobProgress::default(),
        )
        .unwrap(),
    );
    let mut section_output = SectionAnalysis::derive(
        Arc::new(
            crate::processing::section_detection::analyze(
                &source,
                &AtomicBool::new(false),
                &crate::processing::job_progress::JobProgress::default(),
            )
            .unwrap(),
        ),
        sections::Settings::default(),
        &AtomicBool::new(false),
    )
    .unwrap();
    view.update(cx, |v, cx| {
        v.sources.set_original(0, source);
        crate::tests::support::install_event_scene(
            v,
            LayerId::Events,
            OnsetAnalysis {
                curve: Arc::new(Strength::new(vec![0.0, 1.0, 0.0], 0.05, 0.15).unwrap()),
                events: vec![0.05],
                settings: Settings::default(),
            },
        );
        section_output.audio_input =
            Some(v.analysis_source(LayerId::Sections).unwrap().provenance());

        let section_token = v.begin_job(LayerId::Sections).unwrap();
        v.publish_result(
            LayerId::Sections,
            &section_token,
            Ok(section_output),
            |v, id| v.sections_result_mut(&id),
        );
        let sections = v
            .layers
            .sections_result(&LayerId::Sections)
            .unwrap()
            .output
            .clone()
            .unwrap();
        let mut energy_output = EnergyAnalysis::from_features(
            features.clone(),
            methods::Config::default(),
            None,
            &AtomicBool::new(false),
        )
        .unwrap();
        energy_output.audio_input = Some(v.analysis_source(LayerId::Energy).unwrap().provenance());

        let token = v.begin_job(LayerId::Energy).unwrap();
        v.publish_result(LayerId::Energy, &token, Ok(energy_output), |v, id| {
            v.energy_result_mut(&id)
        });
        let events = v
            .layers
            .events_result(&LayerId::Events)
            .unwrap()
            .output
            .clone()
            .unwrap();
        let energy = v
            .layers
            .energy_result(&LayerId::Energy)
            .unwrap()
            .output
            .clone()
            .unwrap();
        let curve = v.curve_input(LayerId::Events).unwrap();
        let invalid_energy = methods::Config {
            smoothing_seconds: 0.0,
            ..Default::default()
        };
        let invalid_sections = sections::Settings {
            minimum_seconds: 0.0,
            ..Default::default()
        };
        let requests = [
            (
                LayerId::Events,
                Basis::Events {
                    preparation: None,
                    source: crate::processing::event_detection::EventSource::Curve {
                        curve: curve.curve,
                        input: curve.input,
                    },
                    settings: DetectorSettings::Peaks(
                        crate::processing::event_detection::PeakSettings {
                            minimum_height: -1.0,
                            ..Default::default()
                        },
                    ),
                },
            ),
            (
                LayerId::Energy,
                Basis::Curve(crate::processing::curves::Request::Energy {
                    features,
                    config: invalid_energy,
                    grid: None,
                }),
            ),
            (
                LayerId::Sections,
                Basis::Sections {
                    analysis: sections.clone(),
                    settings: invalid_sections,
                },
            ),
        ];
        let selected = v.layers.selected;
        for (id, basis) in requests {
            let input = v.analysis_source(id).unwrap();
            let token = match id {
                LayerId::Events => v.begin_job(id),
                LayerId::Energy => v.begin_job(id),
                LayerId::Sections => v.begin_job(id),
                _ => unreachable!(),
            }
            .unwrap();
            let request = Request {
                origin: Some(v.computation_origin(id).unwrap()),
                diagnostic: None,
                input: input.clone(),
                basis: basis.clone(),
            };
            let output = request.derive(
                &AtomicBool::new(false),
                &crate::processing::job_progress::JobProgress::default(),
            );
            let error = match (&basis, &output) {
                (Basis::Events { .. }, Output::CurveEvents(Err(error)))
                | (Basis::Curve(_), Output::Curve(Err(error)))
                | (Basis::Sections { .. }, Output::Sections(Err(error))) => error.clone(),
                _ => panic!("derivation failure lost its processor family"),
            };
            let cancelled = Request {
                origin: Some(v.computation_origin(id).unwrap()),
                diagnostic: None,
                input: input.clone(),
                basis: basis.clone(),
            }
            .derive(
                &AtomicBool::new(true),
                &crate::processing::job_progress::JobProgress::default(),
            );
            match (&basis, cancelled) {
                (Basis::Events { .. }, Output::CurveEvents(Err(error)))
                | (Basis::Curve(_), Output::Curve(Err(error)))
                | (Basis::Sections { .. }, Output::Sections(Err(error))) => {
                    assert_eq!(error, "Cancelled")
                }
                _ => panic!("cancelled derivation lost its error"),
            }
            let completion = v.check_completion(id, &input, &token).unwrap();
            super::super::publication::finish(output, v, id, completion, true, cx);
            let (run, running, message) = match id {
                LayerId::Events => (
                    v.layers.events_result(&id).unwrap().run,
                    v.jobs.get(&id).unwrap().token().is_some(),
                    v.jobs.get(&id).unwrap().message.clone(),
                ),
                LayerId::Energy => (
                    v.layers.energy_result(&id).unwrap().run,
                    v.jobs.get(&id).unwrap().token().is_some(),
                    v.jobs.get(&id).unwrap().message.clone(),
                ),
                LayerId::Sections => (
                    v.layers.sections_result(&id).unwrap().run,
                    v.jobs.get(&id).unwrap().token().is_some(),
                    v.jobs.get(&id).unwrap().message.clone(),
                ),
                _ => unreachable!(),
            };
            assert_eq!((run, running, message), (1, false, Some(error)));
        }
        assert!(Arc::ptr_eq(
            &events,
            v.layers
                .events_result(&LayerId::Events)
                .unwrap()
                .output
                .as_ref()
                .unwrap()
        ));
        assert!(Arc::ptr_eq(
            &energy,
            v.layers
                .energy_result(&LayerId::Energy)
                .unwrap()
                .output
                .as_ref()
                .unwrap()
        ));
        assert!(Arc::ptr_eq(
            &sections,
            v.layers
                .sections_result(&LayerId::Sections)
                .unwrap()
                .output
                .as_ref()
                .unwrap()
        ));
        assert_eq!(v.layers.selected, selected);
    });
}

#[gpui_kit::test]
fn equivalent_release_reuses_results_but_explicit_analysis_reruns(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    prepare(&view, cx);
    cx.update(|_w, cx| {
        view.update(cx, |v, cx| {
            v.set_numeric_value(LayerId::Events, "sensitivity", 70.0, cx);
            v.queue_live_update(LayerId::Events, false, cx).unwrap();
        })
    });
    cx.run_until_parked();
    cx.executor().advance_clock(Duration::from_millis(80));
    cx.run_until_parked();
    let applied = view.read_with(cx, |v, _| {
        v.layers
            .events_result(&LayerId::Events)
            .unwrap()
            .output
            .clone()
            .unwrap()
    });
    let child = cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            v.set_grid(120.0, 0.0, w, cx).unwrap();
            v.grid_visible = true;
            v.add_child_layer(LayerKind::BeatFilter, LayerId::Events, w, cx)
                .unwrap()
        })
    });
    cx.run_until_parked();
    let descendant = view.read_with(cx, |v, _| {
        v.layers
            .events_result(&child)
            .unwrap()
            .output
            .clone()
            .unwrap()
    });
    let runs = view.read_with(cx, |v, _| {
        (
            v.layers.events_result(&LayerId::Events).unwrap().run,
            v.layers.events_result(&child).unwrap().run,
        )
    });
    cx.update(|_, cx| {
        view.update(cx, |v, cx| {
            v.queue_live_update(LayerId::Events, true, cx).unwrap();
        })
    });
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        assert!(Arc::ptr_eq(
            &applied,
            v.layers
                .events_result(&LayerId::Events)
                .unwrap()
                .output
                .as_ref()
                .unwrap()
        ));
        assert!(Arc::ptr_eq(
            &descendant,
            v.layers
                .events_result(&child)
                .unwrap()
                .output
                .as_ref()
                .unwrap()
        ));
        assert_eq!(
            (
                v.layers.events_result(&LayerId::Events).unwrap().run,
                v.layers.events_result(&child).unwrap().run
            ),
            runs
        );
    });
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            v.select_layer(LayerId::Events, w, cx);
            v.analyze_selected_events(cx);
        })
    });
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        assert_eq!(
            v.layers.events_result(&LayerId::Events).unwrap().run,
            runs.0 + 1
        );
        assert_eq!(v.layers.events_result(&child).unwrap().run, runs.1 + 1);
        assert_eq!(
            v.layers
                .events_result(&LayerId::Events)
                .unwrap()
                .output
                .as_ref()
                .unwrap()
                .events
                .times(),
            applied.events.times()
        );
    });
}

#[gpui_kit::test]
fn equivalent_release_keeps_uncancelled_active_worker(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    prepare(&view, cx);
    let gate = Arc::new(Gate::default());
    cx.update(|_w, cx| {
        view.update(cx, |v, cx| {
            v.jobs.gate = Some(Box::pin(Wait(gate.clone())));
            v.set_numeric_value(LayerId::Events, "sensitivity", 70.0, cx);
            v.queue_live_update(LayerId::Events, false, cx).unwrap();
        })
    });
    cx.run_until_parked();
    cx.executor().advance_clock(Duration::from_millis(80));
    cx.run_until_parked();
    let token = view.read_with(cx, |v, _| {
        v.analysis_token(LayerId::Events).cloned().unwrap()
    });
    cx.update(|_, cx| {
        view.update(cx, |v, cx| {
            v.queue_live_update(LayerId::Events, true, cx).unwrap();
        })
    });
    view.read_with(cx, |v, _| {
        assert!(!token.load(Ordering::Relaxed));
        assert!(
            v.jobs
                .get(&LayerId::Events)
                .unwrap()
                .queue()
                .pending
                .is_none()
        );
    });
    gate.release();
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        assert_eq!(v.layers.events_result(&LayerId::Events).unwrap().run, 2)
    });
}

#[gpui_kit::test]
fn equivalent_pending_release_promotes_readiness_without_a_new_generation(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    prepare(&view, cx);
    cx.update(|_w, cx| {
        view.update(cx, |v, cx| {
            v.set_numeric_value(LayerId::Events, "sensitivity", 70.0, cx);
            v.queue_live_update(LayerId::Events, false, cx).unwrap();
            let generation = v.jobs.get(&LayerId::Events).unwrap().queue().generation;
            assert!(
                v.jobs
                    .get(&LayerId::Events)
                    .unwrap()
                    .queue()
                    .pending
                    .is_some()
            );
            v.queue_live_update(LayerId::Events, true, cx).unwrap();
            assert_eq!(
                v.jobs.get(&LayerId::Events).unwrap().queue().generation,
                generation
            );
            assert!(v.analysis_token(LayerId::Events).is_some());
        })
    });
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        assert_eq!(v.layers.events_result(&LayerId::Events).unwrap().run, 2)
    });
}

#[gpui_kit::test]
fn returning_to_applied_settings_replaces_an_obsolete_active_request(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    prepare(&view, cx);
    let gate = Arc::new(Gate::default());
    cx.update(|_w, cx| {
        view.update(cx, |v, cx| {
            v.jobs.gate = Some(Box::pin(Wait(gate.clone())));
            v.set_numeric_value(LayerId::Events, "sensitivity", 70.0, cx);
            v.queue_live_update(LayerId::Events, true, cx).unwrap();
        })
    });
    cx.run_until_parked();
    let token = view.read_with(cx, |v, _| {
        v.analysis_token(LayerId::Events).cloned().unwrap()
    });
    cx.update(|_w, cx| {
        view.update(cx, |v, cx| {
            v.set_numeric_value(LayerId::Events, "sensitivity", 50.0, cx);
            v.queue_live_update(LayerId::Events, true, cx).unwrap();
            assert!(token.load(Ordering::Relaxed));
            assert!(
                v.jobs
                    .get(&LayerId::Events)
                    .unwrap()
                    .queue()
                    .pending
                    .is_some()
            );
        })
    });
    gate.release();
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        assert_eq!(v.layers.events_result(&LayerId::Events).unwrap().run, 2);
        assert_eq!(
            v.layers
                .events_result(&LayerId::Events)
                .unwrap()
                .output
                .as_ref()
                .unwrap()
                .settings,
            DetectorSettings::AdaptivePeaks(Settings::default())
        );
    });
}

#[gpui_kit::test]
fn full_scans_restore_equivalent_release_after_empty_or_cancelled_intent(cx: &mut TestAppContext) {
    for id in [LayerId::Energy, LayerId::Sections] {
        let (view, cx, _) = setup(cx);
        let source = changing_audio();
        cx.update(|w, cx| {
            view.update(cx, |v, cx| {
                v.sources.set_original(0, source);
                v.select_layer(id, w, cx);
                if id == LayerId::Energy {
                    v.set_numeric_value(id, "smoothing", 0.2, cx);
                } else {
                    v.set_numeric_value(id, "sensitivity", 70.0, cx);
                }
                // Before the first full scan, there is no output to derive from.
                v.queue_live_update(id, true, cx).unwrap();
            })
        });
        for cancelled in [false, true] {
            cx.update(|w, cx| {
                view.update(cx, |v, cx| {
                    v.select_layer(id, w, cx);
                    if cancelled {
                        v.cancel_live_update(id);
                    }
                    if id == LayerId::Energy {
                        v.analyze_energy(w, cx);
                    } else {
                        v.analyze_sections(w, cx);
                    }
                })
            });
            cx.run_until_parked();
            let child = cx.update(|w, cx| {
                view.update(cx, |v, cx| {
                    if id == LayerId::Energy {
                        Some(v.add_child_layer(LayerKind::Changes, id, w, cx).unwrap())
                    } else {
                        None
                    }
                })
            });
            cx.run_until_parked();
            let (energy, sections, descendant, run, child_run) = view.update(cx, |v, _| {
                let energy = v.layers.energy_result(&id).and_then(|s| s.output.clone());
                let sections = v.layers.sections_result(&id).and_then(|s| s.output.clone());
                let (descendant, child_run) = child.map_or((None, 0), |child| {
                    (
                        Some(
                            v.layers
                                .events_result(&child)
                                .unwrap()
                                .output
                                .clone()
                                .unwrap(),
                        ),
                        v.layers.events_result(&child).unwrap().run,
                    )
                });
                let run = if id == LayerId::Energy {
                    v.layers.energy_result(&id).unwrap().run
                } else {
                    v.layers.sections_result(&id).unwrap().run
                };
                assert!(energy.is_some() || sections.is_some());
                assert!(run > 0);
                v.layers.event = Some(crate::annotations::events::EventSelection::single(
                    child.unwrap_or(id),
                    child.map_or(run, |_| child_run),
                    0,
                ));
                (energy, sections, descendant, run, child_run)
            });
            cx.update(|_, cx| view.update(cx, |v, cx| v.queue_live_update(id, true, cx).unwrap()));
            cx.run_until_parked();
            view.read_with(cx, |v, _| {
                if let Some(energy) = &energy {
                    assert_eq!(
                        v.layers.energy_result(&id).unwrap().run,
                        run,
                        "{id:?}, cancelled={cancelled}"
                    );
                    assert!(Arc::ptr_eq(
                        energy,
                        v.layers
                            .energy_result(&id)
                            .unwrap()
                            .output
                            .as_ref()
                            .unwrap()
                    ));
                }
                if let Some(sections) = &sections {
                    assert_eq!(
                        v.layers.sections_result(&id).unwrap().run,
                        run,
                        "{id:?}, cancelled={cancelled}"
                    );
                    assert!(Arc::ptr_eq(
                        sections,
                        v.layers
                            .sections_result(&id)
                            .unwrap()
                            .output
                            .as_ref()
                            .unwrap()
                    ));
                }
                if let Some(child) = child {
                    assert_eq!(v.layers.events_result(&child).unwrap().run, child_run);
                    assert!(Arc::ptr_eq(
                        descendant.as_ref().unwrap(),
                        v.layers
                            .events_result(&child)
                            .unwrap()
                            .output
                            .as_ref()
                            .unwrap()
                    ));
                }
                assert!(v.layers.event.is_some());
            });
        }
    }
}

#[gpui_kit::test]
fn superseded_completion_keeps_the_new_workers_feedback(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    prepare(&view, cx);
    view.update(cx, |v, _| {
        let id = LayerId::Events;
        let input = v.analysis_source(id).unwrap();

        let old = v.begin_job(id).unwrap();
        v.publish_result(id, &old, Err("retired".into()), |v, id| {
            v.events_result_mut(&id)
        });
        let current = v.begin_job(id).unwrap();
        v.jobs.get_mut(&id).unwrap().message = Some("current worker feedback".into());
        assert!(v.check_completion(id, &input, &old).is_none());

        assert!(Arc::ptr_eq(
            v.jobs.get(&id).unwrap().token().unwrap(),
            &current
        ));
        assert_eq!(
            v.jobs.get(&id).unwrap().message.as_deref(),
            Some("current worker feedback")
        );
    });
}
