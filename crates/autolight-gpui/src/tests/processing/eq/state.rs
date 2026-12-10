use crate::{
    app::workspace::{RedoCue, UndoCue},
    layers::{LayerId, LayerKind, Placement},
    processing::{
        eq::settings::{BandKind, EqSettings as Settings, VERSION},
        inputs::audio::{AudioInput, FilterMetadata, InputSnapshot, ProcessingMetadata},
    },
    tests::support::{eq_settings, setup},
};
use gpui_kit::TestAppContext;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

#[gpui_kit::test]
#[ignore = "frozen release EQ drag-path comparison"]
fn eq_edit_comparison(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    let (_dir, source) = crate::tests::support::pcm_fixture(2, 8193);
    view.update(cx, |v, _| {
        let source = Arc::new(source);

        v.sources.set_original(1, source);
    });
    let mut parent = LayerId::Audio;
    for depth in 1..=6 {
        parent = cx.update(|window, cx| {
            view.update(cx, |v, cx| {
                v.add_child_layer(LayerKind::FrequencyFilter, parent, window, cx)
                    .unwrap()
            })
        });
        cx.run_until_parked();
        if depth != 1 && depth != 6 {
            continue;
        }
        for listening in [false, true] {
            view.update(cx, |v, cx| {
                v.listen_to(
                    if listening {
                        AudioInput::Layer(parent)
                    } else {
                        AudioInput::Original
                    },
                    cx,
                );
                assert!(v.filter_output_is_current(parent));
                if listening {
                    assert!(v.live_eq.is_some_and(|(id, _, _)| id == parent));
                }
                let mut settings = eq_settings(&[(BandKind::LowPass, 1_000_000)]);
                let mut step = 0;
                crate::tests::support::measure::measure(
                    &format!("eq-edit-depth-{depth}-listening-{listening}"),
                    1000,
                    || {
                        step += 1;
                        settings.bands[0].frequency_millihz = 1_000_000 + step % 2 * 100_000;
                        v.request_frequency_filter(parent, settings.clone(), false, cx)
                            .unwrap();
                    },
                );
                v.request_frequency_filter(parent, settings, true, cx)
                    .unwrap();
            });
            cx.run_until_parked();
        }
    }
}

#[gpui_kit::test]
fn audit_failed_import_keeps_completed_filter_input(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    let (dir, src) = crate::tests::support::pcm_fixture(2, 8193);
    let (filter, energy) = cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            let src = Arc::new(src);

            v.sources.set_original(1, src);
            let filter = v
                .add_child_layer(LayerKind::FrequencyFilter, LayerId::Audio, w, cx)
                .unwrap();
            let energy = v.add_child_layer(LayerKind::Energy, filter, w, cx).unwrap();
            (filter, energy)
        })
    });
    cx.run_until_parked();
    let key = view.read_with(cx, |v, _| v.analysis_source(energy).unwrap().audio.key);
    view.update(cx, |v, cx| {
        v.import_path(dir.path().join("missing.mp3"), cx)
    });
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        assert!(v.import.error.is_some());
        assert!(v.filter_output_is_current(filter));
        assert_eq!(v.analysis_source(energy).unwrap().audio.key, key);
    });
}

