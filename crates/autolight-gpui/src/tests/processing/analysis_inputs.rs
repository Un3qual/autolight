use crate::{
    layers::{LayerId, LayerKind, Placement},
    processing::{
        hpss::{Component, Settings, separate},
        inputs::audio::{AudioInput, SeparationMetadata},
    },
    tests::support::setup,
};
use gpui_kit::{TestAppContext, px, test::TestWindowExt};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

fn install_stale_component_results(
    view: &gpui_kit::Entity<crate::app::workspace::Workspace>,
    cx: &mut gpui_kit::VisualTestContext,
) -> (tempfile::TempDir, std::path::PathBuf) {
    let (dir, source) = crate::tests::support::pcm_fixture(1, 48001);
    let path = source.audio_path().to_path_buf();
    let source = Arc::new(source);
    let output = separate(
        &source,
        Component::Harmonic,
        Settings::default(),
        &AtomicBool::new(false),
        |_| {},
    )
    .unwrap();
    let (provider, root) = cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            v.sources.set_original(1, source);
            let provider = v.add_layer(LayerKind::Harmonic, w, cx).unwrap();
            let root = v.analysis_source(provider).unwrap();
            let token = v.begin_job(provider).unwrap();
            v.finish_hpss(
                provider,
                &root,
                &token,
                Settings::default(),
                Ok(output.clone()),
                cx,
            );
            for layer in [LayerId::Energy, LayerId::OnsetStrength, LayerId::Sections] {
                v.reparent_layer(
                    layer,
                    Placement {
                        parent: Some(provider),
                        before: None,
                    },
                    cx,
                )
                .unwrap();
            }
            (provider, root)
        })
    });
    for layer in [
        LayerId::OnsetStrength,
        LayerId::Energy,
        LayerId::Events,
        LayerId::Sections,
    ] {
        cx.update(|w, cx| view.update(cx, |v, cx| v.select_layer(layer, w, cx)));
        if !layer.is_event_processor() {
            cx.update(|w, cx| w.click("layer-analyze", cx));
        }
        cx.run_until_parked();
        assert!(view.read_with(cx, |v, _| v.applied_input(layer).is_some()));
    }
    view.update(cx, |v, cx| {
        let token = v.begin_job(provider).unwrap();
        v.finish_hpss(provider, &root, &token, Settings::default(), Ok(output), cx);
    });
    cx.run_until_parked();
    (dir, path)
}

#[gpui_kit::test]
fn analysis_inputs_stale_sliders_require_reanalysis(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    let (_dir, _) = install_stale_component_results(&view, cx);
    for layer in [LayerId::Energy, LayerId::Events, LayerId::Sections] {
        cx.update(|w, cx| {
            view.update(cx, |v, cx| {
                v.select_layer(layer, w, cx);
                assert!(v.queue_live_update(layer, true, cx).is_err());
                assert!(v.input_stale(layer));
                assert!(!v.layer_processing(layer));
            })
        });
        cx.update(|w, cx| {
            w.render_frame(cx);
            assert!(!w.find("layer-status").label().unwrap().is_empty());
        });
    }
}

