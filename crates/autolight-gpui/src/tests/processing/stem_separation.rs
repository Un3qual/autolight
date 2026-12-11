use crate::{
    layers::LayerKind,
    processing::{
        inputs::audio::AudioInput,
        stem_separation::{Model, Settings, StemAudio, StemSet},
    },
    tests::support::setup,
};
use gpui_kit::TestAppContext;
use std::sync::Arc;

#[gpui_kit::test]
fn stem_only_edits_keep_inference_and_publish_the_latest_selection(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    let (_dir, source) = crate::tests::support::pcm_fixture(2, 8193);
    let source = Arc::new(source);
    cx.update(|window, cx| {
        view.update(cx, |v, cx| {
            v.sources.set_original(1, source.clone());
            let id = v
                .add_child_layer(LayerKind::Stem, v.layers.records()[0].id, window, cx)
                .unwrap();
            let child = v
                .add_child_layer(LayerKind::Energy, id, window, cx)
                .unwrap();
            let input = v.analysis_source(id).unwrap();
            let mut previous = input.clone();
            previous.binding = v.layers.binding(child).unwrap();
            let child_token = v.begin_job_for_input(child, &previous).unwrap();
            let token = v.begin_job(id).unwrap();
            let settings = v.layers.stem(id).unwrap().clone();
            v.record_history(cx);
            for stem in ["bass", "instrumental", "drums", "vocals"] {
                v.set_stem_settings(
                    id,
                    Settings {
                        stem: stem.into(),
                        ..settings.clone()
                    },
                    cx,
                );
                let running = v.jobs.get(&id).unwrap().token().unwrap();
                assert!(Arc::ptr_eq(running, &token));
                assert!(!token.load(std::sync::atomic::Ordering::Relaxed));
                assert!(child_token.load(std::sync::atomic::Ordering::Relaxed));
            }
            let set = Arc::new(StemSet::new(
                settings.model,
                "test",
                vec![
                    StemAudio {
                        id: "drums",
                        source: source.clone(),
                    },
                    StemAudio {
                        id: "vocals",
                        source: source.clone(),
                    },
                ],
            ));
            v.finish_stem_separation(id, &input, &token, &settings, Ok(set), cx);
            let output = v.resolve_source_ref(AudioInput::Layer(id)).unwrap();
            assert_eq!(output.stem.as_ref().unwrap().settings.stem, "vocals");

            assert!(v.jobs.get(&id).unwrap().token().is_none());
            assert_eq!(v.layers.stems_result(&id).unwrap().completed.run, 1);
            v.undo_document(false, window, cx);
            assert_eq!(v.layers.stem(id).unwrap().stem, "drums");
            v.undo_document(true, window, cx);
            assert_eq!(
                v.resolve_source_ref(AudioInput::Layer(id))
                    .unwrap()
                    .stem
                    .as_ref()
                    .unwrap()
                    .settings
                    .stem,
                "vocals"
            );
        })
    });
}

#[gpui_kit::test]
fn stem_only_edit_cannot_publish_a_set_from_a_replaced_input(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    let (_dir, source) = crate::tests::support::pcm_fixture(2, 8193);
    let source = Arc::new(source);
    cx.update(|window, cx| {
        view.update(cx, |v, cx| {
            v.sources.set_original(1, source.clone());
            let id = v
                .add_child_layer(LayerKind::Stem, v.layers.records()[0].id, window, cx)
                .unwrap();
            let input = v.analysis_source(id).unwrap();

            let token = v.begin_job(id).unwrap();
            let settings = v.layers.stem(id).unwrap().clone();
            v.set_stem_settings(
                id,
                Settings {
                    stem: "vocals".into(),
                    ..settings.clone()
                },
                cx,
            );
            v.sources.set_original(2, source.clone());
            let set = Arc::new(StemSet::new(
                settings.model,
                "test",
                vec![StemAudio {
                    id: "vocals",
                    source,
                }],
            ));
            v.finish_stem_separation(id, &input, &token, &settings, Ok(set), cx);
            assert!(v.resolve_source_ref(AudioInput::Layer(id)).is_err());
            assert!(v.layers.stems_result(&id).unwrap().set.is_none());
            assert!(v.jobs.get(&id).unwrap().token().is_none());
        })
    });
}