#[gpui_kit::test]
fn audit_offscreen_audio_does_not_exhaust_detail_budget(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    let (_dir, src) = crate::tests::support::pcm_fixture(2, 20_000);
    let key = cx.update(|_w, cx| {
        view.update(cx, |v, cx| {
            let src = Arc::new(src);

            v.sources.set_original(1, src.clone());
            let audio = v.resolve_source(AudioInput::Original).unwrap();
            for _ in 0..33 {
                let id = v
                    .layers
                    .insert(
                        LayerKind::FrequencyFilter,
                        Placement {
                            parent: Some(LayerId::Audio),
                            before: None,
                        },
                    )
                    .unwrap();
                let input = InputSnapshot {
                    binding: v.layers.binding(id).unwrap(),
                    audio: audio.clone(),
                };
                let output = v
                    .publish_audio(
                        id,
                        &input,
                        src.clone(),
                        ProcessingMetadata::FrequencyFilter(FilterMetadata {
                            settings: Settings::default(),
                            version: VERSION.into(),
                        }),
                    )
                    .unwrap();
                v.install_layer(id, None);
                v.layers.filters_result_mut(&id).unwrap().completed.output = Some(output);
            }
            v.layer_offset = 0.0;
            v.viewport.pixels_per_second = 4096.0;
            v.viewport.start_seconds = 0.0;
            v.viewport.duration_seconds = src.duration_seconds();
            v.prepare_detail(1200.0, 2.0, cx);
            audio.key
        })
    });
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        assert!(v.detail.borrow().peak(key, 3, 4).is_some())
    });
}