#[gpui_kit::test]
fn analysis_inputs_stale_results_do_not_hide_rendered_job_failures(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    let (_dir, path) = install_stale_component_results(&view, cx);
    let previous = view.read_with(cx, |v, _| {
        (
            v.layers
                .energy_result(&LayerId::Energy)
                .unwrap()
                .output
                .clone()
                .unwrap(),
            v.layers
                .onset_strength_result(&LayerId::OnsetStrength)
                .unwrap()
                .output
                .clone()
                .unwrap(),
            v.layers
                .sections_result(&LayerId::Sections)
                .unwrap()
                .output
                .clone()
                .unwrap(),
        )
    });
    // The current provider key remains valid, but its captured root can no longer be read.
    std::fs::remove_file(path).unwrap();
    for layer in [LayerId::Energy, LayerId::OnsetStrength, LayerId::Sections] {
        cx.update(|w, cx| view.update(cx, |v, cx| v.select_layer(layer, w, cx)));
        cx.update(|w, cx| w.click("layer-analyze", cx));
        cx.run_until_parked();
        let error = view.read_with(cx, |v, _| {
            assert!(v.input_stale(layer));
            assert!(!v.layer_processing(layer));
            match layer.kind() {
                LayerKind::Energy => v
                    .jobs
                    .get(&LayerId::Energy)
                    .unwrap()
                    .message
                    .clone()
                    .unwrap(),
                LayerKind::OnsetStrength => v
                    .jobs
                    .get(&LayerId::OnsetStrength)
                    .unwrap()
                    .message
                    .clone()
                    .unwrap(),
                _ => v
                    .jobs
                    .get(&LayerId::Sections)
                    .unwrap()
                    .message
                    .clone()
                    .unwrap(),
            }
        });
        assert!(error.contains("Cannot open audio"), "{error}");
        cx.update(|w, _| {
            let status = w.find("layer-status");
            assert!(
                status.label().unwrap().contains(&error),
                "{layer:?}: {status:?}"
            );
        });
    }
    view.read_with(cx, |v, _| {
        assert!(Arc::ptr_eq(
            v.layers
                .energy_result(&LayerId::Energy)
                .unwrap()
                .output
                .as_ref()
                .unwrap(),
            &previous.0
        ));
        assert!(Arc::ptr_eq(
            v.layers
                .onset_strength_result(&LayerId::OnsetStrength)
                .unwrap()
                .output
                .as_ref()
                .unwrap(),
            &previous.1
        ));
        assert!(Arc::ptr_eq(
            v.layers
                .sections_result(&LayerId::Sections)
                .unwrap()
                .output
                .as_ref()
                .unwrap(),
            &previous.2
        ));
    });
}