#[gpui_kit::test]
fn instrumental_selected_during_inference_is_prepared_without_repeating_inference(
    cx: &mut TestAppContext,
) {
    let (view, cx, _) = setup(cx);
    let (_dir, source) = crate::tests::support::pcm_fixture(2, 8193);
    let source = Arc::new(source);
    let (id, set) = cx.update(|window, cx| {
        view.update(cx, |v, cx| {
            v.sources.set_original(1, source.clone());
            let id = v
                .add_child_layer(LayerKind::Stem, v.layers.records()[0].id, window, cx)
                .unwrap();
            let input = v.analysis_source(id).unwrap();

            let token = v.begin_job(id).unwrap();
            let settings = v.layers.stem(id).unwrap().clone();
            let set = Arc::new(StemSet::new(
                settings.model,
                "test",
                ["drums", "bass", "other", "vocals"]
                    .into_iter()
                    .map(|id| StemAudio {
                        id,
                        source: source.clone(),
                    })
                    .collect(),
            ));
            v.set_stem_settings(
                id,
                Settings {
                    stem: "instrumental".into(),
                    ..settings.clone()
                },
                cx,
            );
            assert!(!token.load(std::sync::atomic::Ordering::Relaxed));
            assert_eq!(
                v.finish_stem_separation_disposition(
                    id,
                    &input,
                    &token,
                    &settings,
                    Ok(set.clone()),
                    cx
                ),
                crate::processing::jobs::Disposition::Continuing
            );
            assert!(v.layers.stems_result(&id).unwrap().output.is_none());
            assert!(Arc::ptr_eq(
                v.jobs.get(&id).unwrap().token().unwrap(),
                &token
            ));
            (id, set)
        })
    });
    cx.run_until_parked();
    cx.update(|_, cx| {
        view.update(cx, |v, _| {
            let output = v.resolve_source_ref(AudioInput::Layer(id)).unwrap();
            assert_eq!(output.stem.as_ref().unwrap().settings.stem, "instrumental");
            assert!(Arc::ptr_eq(
                &output.source,
                &set.source("instrumental").unwrap()
            ));
            assert!(Arc::ptr_eq(
                v.layers.stems_result(&id).unwrap().set.as_ref().unwrap(),
                &set
            ));
            assert_eq!(v.layers.stems_result(&id).unwrap().completed.run, 1);
        })
    });
}

#[gpui_kit::test]
#[ignore = "paired release stem handoff probe"]
fn stem_mix_handoff_timing(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    let (_dir, source) = crate::tests::support::pcm_fixture(2, 8193);
    let source = Arc::new(source);
    let id = cx.update(|window, cx| {
        view.update(cx, |v, cx| {
            v.sources.set_original(1, source.clone());
            let id = v
                .add_child_layer(LayerKind::Stem, v.layers.records()[0].id, window, cx)
                .unwrap();
            v.set_stem_settings(
                id,
                Settings {
                    stem: "instrumental".into(),
                    ..Settings::default()
                },
                cx,
            );
            id
        })
    });
    let mut handoffs = Vec::new();
    crate::tests::support::measure::measure("instrumental-handoff-to-publication", 30, || {
        let set = cx.update(|_, cx| {
            view.update(cx, |v, cx| {
                v.stem_operations = super::Operations::default();
                let input = v.analysis_source(id).unwrap();
                let token = v.begin_job(id).unwrap();
                let settings = v.layers.stem(id).unwrap().clone();
                let set = Arc::new(StemSet::new(
                    settings.model,
                    "test",
                    vec![StemAudio {
                        id: "drums",
                        source: source.clone(),
                    }],
                ));
                let started = std::time::Instant::now();
                let outcome = v.finish_stem_separation_disposition(
                    id,
                    &input,
                    &token,
                    &settings,
                    Ok(set.clone()),
                    cx,
                );
                handoffs.push(started.elapsed().as_nanos());
                assert_eq!(outcome, crate::processing::jobs::Disposition::Continuing);
                set
            })
        });
        cx.run_until_parked();
        assert!(set.source("instrumental").is_some());
    });
    handoffs.sort_unstable();
    eprintln!(
        "STEM_HANDOFF foreground_ns={}",
        handoffs[handoffs.len() / 2]
    );
    view.read_with(cx, |v, _| {
        assert_eq!(v.layers.stems_result(&id).unwrap().run, 301)
    });
}