#[gpui_kit::test]
fn frequency_filter_state_deep_readiness_has_bounded_work(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    let (_dir, src) = crate::tests::support::pcm_fixture(2, 17);
    cx.update(|_w, cx| {
        view.update(cx, |v, _cx| {
            let src = Arc::new(src);

            v.sources.set_original(1, src.clone());
            let mut parent = LayerId::Audio;
            let mut chain = Vec::new();
            for depth in 1..=12 {
                let id = v
                    .layers
                    .insert(
                        LayerKind::FrequencyFilter,
                        Placement {
                            parent: Some(parent),
                            before: None,
                        },
                    )
                    .unwrap();
                let input = InputSnapshot {
                    binding: v.layers.binding(id).unwrap(),
                    audio: v
                        .resolve_source(if parent.kind() == LayerKind::Audio {
                            AudioInput::Original
                        } else {
                            AudioInput::Layer(parent)
                        })
                        .unwrap(),
                };
                let output = v
                    .publish_audio(
                        id,
                        &input,
                        src.clone(),
                        ProcessingMetadata::FrequencyFilter(FilterMetadata {
                            settings: Settings::default(),
                            version: VERSION.into(),
                        }),
                    )
                    .unwrap();
                v.install_layer(id, None);
                v.layers.filters_result_mut(&id).unwrap().completed.output = Some(output);
                chain.push(id);
                parent = id;
                v.sources.take_resolve_count();
                assert!(v.filter_output_is_current(id));
                let lookups = v.sources.take_resolve_count();
                assert!(
                    lookups <= 1,
                    "{depth} nested filters required {lookups} source resolutions"
                );
            }
            let energy = v
                .layers
                .insert(
                    LayerKind::Energy,
                    Placement {
                        parent: Some(parent),
                        before: None,
                    },
                )
                .unwrap();
            v.sources.take_resolve_count();
            assert_eq!(
                v.analysis_source(energy).unwrap().audio.key.provider,
                AudioInput::Layer(parent)
            );
            assert!(v.sources.take_resolve_count() <= 1);
            let input = v.analysis_source(energy).unwrap();
            v.sources.take_resolve_count();
            v.validate_audio_input(&input.audio).unwrap();
            assert!(
                v.sources.take_resolve_count() <= 1,
                "validation revisited lineage prefixes"
            );

            // Even with its PCM still registered, an intermediate filter's changed
            // desired settings must block both deep readiness and child analysis.
            let middle = chain[chain.len() / 2];
            v.layers.eq_mut(middle).unwrap().bands[0].frequency_millihz += 1000;
            assert!(!v.filter_output_is_current(parent));
            assert!(v.analysis_source(energy).is_err());
            (*v.layers.eq_mut(middle).unwrap()) = Settings::default();
            assert!(v.filter_output_is_current(parent));
        })
    });
}
#[gpui_kit::test]
fn frequency_filter_state_nested_publication(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    let (_dir, src) = crate::tests::support::pcm_fixture(2, 8193);
    let (parent, child, energy) = cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            let src = Arc::new(src);

            v.sources.set_original(1, src);
            assert!(!LayerKind::FrequencyFilter.accepts_parent(None));
            for kind in [
                LayerKind::Energy,
                LayerKind::Events,
                LayerKind::Beats,
                LayerKind::Annotations,
            ] {
                assert!(!LayerKind::FrequencyFilter.accepts_parent(Some(kind)));
            }
            let p = v
                .add_child_layer(LayerKind::FrequencyFilter, LayerId::Audio, w, cx)
                .unwrap();
            let c = v
                .add_child_layer(LayerKind::FrequencyFilter, p, w, cx)
                .unwrap();
            let e = v.add_child_layer(LayerKind::Energy, c, w, cx).unwrap();
            assert!(v.analysis_source(e).is_err());
            assert!(!v.filter_output_is_current(c));
            (p, c, e)
        })
    });
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        assert!(v.filter_output_is_current(parent));
        assert!(v.filter_output_is_current(child));
        let src = v.analysis_source(energy).unwrap();
        assert_eq!(src.audio.key.provider, AudioInput::Layer(child));
        assert_eq!(src.audio.lineage.len(), 3);
        assert_eq!(src.audio.filter.as_ref().unwrap().version, VERSION);
        assert_eq!(
            src.audio.applied_input.as_ref().unwrap().key.provider,
            AudioInput::Layer(parent)
        );
    });
}
#[gpui_kit::test]
fn frequency_filter_state_obsolete_generation(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    let (_dir, src) = crate::tests::support::pcm_fixture(1, 8193);
    let id = cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            let src = Arc::new(src);

            v.sources.set_original(1, src);
            v.add_child_layer(LayerKind::FrequencyFilter, LayerId::Audio, w, cx)
                .unwrap()
        })
    });
    cx.run_until_parked();
    view.update(cx, |v, cx| {
        let input = v.analysis_source(id).unwrap();

        let token = Arc::new(AtomicBool::new(false));
        v.request_frequency_filter(id, eq_settings(&[(BandKind::HighPass, 40_000)]), false, cx)
            .unwrap();
        assert!(v.check_completion(id, &input, &token).is_none());
        assert!(v.resolve_source(AudioInput::Layer(id)).is_err());
    });
    cx.run_until_parked();
    view.update(cx, |v, cx| {
        let settings = (*v.layers.eq(id).unwrap()).clone();
        v.request_frequency_filter(id, settings, true, cx).unwrap();
    });
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        assert_eq!(
            v.audio_source(id)
                .unwrap()
                .filter
                .as_ref()
                .unwrap()
                .settings
                .bands[0]
                .kind,
            BandKind::HighPass
        )
    });
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            let input = v.analysis_source(id).unwrap();
            let token = Arc::new(AtomicBool::new(false));
            v.remove_layer(id, w, cx);
            assert!(v.check_completion(id, &input, &token).is_none());
            assert!(v.resolve_source(AudioInput::Layer(id)).is_err());
        })
    });
}
#[gpui_kit::test]
fn frequency_filter_state_latest_request_and_retry(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    let (_dir, src) = crate::tests::support::pcm_fixture(1, 8193);
    let id = cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            let src = Arc::new(src);

            v.sources.set_original(1, src);
            v.add_child_layer(LayerKind::FrequencyFilter, LayerId::Audio, w, cx)
                .unwrap()
        })
    });
    view.update(cx, |v, cx| {
        for low in [100_000, 200_000, 300_000] {
            v.request_frequency_filter(
                id,
                eq_settings(&[(BandKind::HighPass, low), (BandKind::LowPass, 800_000)]),
                false,
                cx,
            )
            .unwrap();
        }
        assert_eq!(
            v.jobs.pending_eq(id).unwrap().0.bands[0].frequency_millihz,
            300_000
        );
        v.request_frequency_filter(id, (*v.layers.eq(id).unwrap()).clone(), true, cx)
            .unwrap();
    });
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        assert!(v.filter_output_is_current(id));
        assert_eq!(
            v.audio_source(id)
                .unwrap()
                .filter
                .as_ref()
                .unwrap()
                .settings
                .bands[0]
                .frequency_millihz,
            300_000
        );
        assert!(v.jobs.get(&id).unwrap().token().is_none());
    });
    view.update(cx, |v, cx| {
        v.remove_source(id);
        v.jobs.get_mut(&id).unwrap().message = Some("test error".into());
        v.request_frequency_filter(id, (*v.layers.eq(id).unwrap()).clone(), true, cx)
            .unwrap();
    });
    cx.run_until_parked();
    view.read_with(cx, |v, _| assert!(v.filter_output_is_current(id)));
}
#[gpui_kit::test]
fn frequency_filter_state_undo_pending_and_copy_before_ready(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    let (_dir, src) = crate::tests::support::pcm_fixture(1, 8193);
    let (p, c, copy) = cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            let src = Arc::new(src);

            v.sources.set_original(1, src);
            let p = v
                .add_child_layer(LayerKind::FrequencyFilter, LayerId::Audio, w, cx)
                .unwrap();
            let c = v
                .add_child_layer(LayerKind::FrequencyFilter, p, w, cx)
                .unwrap();
            let copy = v.duplicate_layer(p, w, cx).unwrap();
            (p, c, copy)
        })
    });
    cx.run_until_parked();
    view.update(cx, |v, cx| {
        v.record_history(cx);
        v.request_frequency_filter(p, eq_settings(&[(BandKind::LowPass, 250_000)]), false, cx)
            .unwrap();
        cx.notify();
    });
    cx.update(|w, cx| view.update(cx, |v, cx| v.undo_cue(&UndoCue, w, cx)));
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        assert_eq!(v.layers.eq(p).unwrap().bands.len(), 2);
        assert!(v.filter_output_is_current(p));
        assert!(v.filter_output_is_current(c));
        assert!(v.filter_output_is_current(copy));
        let child = v.layers.subtree_ids(copy)[1];
        assert!(v.filter_output_is_current(child));
        assert_eq!(
            v.analysis_source(child).unwrap().audio.key.provider,
            AudioInput::Layer(copy)
        );
    });
}
#[gpui_kit::test]
fn frequency_filter_state_history_restores_compatible_chain(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    let (_dir, src) = crate::tests::support::pcm_fixture(1, 8193);
    let (p, c) = cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            let src = Arc::new(src);

            v.sources.set_original(1, src);
            let p = v
                .add_child_layer(LayerKind::FrequencyFilter, LayerId::Audio, w, cx)
                .unwrap();
            let c = v
                .add_child_layer(LayerKind::FrequencyFilter, p, w, cx)
                .unwrap();
            (p, c)
        })
    });
    cx.run_until_parked();
    let saved = view.read_with(cx, |v, _| v.audio_source(c).unwrap());
    view.update(cx, |v, cx| {
        v.record_history(cx);
        v.layers.rename(p, "Bass").unwrap();
        cx.notify();
    });
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            v.undo_cue(&UndoCue, w, cx);
            let restored = v.resolve_source(AudioInput::Layer(c)).unwrap();
            assert_eq!(restored.key, saved.key);
            assert!(Arc::ptr_eq(&restored.source, &saved.source));
            v.redo_cue(&RedoCue, w, cx);
            assert!(v.filter_output_is_current(c));
        })
    });
}
#[gpui_kit::test]
fn frequency_filter_state_provenance_and_reparent(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    let (_dir, src) = crate::tests::support::pcm_fixture(1, 8193);
    let (p, c, other) = cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            let src = Arc::new(src);

            v.sources.set_original(1, src);
            let p = v
                .add_child_layer(LayerKind::FrequencyFilter, LayerId::Audio, w, cx)
                .unwrap();
            let c = v
                .add_child_layer(LayerKind::FrequencyFilter, p, w, cx)
                .unwrap();
            let other = v
                .add_child_layer(LayerKind::FrequencyFilter, LayerId::Audio, w, cx)
                .unwrap();
            (p, c, other)
        })
    });
    cx.run_until_parked();
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            let input = v.analysis_source(c).unwrap();
            let frozen = input.provenance();
            let serialized = serde_json::to_string(&frozen).unwrap();
            assert_eq!(
                serde_json::from_str::<crate::processing::inputs::audio::AudioInputProvenance>(
                    &serialized
                )
                .unwrap(),
                frozen
            );
            let mut legacy =
                serde_json::to_value(v.resolve_source(AudioInput::Original).unwrap().provenance())
                    .unwrap();
            legacy.as_object_mut().unwrap().remove("filter");
            for stage in legacy["lineage"].as_array_mut().unwrap() {
                stage.as_object_mut().unwrap().remove("filter");
            }
            assert!(
                serde_json::from_value::<crate::processing::inputs::audio::AudioInputProvenance>(
                    legacy
                )
                .unwrap()
                .filter
                .is_none()
            );
            assert!(
                v.reparent_layer(
                    c,
                    Placement {
                        parent: Some(other),
                        before: None
                    },
                    cx
                )
                .is_err()
            );
            let mut wrong = crate::tests::support::pcm_fixture(1, 17).1;
            wrong.path = input.audio.source.path.clone();
            assert!(
                v.publish_audio(
                    c,
                    &input,
                    Arc::new(wrong),
                    ProcessingMetadata::FrequencyFilter(FilterMetadata {
                        settings: Settings::default(),
                        version: VERSION.into()
                    })
                )
                .is_err()
            );
            v.request_frequency_filter(p, eq_settings(&[(BandKind::LowPass, 250_000)]), true, cx)
                .unwrap();
            let token = v.jobs.get(&p).unwrap().token().unwrap().clone();
            v.remove_layer(p, w, cx);
            assert!(token.load(Ordering::Relaxed));
            assert!(v.layers.filters_result(&c).is_none());
            assert_eq!(
                frozen.filter.as_ref().unwrap().settings,
                Settings::default()
            );
        })
    });
}