#[gpui_kit::test]
fn analysis_inputs_real_components_reach_all_three_families_and_cached_apply_is_scoped(
    cx: &mut TestAppContext,
) {
    let (view, cx, _) = setup(cx);
    let (_dir, source) = crate::tests::support::pcm_fixture(1, 48001);
    let source = Arc::new(source);
    view.update(cx, |v, _| {
        v.sources.set_original(1, source.clone());
    });
    let mut previous = None;
    for component in [Component::Harmonic, Component::Percussive] {
        let output = separate(
            &source,
            component,
            Settings::default(),
            &AtomicBool::new(false),
            |_| {},
        )
        .unwrap();
        let id = cx.update(|w, cx| {
            view.update(cx, |v, cx| {
                v.add_layer(
                    if component == Component::Harmonic {
                        LayerKind::Harmonic
                    } else {
                        LayerKind::Percussive
                    },
                    w,
                    cx,
                )
                .unwrap()
            })
        });
        let selected = view.update(cx, |v, _| {
            let root = v.analysis_source(id).unwrap();
            v.publish_audio(
                id,
                &root,
                output.clone(),
                SeparationMetadata {
                    component,
                    settings: Settings::default(),
                    version: crate::processing::hpss::VERSION.into(),
                },
            )
            .unwrap()
        });
        let energy = crate::processing::energy_detection::methods::analyze(
            &output,
            &AtomicBool::new(false),
            &crate::processing::job_progress::JobProgress::default(),
        )
        .unwrap();
        let onsets = crate::processing::onset_detection::analyze(
            &output,
            &AtomicBool::new(false),
            &crate::processing::job_progress::JobProgress::default(),
        )
        .unwrap();
        let sections = crate::processing::section_detection::analyze(
            &output,
            &AtomicBool::new(false),
            &crate::processing::job_progress::JobProgress::default(),
        )
        .unwrap();
        let [energy_id, onset_id, section_id] = cx.update(|w, cx| {
            view.update(cx, |v, cx| {
                [LayerKind::Energy, LayerKind::Events, LayerKind::Sections]
                    .map(|kind| crate::tests::support::add_under(v, kind, id, w, cx))
            })
        });
        for layer in [energy_id, onset_id, section_id] {
            cx.update(|w, cx| {
                view.update(cx, |v, cx| {
                    v.select_layer(layer, w, cx);
                    match layer.kind() {
                        LayerKind::Energy => {
                            let _ = v.queue_live_update(v.layers.selected, true, cx);
                        }
                        LayerKind::Events => {
                            let _ = v.queue_live_update(v.layers.selected, true, cx);
                        }
                        _ => {
                            let _ = v.queue_live_update(v.layers.selected, true, cx);
                        }
                    }
                })
            });
            // First use has no cached output; Analyze always starts decoding.
            if view.read_with(cx, |v, _| v.applied_input(layer).is_none()) {
                cx.update(|w, cx| {
                    view.update(cx, |v, cx| match layer.kind() {
                        LayerKind::Energy => v.analyze_energy(w, cx),
                        LayerKind::Events => v.analyze_selected_events(cx),
                        _ => v.analyze_sections(w, cx),
                    })
                });
            }
            cx.run_until_parked();
            view.read_with(cx, |v, _| {
                assert_eq!(v.applied_input(layer).unwrap().key, selected.key);
                assert!(!v.input_stale(layer));
            });
        }
        let features = view.read_with(cx, |v, _| {
            v.layers
                .energy_result(&energy_id)
                .unwrap()
                .output
                .as_ref()
                .unwrap()
                .features()
                .unwrap()
                .clone()
        });
        assert_eq!(features.powers(), energy.powers());
        assert_eq!(
            view.read_with(cx, |v, _| v
                .layers
                .events_result(&onset_id)
                .unwrap()
                .output
                .as_ref()
                .unwrap()
                .root_curve()
                .1
                .values()
                .to_vec()),
            onsets.values()
        );
        assert_eq!(
            view.read_with(cx, |v, _| v
                .layers
                .sections_result(&section_id)
                .unwrap()
                .output
                .as_ref()
                .unwrap()
                .scores
                .profile()
                .levels_db
                .clone()),
            sections.levels_db
        );
        if let Some(before) = previous {
            assert!(!Arc::ptr_eq(&before, &features));
        }
        previous = Some(features.clone());
        cx.update(|w, cx| {
            view.update(cx, |v, cx| {
                v.select_layer(energy_id, w, cx);
                v.queue_live_update(v.layers.selected, true, cx).ok()
            })
        });
        cx.run_until_parked();
        assert!(view.read_with(cx, |v, _| {
            Arc::ptr_eq(
                &features,
                v.layers
                    .energy_result(&energy_id)
                    .unwrap()
                    .output
                    .as_ref()
                    .unwrap()
                    .features()
                    .unwrap(),
            )
        }));
    }
}
#[gpui_kit::test]
fn analysis_inputs_provider_reruns_cancel_jobs_keep_curves_and_cues_history(
    cx: &mut TestAppContext,
) {
    let (view, cx, _) = setup(cx);
    let (_dir, source) = crate::tests::support::pcm_fixture(1, 48001);
    let source = Arc::new(source);
    let output = separate(
        &source,
        Component::Harmonic,
        Settings::default(),
        &AtomicBool::new(false),
        |_| {},
    )
    .unwrap();
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            v.sources.set_original(1, source);
            let provider = v.add_layer(LayerKind::Harmonic, w, cx).unwrap();
            let root = v.analysis_source(provider).unwrap();
            let _snapshot = v
                .publish_audio(
                    provider,
                    &root,
                    output.clone(),
                    SeparationMetadata {
                        component: Component::Harmonic,
                        settings: Settings::default(),
                        version: crate::processing::hpss::VERSION.into(),
                    },
                )
                .unwrap();
            v.reparent_layer(
                LayerId::Sections,
                Placement {
                    parent: Some(provider),
                    before: None,
                },
                cx,
            )
            .unwrap();
            v.select_layer(LayerId::Sections, w, cx);
            let token = v.begin_job(LayerId::Sections).unwrap();
            let mut result = crate::processing::section_detection::SectionAnalysis::derive(
                Arc::new(
                    crate::processing::section_detection::analyze(
                        &output,
                        &AtomicBool::new(false),
                        &crate::processing::job_progress::JobProgress::default(),
                    )
                    .unwrap(),
                ),
                Default::default(),
                &AtomicBool::new(false),
            )
            .unwrap();
            result.audio_input = Some(v.analysis_source(LayerId::Sections).unwrap().provenance());
            v.publish_result(LayerId::Sections, &token, Ok(result), |v, id| {
                v.sections_result_mut(&id)
            });
            v.select_event_at(LayerId::Sections, 0.0, w, cx);
            v.record_history(cx);
            v.accept_event(w, cx);
            let cue = v.layers.active_cues().unwrap().items()[0].clone();
            assert!(
                v.reparent_layer(
                    LayerId::Sections,
                    Placement {
                        parent: None,
                        before: None,
                    },
                    cx,
                )
                .is_err()
            );
            assert_eq!(
                v.layers.active_cues().unwrap().items()[0].provenance,
                cue.provenance
            );
            v.reparent_layer(
                LayerId::Sections,
                Placement {
                    parent: Some(provider),
                    before: None,
                },
                cx,
            )
            .unwrap();
            let pending = v.begin_job(LayerId::Sections).unwrap();
            let job = v.begin_job(provider).unwrap();
            v.finish_hpss(provider, &root, &job, Settings::default(), Ok(output), cx);
            assert!(pending.load(Ordering::Relaxed));
            assert!(v.input_stale(LayerId::Sections));
            assert!(
                v.layers
                    .sections_result(&LayerId::Sections)
                    .unwrap()
                    .output
                    .is_some()
            );
            v.select_event_at(LayerId::Sections, 0.0, w, cx);
            v.record_history(cx);
            v.accept_event(w, cx);
            assert_eq!(v.layers.active_cues().unwrap().items().len(), 1);
            v.undo_cue(&crate::app::workspace::UndoCue, w, cx);
            assert!(v.layers.active_cues().unwrap().items().is_empty());
            v.redo_cue(&crate::app::workspace::RedoCue, w, cx);
            assert_eq!(
                v.layers.active_cues().unwrap().items()[0].provenance,
                cue.provenance
            );
            v.reparent_layer(
                LayerId::Sections,
                Placement {
                    parent: Some(provider),
                    before: None,
                },
                cx,
            )
            .unwrap();
            v.remove_layer(provider, w, cx);
            assert!(v.analysis_source(LayerId::Sections).is_err());
            assert_eq!(
                v.layers.active_cues().unwrap().items()[0].provenance,
                cue.provenance
            );
        })
    });
}
#[gpui_kit::test]
fn analysis_inputs_duplicate_bindings_are_independent_at_small_size(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    cx.simulate_resize(gpui_kit::size(px(820.0), px(460.0)));
    for layer in [
        LayerId::Energy,
        LayerId::Changes,
        LayerId::Events,
        LayerId::OnsetStrength,
        LayerId::Sections,
    ] {
        cx.update(|w, cx| view.update(cx, |v, cx| v.select_layer(layer, w, cx)));
        cx.update(|w, cx| {
            view.update(cx, |v, cx| {
                let layer = if layer == LayerId::Events {
                    LayerId::OnsetStrength
                } else if layer == LayerId::Changes {
                    LayerId::Energy
                } else {
                    layer
                };
                v.reparent_layer(
                    layer,
                    Placement {
                        parent: Some(LayerId::Audio),
                        before: None,
                    },
                    cx,
                )
                .unwrap();
                let copy = v.duplicate_layer(layer, w, cx).unwrap();
                assert_eq!(v.layers.binding(copy).unwrap().parent, Some(LayerId::Audio));
                let alias = v.add_layer(LayerKind::Audio, w, cx).unwrap();
                v.reparent_layer(
                    copy,
                    Placement {
                        parent: Some(alias),
                        before: None,
                    },
                    cx,
                )
                .unwrap();
                assert_eq!(
                    v.layers.binding(layer).unwrap().parent,
                    Some(LayerId::Audio)
                );
            })
        });
    }
}
#[gpui_kit::test]
fn analysis_inputs_late_job_is_discarded_and_new_generation_forces_decode(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    let (_dir, source) = crate::tests::support::pcm_fixture(1, 48001);
    let source = Arc::new(source);
    let output = separate(
        &source,
        Component::Harmonic,
        Settings::default(),
        &AtomicBool::new(false),
        |_| {},
    )
    .unwrap();
    let (provider, root) = cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            v.sources.set_original(1, source.clone());
            let id = v.add_layer(LayerKind::Harmonic, w, cx).unwrap();
            let root = v.analysis_source(id).unwrap();
            let job = v.begin_job(id).unwrap();
            v.finish_hpss(id, &root, &job, Settings::default(), Ok(output.clone()), cx);
            v.reparent_layer(
                LayerId::Energy,
                Placement {
                    parent: Some(id),
                    before: None,
                },
                cx,
            )
            .unwrap();
            v.select_layer(LayerId::Energy, w, cx);
            v.analyze_energy(w, cx);
            (id, root)
        })
    });
    cx.run_until_parked();
    let old = view.read_with(cx, |v, _| {
        v.layers
            .energy_result(&LayerId::Energy)
            .unwrap()
            .output
            .clone()
            .unwrap()
    });
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            v.analyze_energy(w, cx);
            let pending = v
                .jobs
                .get(&LayerId::Energy)
                .unwrap()
                .token()
                .cloned()
                .unwrap();
            let job = v.begin_job(provider).unwrap();
            v.finish_hpss(provider, &root, &job, Settings::default(), Ok(output), cx);
            assert!(pending.load(Ordering::Relaxed));
        })
    });
    cx.run_until_parked();
    assert!(view.read_with(cx, |v, _| {
        Arc::ptr_eq(
            v.layers
                .energy_result(&LayerId::Energy)
                .unwrap()
                .output
                .as_ref()
                .unwrap(),
            &old,
        )
    }));
    assert!(view.read_with(cx, |v, _| v.input_stale(LayerId::Energy)));
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            assert!(v.queue_live_update(v.layers.selected, true, cx).is_err());
            v.analyze_energy(w, cx);
        })
    });
    cx.run_until_parked();
    assert!(!view.read_with(cx, |v, _| {
        Arc::ptr_eq(
            v.layers
                .energy_result(&LayerId::Energy)
                .unwrap()
                .output
                .as_ref()
                .unwrap()
                .features()
                .unwrap(),
            old.features().unwrap(),
        )
    }));
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            v.remove_layer(provider, w, cx);
            assert!(v.layers.binding(LayerId::Energy).is_none());
            let fresh = v.add_layer(LayerKind::Energy, w, cx).unwrap();
            assert_eq!(
                v.analysis_source(fresh).unwrap().audio.key.provider,
                AudioInput::Original
            );
        })
    });
}

#[gpui_kit::test]
fn analysis_inputs_capture_shared_records_and_reject_replacement(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    view.update(cx, |v, _| {
        crate::tests::support::import_tone(v);
        let first = v.analysis_source(LayerId::Energy).unwrap();
        let second = v.analysis_source(LayerId::OnsetStrength).unwrap();
        let displayed = v.audio_source(LayerId::Audio).unwrap();
        assert!(Arc::ptr_eq(&first.audio, &second.audio));
        assert!(Arc::ptr_eq(&first.audio, &displayed));
        v.sources
            .set_original(1, v.sources.original_source().cloned().unwrap());
        assert!(!v.input_queries().input_is_current(LayerId::Energy, &first));
        assert!(first.audio.source.open_audio().is_ok());
    });
}