#[gpui_kit::test]
fn stem_layers_publish_named_audio_from_their_immediate_parent(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    let (_dir, source) = crate::tests::support::pcm_fixture(2, 8193);
    let source = Arc::new(source);
    cx.update(|window, cx| {
        view.update(cx, |v, cx| {
            v.sources.set_original(1, source.clone());
            let parent = v.layers.records()[0].id;
            let id = v
                .add_child_layer(LayerKind::Stem, parent, window, cx)
                .unwrap();
            let input = v.analysis_source(id).unwrap();

            let token = v.begin_job(id).unwrap();
            let settings = v.layers.stem(id).unwrap().clone();
            let set = Arc::new(StemSet::new(
                settings.model,
                "test",
                vec![StemAudio {
                    id: "drums",
                    source: source.clone(),
                }],
            ));
            v.finish_stem_separation(id, &input, &token, &settings, Ok(set), cx);
            let output = v.resolve_source_ref(AudioInput::Layer(id)).unwrap();
            assert_eq!(output.stem.as_ref().unwrap().settings.stem, "drums");
            assert_eq!(output.lineage.len(), 2);
            assert_eq!(output.applied_input.as_ref().unwrap().key, input.audio.key);
            let output_key = output.key;
            let child = v
                .add_child_layer(LayerKind::Energy, id, window, cx)
                .unwrap();
            assert_eq!(v.analysis_source(child).unwrap().audio.key, output_key);
            assert!(!v.can_add_child(LayerKind::Stem, child));
        })
    });
}

#[gpui_kit::test]
fn changed_model_rejects_old_worker_results(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    let (_dir, source) = crate::tests::support::pcm_fixture(2, 8193);
    let source = Arc::new(source);
    cx.update(|window, cx| {
        view.update(cx, |v, cx| {
            v.sources.set_original(1, source.clone());
            let id = v
                .add_child_layer(LayerKind::Stem, v.layers.records()[0].id, window, cx)
                .unwrap();
            let input = v.analysis_source(id).unwrap();

            let token = v.begin_job(id).unwrap();
            let settings = v.layers.stem(id).unwrap().clone();
            v.layers.set_stem(
                id,
                Settings {
                    model: Model::HtDemucs,
                    stem: "vocals".into(),
                },
            );
            let set = Arc::new(StemSet::new(
                settings.model,
                "test",
                vec![StemAudio {
                    id: "drums",
                    source: source.clone(),
                }],
            ));
            v.finish_stem_separation(id, &input, &token, &settings, Ok(set), cx);
            assert!(v.resolve_source_ref(AudioInput::Layer(id)).is_err());
            assert!(v.jobs.get(&id).unwrap().token().is_none());
        })
    });
}