#[gpui_kit::test]
fn frequency_filter_state_one_worker_and_cancelled_completion_after_remove(
    cx: &mut TestAppContext,
) {
    use crate::tests::support::Gate;
    use crate::tests::support::Wait;
    let (view, cx, _) = setup(cx);
    let (_dir, src) = crate::tests::support::pcm_fixture(1, 8193);
    let gate = Arc::new(Gate::default());
    let id = cx.update(|_w, cx| {
        view.update(cx, |v, cx| {
            let src = Arc::new(src);

            v.sources.set_original(1, src);
            let id = v
                .layers
                .insert(
                    LayerKind::FrequencyFilter,
                    Placement {
                        parent: Some(LayerId::Audio),
                        before: None,
                    },
                )
                .unwrap();
            v.install_layer(id, None);
            v.jobs.get_mut(&id).unwrap().gate = Some(Box::pin(Wait(gate.clone())));
            v.request_frequency_filter(id, Settings::default(), true, cx)
                .unwrap();
            id
        })
    });
    cx.run_until_parked();
    let token = view.update(cx, |v, cx| {
        let token = v.jobs.get(&id).unwrap().token().unwrap().clone();
        for hz in [60_000, 80_000, 100_000] {
            v.request_frequency_filter(
                id,
                eq_settings(&[(BandKind::HighPass, hz), (BandKind::LowPass, 250_000)]),
                true,
                cx,
            )
            .unwrap();
            assert!(Arc::ptr_eq(
                &token,
                v.jobs.get(&id).unwrap().token().unwrap()
            ));
        }
        assert!(token.load(Ordering::Relaxed));
        assert_eq!(
            v.jobs.pending_eq(id).unwrap().0.bands[0].frequency_millihz,
            100_000
        );
        token
    });
    gate.release();
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        assert!(v.filter_output_is_current(id));
        assert_eq!(
            v.audio_source(id)
                .unwrap()
                .filter
                .as_ref()
                .unwrap()
                .settings
                .bands[0]
                .frequency_millihz,
            100_000
        );
        assert!(token.load(Ordering::Relaxed));
    });
    let gate = Arc::new(Gate::default());
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            v.jobs.get_mut(&id).unwrap().gate = Some(Box::pin(Wait(gate.clone())));
            v.request_frequency_filter(id, Settings::default(), true, cx)
                .unwrap();
            v.remove_layer(id, w, cx);
        })
    });
    gate.release();
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        assert!(v.resolve_source(AudioInput::Layer(id)).is_err())
    });
}

#[gpui_kit::test]
fn frequency_filter_state_undo_and_import_while_worker_is_gated(cx: &mut TestAppContext) {
    use crate::tests::support::Gate;
    use crate::tests::support::Wait;
    let (view, cx, _) = setup(cx);
    let (_dir, src) = crate::tests::support::pcm_fixture(1, 8193);
    let id = cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            let src = Arc::new(src);

            v.sources.set_original(1, src);
            v.add_child_layer(LayerKind::FrequencyFilter, LayerId::Audio, w, cx)
                .unwrap()
        })
    });
    cx.run_until_parked();
    let saved = view.read_with(cx, |v, _| v.audio_source(id).unwrap());
    let gate = Arc::new(Gate::default());
    view.update(cx, |v, cx| {
        v.record_history(cx);
        v.jobs.get_mut(&id).unwrap().gate = Some(Box::pin(Wait(gate.clone())));
        v.request_frequency_filter(id, eq_settings(&[(BandKind::HighPass, 40_000)]), true, cx)
            .unwrap();
    });
    cx.run_until_parked();
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            let token = v.jobs.get(&id).unwrap().token().unwrap().clone();
            v.undo_cue(&UndoCue, w, cx);
            assert!(token.load(Ordering::Relaxed));
            assert_eq!(v.layers.eq(id).unwrap().bands.len(), 2);
        })
    });
    gate.release();
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        assert!(v.filter_output_is_current(id));
        assert_eq!(v.audio_source(id).unwrap().key, saved.key);
    });
    let (_new_dir, new_source) = crate::tests::support::pcm_fixture(1, 17);
    let gate = Arc::new(Gate::default());
    view.update(cx, |v, cx| {
        v.jobs.get_mut(&id).unwrap().gate = Some(Box::pin(Wait(gate.clone())));
        v.request_frequency_filter(id, eq_settings(&[(BandKind::HighPass, 40_000)]), true, cx)
            .unwrap();
        v.import_path(new_source.path.clone(), cx);
    });
    cx.run_until_parked();
    assert!(view.read_with(cx, |v, _| v.resolve_source(AudioInput::Layer(id)).is_err()));
    gate.release();
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        assert!(v.filter_output_is_current(id));
        let output = v.audio_source(id).unwrap();
        assert_eq!(output.source.frames, 17);
        assert_ne!(output.key, saved.key);
        assert_eq!(
            output.filter.as_ref().unwrap().settings.bands[0].kind,
            BandKind::HighPass
        );
    });
}