#[gpui_kit::test]
fn cached_stem_switch_is_immediate_independent_and_undoable(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    let (_dir, source) = crate::tests::support::pcm_fixture(2, 8193);
    let source = Arc::new(source);
    cx.update(|window, cx| {
        view.update(cx, |v, cx| {
            v.perf.borrow_mut().capture.start();

            v.sources.set_original(1, source.clone());
            let parent = v.layers.records()[0].id;
            let a = v
                .add_child_layer(LayerKind::Stem, parent, window, cx)
                .unwrap();
            let b = v
                .add_child_layer(LayerKind::Stem, parent, window, cx)
                .unwrap();
            let input = v.analysis_source(a).unwrap();

            let token = v.begin_job(a).unwrap();
            let settings = v.layers.stem(a).unwrap().clone();
            let set = Arc::new(StemSet::new(
                settings.model,
                "test",
                vec![
                    StemAudio {
                        id: "drums",
                        source: source.clone(),
                    },
                    StemAudio {
                        id: "vocals",
                        source: source.clone(),
                    },
                ],
            ));
            v.finish_stem_separation(a, &input, &token, &settings, Ok(set), cx);
            v.record_history(cx);
            v.set_stem_settings(
                a,
                Settings {
                    stem: "vocals".into(),
                    ..settings.clone()
                },
                cx,
            );
            assert!(v.jobs.get(&a).unwrap().token().is_none());
            assert_eq!(
                v.resolve_source_ref(AudioInput::Layer(a))
                    .unwrap()
                    .stem
                    .as_ref()
                    .unwrap()
                    .settings
                    .stem,
                "vocals"
            );
            assert_eq!(v.layers.stem(b).unwrap().stem, "drums");
            {
                let metrics = v.perf.borrow();
                let run = metrics
                    .capture
                    .runs
                    .iter()
                    .find(|r| r.kind == "Stem separation")
                    .expect("cached selection must be recorded");
                assert_eq!(
                    run.stem.as_ref().unwrap().request,
                    crate::processing::stem_separation::RequestKind::Cached
                );
                assert!(run.speed_x.is_none());
            }
            v.undo_document(false, window, cx);
            assert_eq!(v.layers.stem(a).unwrap().stem, "drums");
            assert_eq!(
                v.resolve_source_ref(AudioInput::Layer(a))
                    .unwrap()
                    .stem
                    .as_ref()
                    .unwrap()
                    .settings
                    .stem,
                "drums"
            );
            v.undo_document(true, window, cx);
            assert_eq!(v.layers.stem(a).unwrap().stem, "vocals");
        })
    });
}

#[gpui_kit::test]
fn undo_during_a_pending_model_change_keeps_restored_settings(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    let (_dir, source) = crate::tests::support::pcm_fixture(2, 8193);
    let source = Arc::new(source);
    cx.update(|window, cx| {
        view.update(cx, |v, cx| {
            v.sources.set_original(1, source.clone());
            let id = v
                .add_child_layer(LayerKind::Stem, v.layers.records()[0].id, window, cx)
                .unwrap();
            let input = v.analysis_source(id).unwrap();

            let token = v.begin_job(id).unwrap();
            let settings = v.layers.stem(id).unwrap().clone();
            let set = Arc::new(StemSet::new(
                settings.model,
                "test",
                vec![StemAudio {
                    id: "drums",
                    source: source.clone(),
                }],
            ));
            v.finish_stem_separation(id, &input, &token, &settings, Ok(set), cx);
            v.record_history(cx);
            // Hold the asynchronous worker boundary so the real settings/undo paths
            // run before a replacement can complete, without running an ML model.
            v.begin_job(id).unwrap();
            v.set_stem_settings(
                id,
                Settings {
                    model: Model::HtDemucs,
                    stem: "drums".into(),
                },
                cx,
            );
            v.undo_document(false, window, cx);
            assert_eq!(v.layers.stem(id).unwrap().model, Model::ScnetSmall);
            assert_eq!(
                v.resolve_source_ref(AudioInput::Layer(id))
                    .unwrap()
                    .stem
                    .as_ref()
                    .unwrap()
                    .settings
                    .model,
                Model::ScnetSmall
            );
        })
    });
}