#[gpui_kit::test]
fn eq_state_render_only_at_gesture_boundary(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    let (_dir, source) = crate::tests::support::pcm_fixture(2, 8193);
    let (eq, child) = cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            let source = Arc::new(source);

            v.sources.set_original(1, source);
            let eq = v
                .add_child_layer(LayerKind::FrequencyFilter, LayerId::Audio, w, cx)
                .unwrap();
            let child = v.add_child_layer(LayerKind::Energy, eq, w, cx).unwrap();
            (eq, child)
        })
    });
    cx.run_until_parked();
    view.update(cx, |v, cx| {
        let mut settings = crate::processing::eq::settings::EqSettings::default();
        for hz in [50000, 70000, 90000] {
            settings.bands[0].frequency_millihz = hz;
            v.request_frequency_filter(eq, settings.clone(), false, cx)
                .unwrap();
        }
        assert!(v.analysis_source(child).is_err());
        assert!(v.audio_source(eq).is_some());
    });
    cx.executor()
        .advance_clock(std::time::Duration::from_secs(1));
    cx.run_until_parked();
    view.update(cx, |v, cx| {
        assert!(v.jobs.get(&eq).unwrap().token().is_none());
        assert!(!v.processing_visible(eq));
        let settings = (*v.layers.eq(eq).unwrap()).clone();
        v.request_frequency_filter(eq, settings, true, cx).unwrap();
    });
    cx.run_until_parked();
    view.read_with(cx, |v, _| assert!(v.analysis_source(child).is_ok()));
}

#[test]
fn eq_state_applied_provenance_rejects_pre_parametric_settings() {
    use crate::processing::inputs::audio::FilterMetadata;
    let old = serde_json::json!({"settings":{"mode":"BandPass","low_millihz":40000,"high_millihz":250000,"rolloff":"Db24"},"version":"butterworth-zero-phase-1"});
    assert!(serde_json::from_value::<FilterMetadata>(old).is_err());
    let mut settings = Settings::default();
    settings.bands[0].enabled = false;
    settings.bands[1].frequency_millihz = 765432;
    let metadata = FilterMetadata {
        settings: settings.clone(),
        version: VERSION.into(),
    };
    let parsed: FilterMetadata =
        serde_json::from_str(&serde_json::to_string(&metadata).unwrap()).unwrap();
    assert_eq!(parsed.settings, settings);
    assert_eq!(parsed.version, VERSION);
}

#[gpui_kit::test]
fn processing_queues_keep_eq_gesture_flush_and_analysis_cancellation_independent(
    cx: &mut TestAppContext,
) {
    use crate::tests::support::{Gate, Wait};
    let (view, cx, _) = setup(cx);
    let (_dir, source) = crate::tests::support::pcm_fixture(2, 24017);
    let eq = cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            let source = Arc::new(source);

            v.sources.set_original(0, source);
            let eq = v
                .add_child_layer(LayerKind::FrequencyFilter, LayerId::Audio, w, cx)
                .unwrap();
            v.select_layer(LayerId::Energy, w, cx);
            v.analyze_energy(w, cx);
            eq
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
    let analysis = Arc::new(Gate::default());
    let render = Arc::new(Gate::default());
    view.update(cx, |v, cx| {
        v.jobs.gate = Some(Box::pin(Wait(analysis.clone())));
        v.set_numeric_value(LayerId::Energy, "smoothing", 0.75, cx);
        v.queue_live_update(LayerId::Energy, false, cx).unwrap();
        v.jobs.get_mut(&eq).unwrap().gate = Some(Box::pin(Wait(render.clone())));
        v.request_frequency_filter(eq, eq_settings(&[(BandKind::HighPass, 100_000)]), false, cx)
            .unwrap();
    });
    cx.executor()
        .advance_clock(std::time::Duration::from_millis(100));
    cx.run_until_parked();
    let token = view.update(cx, |v, cx| {
        assert!(v.job(LayerId::Energy).unwrap().token().is_some());
        assert!(
            v.job(eq).unwrap().token().is_none(),
            "EQ rendering must wait for mouse-up"
        );
        assert!(!v.processing_visible(eq));
        v.cancel_energy(LayerId::Energy, cx);
        v.request_frequency_filter(eq, v.layers.eq(eq).unwrap().clone(), true, cx)
            .unwrap();
        v.job(eq).unwrap().token().cloned().unwrap()
    });
    cx.run_until_parked();
    assert!(!token.load(Ordering::Relaxed));
    analysis.release();
    render.release();
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        assert!(v.filter_output_is_current(eq));
        assert!(Arc::ptr_eq(
            &original,
            v.layers
                .energy_result(&LayerId::Energy)
                .unwrap()
                .output
                .as_ref()
                .unwrap()
        ));
        assert!(v.job(LayerId::Energy).unwrap().token().is_none());
    });
}