#[gpui_kit::test]
fn duplicating_a_pending_model_change_does_not_publish_the_old_model(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    let (_dir, source) = crate::tests::support::pcm_fixture(2, 8193);
    let source = Arc::new(source);
    cx.update(|window, cx| {
        view.update(cx, |v, cx| {
            v.sources.set_original(1, source.clone());
            let id = v
                .add_child_layer(LayerKind::Stem, v.layers.records()[0].id, window, cx)
                .unwrap();
            let input = v.analysis_source(id).unwrap();

            let token = v.begin_job(id).unwrap();
            let settings = v.layers.stem(id).unwrap().clone();
            let set = Arc::new(StemSet::new(
                settings.model,
                "test",
                vec![StemAudio {
                    id: "drums",
                    source: source.clone(),
                }],
            ));
            v.finish_stem_separation(id, &input, &token, &settings, Ok(set), cx);
            let ready_copy = v.duplicate_layer(id, window, cx).unwrap();
            assert!(v.resolve_source_ref(AudioInput::Layer(ready_copy)).is_ok());
            v.begin_job(id).unwrap();
            v.set_stem_settings(
                id,
                Settings {
                    model: Model::HtDemucs,
                    stem: "drums".into(),
                },
                cx,
            );
            let pending_copy = v.duplicate_layer(id, window, cx).unwrap();
            assert_eq!(v.layers.stem(pending_copy).unwrap().model, Model::HtDemucs);
            assert!(
                v.resolve_source_ref(AudioInput::Layer(pending_copy))
                    .is_err()
            );
            assert!(
                v.layers
                    .stems_result(&pending_copy)
                    .unwrap()
                    .completed
                    .output
                    .is_none()
            );
        })
    });
}

#[gpui_kit::test]
fn instrumental_selection_reuses_stems_and_publishes_nested_audio_with_history(
    cx: &mut TestAppContext,
) {
    let (view, cx, _) = setup(cx);
    let (_dir, source) = crate::tests::support::pcm_fixture(2, 8193);
    let source = Arc::new(source);
    let id = cx.update(|window, cx| {
        view.update(cx, |v, cx| {
            v.perf.borrow_mut().capture.start();

            v.sources.set_original(1, source.clone());
            let id = v
                .add_child_layer(LayerKind::Stem, v.layers.records()[0].id, window, cx)
                .unwrap();
            let input = v.analysis_source(id).unwrap();

            let token = v.begin_job(id).unwrap();
            let settings = v.layers.stem(id).unwrap().clone();
            let set = Arc::new(StemSet::new(
                settings.model,
                "test",
                ["drums", "bass", "other", "vocals"]
                    .into_iter()
                    .map(|id| StemAudio {
                        id,
                        source: source.clone(),
                    })
                    .collect(),
            ));
            v.finish_stem_separation(id, &input, &token, &settings, Ok(set), cx);
            v.record_history(cx);
            v.set_stem_settings(
                id,
                Settings {
                    stem: "instrumental".into(),
                    ..settings
                },
                cx,
            );
            id
        })
    });
    cx.run_until_parked();
    cx.update(|window, cx| {
        view.update(cx, |v, cx| {
            {
                let perf = v.perf.borrow();
                let run = perf.capture.runs.back().unwrap();
                let stem = run.stem.as_ref().unwrap();
                assert_eq!(
                    stem.request,
                    crate::processing::stem_separation::RequestKind::Cached
                );
                assert_eq!(stem.runtime, Some("test"));
                assert!(stem.stages_ms.contains_key("Mix"));
                assert_eq!(stem.chunks_total, 0);
                assert!(run.speed_x.is_none());
            }
            let output = v.resolve_source_ref(AudioInput::Layer(id)).unwrap();
            assert_eq!(output.stem.as_ref().unwrap().settings.stem, "instrumental");
            let key = output.key;
            let audio = output.source.clone();
            let child = v
                .add_child_layer(LayerKind::Energy, id, window, cx)
                .unwrap();
            assert_eq!(v.analysis_source(child).unwrap().audio.key, key);
            // Return to the selection edit before checking its undo/redo.
            v.undo_document(false, window, cx);
            v.undo_document(false, window, cx);
            assert_eq!(v.layers.stem(id).unwrap().stem, "drums");
            v.undo_document(true, window, cx);
            let restored = v.resolve_source_ref(AudioInput::Layer(id)).unwrap();
            assert_eq!(
                restored.stem.as_ref().unwrap().settings.stem,
                "instrumental"
            );
            assert!(Arc::ptr_eq(&restored.source, &audio));
        })
    });
}

#[gpui_kit::test]
fn stem_publication_keeps_automatically_started_eq_inputs_current(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    let (_dir, source) = crate::tests::support::pcm_fixture(2, 8193);
    let (stem, eq) = cx.update(|window, cx| {
        view.update(cx, |v, cx| {
            let source = Arc::new(source);

            v.sources.set_original(1, source.clone());
            let stem = v
                .add_child_layer(LayerKind::Stem, v.layers.records()[0].id, window, cx)
                .unwrap();
            let eq = v
                .add_child_layer(LayerKind::FrequencyFilter, stem, window, cx)
                .unwrap();
            let input = v.analysis_source(stem).unwrap();
            let settings = v.layers.stem(stem).unwrap().clone();
            let token = v.begin_job(stem).unwrap();
            let set = Arc::new(StemSet::new(
                settings.model,
                "fixture",
                ["drums", "vocals"]
                    .map(|id| StemAudio {
                        id,
                        source: source.clone(),
                    })
                    .into_iter()
                    .collect(),
            ));
            assert!(v.finish_stem_separation(stem, &input, &token, &settings, Ok(set), cx));
            assert!(v.analysis_token(eq).is_some());
            assert!(
                v.job_inputs_current(eq),
                "publication invalidated the newly started EQ"
            );
            (stem, eq)
        })
    });
    cx.run_until_parked();
    view.update(cx, |v, cx| {
        assert!(v.filter_output_is_current(eq));
        let mut settings = v.layers.stem(stem).unwrap().clone();
        settings.stem = "vocals".into();
        v.set_stem_settings(stem, settings, cx);
    });
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        assert!(v.filter_output_is_current(eq));
        assert!(v.computation_current(eq));
        assert_eq!(v.layers.filters_result(&eq).unwrap().run, 2);
        assert_eq!(
            v.applied_input(eq)
                .unwrap()
                .stem
                .as_ref()
                .unwrap()
                .settings
                .stem,
            "vocals"
        );
    });
}

#[gpui_kit::test]
fn retained_child_results_do_not_keep_obsolete_stem_sets_alive(cx: &mut TestAppContext) {
    use crate::layers::LayerId;
    let (view, cx, _) = setup(cx);
    let (_dir, source) = crate::tests::support::pcm_fixture(2, 8193);
    let source = Arc::new(source);
    cx.update(|window, cx| {
        view.update(cx, |v, cx| {
            v.sources.set_original(1, source.clone());
            let parent = v
                .add_child_layer(LayerKind::Stem, LayerId::Audio, window, cx)
                .unwrap();
            let input = v.analysis_source(parent).unwrap();
            let settings = v.layers.stem(parent).unwrap().clone();
            let make_set = || {
                Arc::new(StemSet::new(
                    settings.model,
                    "fixture",
                    ["drums", "bass", "other", "vocals", "instrumental"]
                        .map(|id| StemAudio {
                            id,
                            source: source.clone(),
                        })
                        .into_iter()
                        .collect(),
                ))
            };
            let first = make_set();
            let old_set = Arc::downgrade(&first);
            let token = v.begin_job(parent).unwrap();
            assert!(v.finish_stem_separation(parent, &input, &token, &settings, Ok(first), cx));
            let child = v
                .add_child_layer(LayerKind::Energy, parent, window, cx)
                .unwrap();
            crate::tests::support::install_energy_scene(v, child, Default::default(), None);
            let retained = v
                .layers
                .energy_result(&child)
                .unwrap()
                .output
                .clone()
                .unwrap();
            let old_node = Arc::downgrade(&v.layers.record(parent).unwrap().computation);
            // History deliberately retains outputs; isolate retention through the child graph.
            v.history = Default::default();
            let token = v.begin_job(parent).unwrap();
            assert!(v.finish_stem_separation(
                parent,
                &input,
                &token,
                &settings,
                Ok(make_set()),
                cx
            ));
            assert!(Arc::ptr_eq(
                &retained,
                v.layers
                    .energy_result(&child)
                    .unwrap()
                    .output
                    .as_ref()
                    .unwrap()
            ));
            assert!(v.input_stale(child));
            assert!(
                old_node.upgrade().is_none(),
                "the child retained its obsolete producer node"
            );
            assert!(
                old_set.upgrade().is_none(),
                "the child retained the producer's complete stem set"
            );
        });
    });
}

#[gpui_kit::test]
fn unchanged_stem_requests_preserve_completed_child_identity(cx: &mut TestAppContext) {
    use crate::layers::LayerId;
    let (view, cx, _) = setup(cx);
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            let source = crate::tests::support::readable_source();

            v.sources.set_original(1, source);
            let parent = v
                .add_child_layer(LayerKind::Stem, LayerId::Audio, w, cx)
                .unwrap();
            let input = v.analysis_source(parent).unwrap();
            let settings = v.layers.stem(parent).unwrap().clone();
            let token = v.begin_job(parent).unwrap();
            let set = Arc::new(StemSet::new(
                settings.model,
                "fixture",
                vec![StemAudio {
                    id: "drums",
                    source: input.audio.source.clone(),
                }],
            ));
            assert!(v.finish_stem_separation(parent, &input, &token, &settings, Ok(set), cx));
            let child = v.add_child_layer(LayerKind::Energy, parent, w, cx).unwrap();
            crate::tests::support::install_energy_scene(v, child, Default::default(), None);
            let original = v.layers.record(parent).unwrap().computation.clone();
            assert!(v.computation_current(child));
            v.set_stem_settings(parent, settings.clone(), cx);
            assert!(
                Arc::ptr_eq(&original, &v.layers.record(parent).unwrap().computation),
                "unchanged selection replaced the producer"
            );
            for cancelled in [false, true] {
                let token = v.begin_job(parent).unwrap();
                v.request_stem_separation(parent, cx);
                let job = v.jobs.get_mut(&parent).unwrap();
                job.take_rerun();
                if cancelled {
                    job.cancel();
                }
                assert!(!v.finish_stem_separation(
                    parent,
                    &input,
                    &token,
                    &settings,
                    Err("Fixture failure".into()),
                    cx
                ));
                assert!(
                    Arc::ptr_eq(&original, &v.layers.record(parent).unwrap().computation),
                    "failed/cancelled request replaced the producer"
                );
                assert!(v.computation_current(child));
            }
        })
    });
}

// Synthetic model output still traverses real admission, Work and native completion.
// These fixtures exercise publication policy, not model fidelity.
impl crate::app::workspace::Workspace {
    pub(crate) fn finish_stem_separation(
        &mut self,
        id: crate::layers::LayerId,
        input: &crate::processing::inputs::audio::InputSnapshot,
        token: &Arc<std::sync::atomic::AtomicBool>,
        settings: &Settings,
        result: Result<Arc<StemSet>, String>,
        cx: &mut gpui_kit::Context<Self>,
    ) -> bool {
        self.finish_stem_separation_disposition(id, input, token, settings, result, cx)
            .outcome()
            == crate::processing::jobs::Outcome::Published
    }
    pub(crate) fn finish_stem_separation_disposition(
        &mut self,
        id: crate::layers::LayerId,
        input: &crate::processing::inputs::audio::InputSnapshot,
        token: &Arc<std::sync::atomic::AtomicBool>,
        settings: &Settings,
        result: Result<Arc<StemSet>, String>,
        cx: &mut gpui_kit::Context<Self>,
    ) -> crate::processing::jobs::Disposition {
        use futures::FutureExt;
        let mut request = self
            .stem_operations
            .request(
                &input.audio.source,
                settings.model,
                Arc::new(std::sync::atomic::AtomicBool::new(false)),
            )
            .unwrap();
        // Fixtures may deliberately publish a different completion for the same source/model.
        if request.kind() != crate::processing::stem_separation::RequestKind::Computed {
            request = crate::processing::stem_separation::Operations::default()
                .request(
                    &input.audio.source,
                    settings.model,
                    Arc::new(std::sync::atomic::AtomicBool::new(false)),
                )
                .unwrap();
        }
        request.take_work().unwrap().run(|_, _| result);
        let (_notify, cancelled) = futures::channel::oneshot::channel();
        let result = request.result(cancelled, None).now_or_never().unwrap();
        self.complete_stem_separation(id, input, token, settings, result, cx)
    }
}
