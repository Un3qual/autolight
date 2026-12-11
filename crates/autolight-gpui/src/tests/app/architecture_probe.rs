use crate::layers::LayerLayout;
use crate::{
    layers::{LayerId, LayerKind},
    tests::support::{measure::measure, setup},
};
use gpui_kit::{TestAppContext, test::TestWindowExt};

#[gpui_kit::test]
#[ignore = "paired release history refresh and restore probe"]
fn history_restore_timing(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    for count in [9, 169] {
        cx.update(|window, cx| {
            view.update(cx, |v, cx| {
                while v.layers.records().len() < count {
                    let kind = if v.layers.records().len().is_multiple_of(2) {
                        LayerKind::Energy
                    } else {
                        LayerKind::Annotations
                    };
                    let id = v.layers.add(kind).unwrap();
                    v.install_layer(id, None);
                    v.layers
                        .set_label(id, format!("Default event for {}", id.key()));
                }
                v.record_history(cx);
                let old = v.snap_enabled;
                v.snap_enabled = !old;
                v.record_history(cx);
                measure(&format!("history-refresh-{count}"), 100, || {
                    v.history.changed();
                    v.record_history(cx);
                });
                measure(&format!("undo-redo-{count}"), 30, || {
                    v.undo_document(false, window, cx);
                    assert_eq!(v.snap_enabled, old);
                    v.undo_document(true, window, cx);
                    assert_eq!(v.snap_enabled, !old);
                });
            });
        });
        cx.run_until_parked();
    }
}

#[gpui_kit::test]
#[ignore = "alternating frozen release comparison"]
fn architecture_comparison(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    for count in [8, 32] {
        cx.update(|w, cx| {
            view.update(cx, |v, cx| {
                while v.layers.energy_results().count() < count {
                    v.add_layer(LayerKind::Energy, w, cx).unwrap();
                }
                v.record_history(cx);
                let saved = v.layers.clone();

                measure(&format!("document-compare-{count}"), 100, || {
                    v.layers.same_document(&saved)
                });
                measure(&format!("document-capture-{count}"), 30, || {
                    v.capture_history()
                });
                let mut ids: Vec<_> = v
                    .layers
                    .energy_results()
                    .map(|(id, _)| id)
                    .copied()
                    .collect();
                ids.sort();
                let mut i = 0;
                measure(&format!("select-{count}"), 50, || {
                    v.select_layer(ids[i % ids.len()], w, cx);
                    i += 1;
                });
                v.select_layer(LayerId::Energy, w, cx);
                v.layer_offset = 0.0;
                v.reveal_layer = None;
            })
        });
        cx.run_until_parked();
        // Lay out once, then freeze the same viewport after any pending reveal.
        cx.update(|w, cx| {
            w.render_frame(cx);
        });
        view.update(cx, |v, _| {
            v.layer_offset = 0.0;
            v.reveal_layer = None;
        });
        cx.update(|w, cx| {
            w.render_frame(cx);
        });
        view.read_with(cx, |v, _| {
            assert_eq!(v.layers.selected, LayerId::Energy);
            assert_eq!(v.layer_offset, 0.0);
            let rows: Vec<_> = v
                .layers
                .rows(f32::from(v.timeline_bounds.size.height))
                .into_iter()
                .map(|r| (r.layer.id.key(), r.top, r.height))
                .collect();
            eprintln!(
                "ARCHITECTURE_SCENE {count} {:?} {:?}",
                v.timeline_bounds.size, rows
            );
        });
        cx.update(|w, cx| measure(&format!("frame-{count}"), 5, || w.render_frame(cx)));
        cx.update(|w, cx| {
            measure(&format!("notify-frame-{count}"), 16, || {
                view.update(cx, |v, cx| {
                    v.preview_seconds += 0.016;
                    cx.notify();
                });
                w.draw(cx).clear(cx);
            })
        });
    }

    let mut mixed = Vec::new();
    for count in [64, 160] {
        cx.update(|w, cx| {
            view.update(cx, |v, cx| {
                while mixed.len() < count {
                    let kind = [
                        LayerKind::Energy,
                        LayerKind::Harmonic,
                        LayerKind::Sections,
                        LayerKind::Annotations,
                        LayerKind::Beats,
                    ][mixed.len() % 5];
                    let id = v.layers.add(kind).unwrap();
                    v.install_layer(id, None);
                    v.layers
                        .rename(id, &format!("Synthetic layer {}", mixed.len()))
                        .unwrap();
                    v.layers.resize(id, 64.0);
                    mixed.push(id);
                }
                v.select_layer(LayerId::Energy, w, cx);
                v.layer_offset = 0.0;
                v.reveal_layer = None;
            })
        });
        cx.run_until_parked();
        cx.update(|w, cx| {
            w.render_frame(cx);
        });
        view.update(cx, |v, _| {
            v.layer_offset = 0.0;
            v.reveal_layer = None;
        });
        cx.update(|w, cx| {
            w.render_frame(cx);
        });
        view.read_with(cx, |v, _| {
            assert_eq!(v.layers.selected, LayerId::Energy);
            assert_eq!(v.layer_offset, 0.0);
            let rows: Vec<_> = v
                .layers
                .rows(f32::from(v.timeline_bounds.size.height))
                .into_iter()
                .map(|r| (r.layer.id.key(), r.top, r.height, v.layers.name(r.layer.id)))
                .collect();
            eprintln!(
                "ARCHITECTURE_SCENE mixed-{count} {:?} {:?}",
                v.timeline_bounds.size, rows
            );
        });
        cx.update(|w, cx| measure(&format!("frame-mixed-{count}"), 5, || w.render_frame(cx)));
        cx.update(|w, cx| {
            measure(&format!("notify-frame-mixed-{count}"), 16, || {
                view.update(cx, |v, cx| {
                    v.preview_seconds += 0.016;
                    cx.notify();
                });
                w.draw(cx).clear(cx);
            })
        });
    }
    // Exercise a changing, populated curve rather than only paused/empty rows.
    view.update(cx, |v, _| {
        crate::tests::support::install_energy_steps(v);
        v.playback =
            autolight_playback::Playback::offline(v.sources.original_source().cloned().unwrap());
        v.playback.set_playing(true);
        let d = v.playback.desired();
        v.audio = autolight_playback::Snapshot {
            revision: d.revision,
            source_revision: d.source_revision,
            seek_revision: d.seek_revision,
            seconds: 1.0,
            playing: true,
            error: None,
        };
    });
    cx.run_until_parked();
    cx.update(|w, cx| {
        measure("active-frame-mixed-160", 16, || {
            view.update(cx, |v, cx| {
                v.audio.seconds = if v.audio.seconds < 5.0 { 6.0 } else { 1.0 };
                cx.notify();
            });
            w.draw(cx).clear(cx);
        });
    });
}

fn duplication_scene(
    cx: &mut TestAppContext,
) -> (
    gpui_kit::Entity<crate::app::workspace::Workspace>,
    &mut gpui_kit::VisualTestContext,
    tempfile::TempDir,
    [LayerId; 4],
) {
    use crate::processing::{
        eq::settings::VERSION,
        inputs::audio::{FilterMetadata, ProcessingMetadata},
        stem_separation::{StemAudio, StemSet},
    };
    use std::sync::Arc;
    let (view, cx, _) = setup(cx);
    let (dir, source) = crate::tests::support::pcm_fixture(2, 48001);
    let source = Arc::new(source);
    let ids = cx.update(|_, cx| {
        view.update(cx, |v, cx| {
            v.sources.set_original(0, source.clone());
            crate::tests::support::install_energy_scene(
                v,
                LayerId::Energy,
                Default::default(),
                None,
            );
            v.reconcile_dependents(LayerId::Energy, cx);
            let [eq, hpss, stem] = [
                LayerKind::FrequencyFilter,
                LayerKind::Harmonic,
                LayerKind::Stem,
            ]
            .map(|kind| {
                let id = v.layers.add(kind).unwrap();
                v.install_layer(id, None);
                id
            });
            let input = v.analysis_source(eq).unwrap();
            let output = v
                .publish_audio(
                    eq,
                    &input,
                    source.clone(),
                    ProcessingMetadata::FrequencyFilter(FilterMetadata {
                        settings: v.layers.eq(eq).unwrap().clone(),
                        version: VERSION.into(),
                    }),
                )
                .unwrap();

            v.layers.filters_result_mut(&eq).unwrap().completed.output = Some(output);
            v.jobs.get_mut(&eq).unwrap().test_generation(17);
            let input = v.analysis_source(hpss).unwrap();
            let token = v.begin_job(hpss).unwrap();
            v.finish_hpss(
                hpss,
                &input,
                &token,
                Default::default(),
                Ok(source.clone()),
                cx,
            );
            let input = v.analysis_source(stem).unwrap();
            let settings = v.layers.stem(stem).unwrap().clone();
            let token = v.begin_job(stem).unwrap();
            let set = Arc::new(StemSet::new(
                settings.model,
                "fixture",
                ["drums", "bass", "other", "vocals", "instrumental"]
                    .map(|id| StemAudio {
                        id,
                        source: source.clone(),
                    })
                    .into_iter()
                    .collect(),
            ));
            assert!(v.finish_stem_separation(stem, &input, &token, &settings, Ok(set), cx));
            [LayerId::Energy, eq, hpss, stem]
        })
    });
    cx.run_until_parked();
    (view, cx, dir, ids)
}

#[gpui_kit::test]
fn duplicate_completed_results_keep_identity_provenance_and_cached_sets(cx: &mut TestAppContext) {
    use crate::processing::inputs::audio::AudioInput;
    use std::sync::Arc;
    let (view, cx, _dir, ids) = duplication_scene(cx);
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            for original in ids {
                let copy = v.duplicate_layer(original, w, cx).unwrap();
                if original.is_energy() {
                    assert_eq!(
                        v.layers.energy_result(&original).unwrap().run,
                        v.layers.energy_result(&copy).unwrap().run
                    );
                    assert!(v.jobs.get(&copy).unwrap().token().is_none());
                    assert!(Arc::ptr_eq(
                        v.layers
                            .energy_result(&original)
                            .unwrap()
                            .output
                            .as_ref()
                            .unwrap()
                            .features()
                            .unwrap(),
                        v.layers
                            .energy_result(&copy)
                            .unwrap()
                            .output
                            .as_ref()
                            .unwrap()
                            .features()
                            .unwrap()
                    ));
                    let child = v
                        .layers
                        .subtree_ids(copy)
                        .into_iter()
                        .find(|id| id.kind() == LayerKind::Changes)
                        .unwrap();
                    assert!(!v.input_stale(child));
                    assert_eq!(
                        v.layers
                            .events_result(&child)
                            .unwrap()
                            .output
                            .as_ref()
                            .unwrap()
                            .root_curve()
                            .0
                            .parent,
                        copy
                    );
                } else {
                    let before = v.resolve_source(AudioInput::Layer(original)).unwrap();
                    let after = v.resolve_source(AudioInput::Layer(copy)).unwrap();
                    assert_eq!(after.key.provider, AudioInput::Layer(copy));
                    assert_ne!(before.key, after.key);
                    assert!(Arc::ptr_eq(&before.source, &after.source));
                    assert_eq!(
                        after.applied_input,
                        Some(v.analysis_source(copy).unwrap().provenance())
                    );
                    if original.kind() == LayerKind::Stem {
                        assert!(Arc::ptr_eq(
                            v.layers
                                .stems_result(&original)
                                .unwrap()
                                .set
                                .as_ref()
                                .unwrap(),
                            v.layers.stems_result(&copy).unwrap().set.as_ref().unwrap()
                        ));
                        assert_eq!(
                            v.layers
                                .stems_result(&original)
                                .unwrap()
                                .completed
                                .output
                                .as_ref()
                                .map(|o| &o.applied_input),
                            v.layers
                                .stems_result(&copy)
                                .unwrap()
                                .completed
                                .output
                                .as_ref()
                                .map(|o| &o.applied_input)
                        );
                        assert_eq!(
                            v.layers.stems_result(&original).unwrap().completed.run,
                            v.layers.stems_result(&copy).unwrap().completed.run
                        );
                        assert!(
                            !v.jobs.get(&copy).unwrap().rerun_requested()
                                && v.jobs.get(&copy).unwrap().token().is_none()
                        );
                    } else if original.kind() == LayerKind::FrequencyFilter {
                        assert_eq!(v.jobs.get(&copy).unwrap().queue().generation, 17);
                    }
                }
                v.remove_layer(copy, w, cx);
            }

            // Raw and offset beat data move together; workers remain instance-local.
            let input = v.analysis_source(LayerId::Beats).unwrap();
            let duration = input.audio.source.duration_seconds();
            let mut beats = crate::processing::beat_detection::BeatAnalysis::from_events(
                vec![0.1, 0.4, 0.7],
                vec![0.1],
                duration,
            )
            .unwrap();
            beats.audio_input = Some(input.provenance());
            let token = v.begin_job(LayerId::Beats).unwrap();
            v.finish_beat_analysis(LayerId::Beats, &token, Ok(beats), w, cx);
            v.apply_beat_offset_for(LayerId::Beats, 100.0, cx);
            let original_token = v.begin_job(LayerId::Beats).unwrap();
            let copy = v.duplicate_layer(LayerId::Beats, w, cx).unwrap();

            assert!(Arc::ptr_eq(
                v.layers
                    .analysis_result(&LayerId::Beats)
                    .unwrap()
                    .completed
                    .output
                    .as_ref()
                    .unwrap(),
                v.layers
                    .analysis_result(&copy)
                    .unwrap()
                    .completed
                    .output
                    .as_ref()
                    .unwrap()
            ));
            assert!(Arc::ptr_eq(
                v.layers
                    .analysis_result(&LayerId::Beats)
                    .unwrap()
                    .output
                    .as_ref()
                    .unwrap(),
                v.layers
                    .analysis_result(&copy)
                    .unwrap()
                    .output
                    .as_ref()
                    .unwrap()
            ));
            assert_eq!(
                v.layers
                    .analysis_result(&LayerId::Beats)
                    .unwrap()
                    .offset_seconds,
                v.layers.analysis_result(&copy).unwrap().offset_seconds
            );
            assert_eq!(
                v.layers
                    .analysis_result(&LayerId::Beats)
                    .unwrap()
                    .estimate
                    .map(|e| e.grid),
                v.layers
                    .analysis_result(&copy)
                    .unwrap()
                    .estimate
                    .map(|e| e.grid)
            );
            assert_eq!(
                v.layers
                    .analysis_result(&LayerId::Beats)
                    .unwrap()
                    .completed
                    .run,
                v.layers.analysis_result(&copy).unwrap().completed.run
            );
            assert!(v.jobs.get(&copy).unwrap().token().is_none());
            let copied_token = v.begin_job(copy).unwrap();
            v.publish_test_beats(
                copy,
                &original_token,
                Err("wrong instance".into()),
                f64::INFINITY,
            );
            assert!(Arc::ptr_eq(
                v.jobs.get(&copy).unwrap().token().unwrap(),
                &copied_token
            ));
            v.jobs.get_mut(&LayerId::Beats).unwrap().cancel();
            assert!(original_token.load(std::sync::atomic::Ordering::Relaxed));
            assert!(!copied_token.load(std::sync::atomic::Ordering::Relaxed));
            v.apply_beat_offset_for(copy, -100.0, cx);
            assert_eq!(
                v.layers
                    .analysis_result(&LayerId::Beats)
                    .unwrap()
                    .offset_seconds,
                0.1
            );
            assert_eq!(
                v.layers.analysis_result(&copy).unwrap().offset_seconds,
                -0.1
            );
            for (id, expected) in [(LayerId::Beats, [0.2, 0.5, 0.8]), (copy, [0.0, 0.3, 0.6])] {
                let beats = &v
                    .layers
                    .analysis_result(&id)
                    .unwrap()
                    .output
                    .as_ref()
                    .unwrap()
                    .beats;
                assert_eq!(beats.len(), expected.len());
                assert!(
                    beats
                        .iter()
                        .zip(expected)
                        .all(|(a, b)| (a - b).abs() <= f32::EPSILON),
                    "{id:?}: {beats:?} vs {expected:?}"
                );
            }
            v.remove_layer(copy, w, cx);

            let curve = Arc::new(
                autolight_analysis::signal_curve::SignalCurve::new(
                    vec![0.1, 0.9, 0.1],
                    duration / 3.0,
                    duration,
                )
                .unwrap(),
            );
            crate::tests::support::install_strength_scene(v, LayerId::OnsetStrength, curve.clone());
            let original_token = v.begin_job(LayerId::OnsetStrength).unwrap();
            let copy = v.duplicate_layer(LayerId::OnsetStrength, w, cx).unwrap();

            assert!(v.jobs.get(&copy).unwrap().token().is_none());
            assert!(Arc::ptr_eq(
                &v.layers
                    .onset_strength_result(&copy)
                    .unwrap()
                    .output
                    .as_ref()
                    .unwrap()
                    .curve,
                &curve
            ));
            assert!(!original_token.load(std::sync::atomic::Ordering::Relaxed));
            v.remove_layer(copy, w, cx);
        })
    });
}

#[gpui_kit::test]
#[ignore = "alternating frozen completed-result copy comparison"]
fn architecture_duplication_comparison(cx: &mut TestAppContext) {
    let (view, cx, _dir, ids) = duplication_scene(cx);
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            for original in ids {
                let name = original.kind().key();
                measure(&format!("install-{name}"), 50, || {
                    let pairs = v.layers.duplicate_subtree(original).unwrap();
                    let copy = pairs[0].1;
                    for &(old, new) in &pairs {
                        v.install_layer(new, Some(old));
                    }
                    for &(_, new) in pairs.iter().rev() {
                        v.remove_layer_state(new);
                    }
                    v.layers.remove_subtree(copy);
                });
                measure(&format!("duplicate-remove-{name}"), 50, || {
                    let copy = v.duplicate_layer(original, w, cx).unwrap();
                    v.remove_layer(copy, w, cx);
                });
            }
        })
    });
}

#[path = "inspector_performance.rs"]
mod inspector_performance;

#[gpui_kit::test]
#[ignore = "frozen release graph comparison"]
fn completed_graph_comparison(cx: &mut TestAppContext) {
    use std::sync::Arc;
    let (view, cx, _) = setup(cx);
    let targets = cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            crate::tests::support::install_energy_steps(v);
            crate::tests::support::install_strength_scene(
                v,
                LayerId::OnsetStrength,
                Arc::new(
                    autolight_analysis::signal_curve::SignalCurve::new(
                        (0..400)
                            .map(|i| if i % 30 == 10 { 1.0 } else { 0.0 })
                            .collect(),
                        0.05,
                        20.0,
                    )
                    .unwrap(),
                ),
            );
            v.analyze_events_for(LayerId::Events, cx);
            v.set_grid(120.0, 0.0, w, cx).unwrap();
            let beats = v
                .add_child_layer(LayerKind::BeatFilter, LayerId::Events, w, cx)
                .unwrap();
            let density = v.add_child_layer(LayerKind::Density, beats, w, cx).unwrap();
            let density_events = v
                .add_child_layer(LayerKind::Events, density, w, cx)
                .unwrap();
            let regions = v
                .add_child_layer(LayerKind::Regions, LayerId::Energy, w, cx)
                .unwrap();
            let filter = v
                .add_child_layer(LayerKind::RegionFilter, density_events, w, cx)
                .unwrap();
            v.set_region_filter_source(filter, Some(regions), cx);
            let eq = v
                .add_child_layer(LayerKind::FrequencyFilter, LayerId::Audio, w, cx)
                .unwrap();
            v.viewport = autolight_audio::viewport::Viewport::new(20.0, v.width());
            [LayerId::Energy, density, filter, eq]
        })
    });
    cx.run_until_parked();
    for (name, target) in ["energy", "density", "secondary", "eq"]
        .into_iter()
        .zip(targets)
    {
        cx.update(|w, cx| {
            view.update(cx, |v, cx| {
                v.select_layer(target, w, cx);
                v.reveal_layer = None;
                v.show_added_layer(target);
            })
        });
        cx.run_until_parked();
        cx.update(|w, cx| {
            for _ in 0..10 {
                w.render_frame(cx);
            }
        });
        view.read_with(cx, |v, _| {
            let rows: Vec<_> = v
                .layers
                .rows(f32::from(v.timeline_bounds.size.height))
                .iter()
                .map(|r| {
                    (
                        r.layer.id.key(),
                        r.layer.parent.map(|p| p.key()),
                        r.top,
                        r.height,
                        v.input_stale(r.layer.id),
                        v.layer_processing(r.layer.id),
                        v.layers.event_data(r.layer.id).map(|(e, _)| e.len()),
                    )
                })
                .collect();
            eprintln!(
                "GRAPH_SCENE {name} {:?} {} {:?}",
                v.timeline_bounds.size, v.layer_offset, rows
            );
        });
        view.read_with(cx, |v, _| {
            measure(&format!("current-{name}"), 1000, || {
                v.computation_current(target)
            });
            measure(&format!("reuse-{name}"), 1000, || {
                v.layers
                    .record(target)
                    .unwrap()
                    .computation
                    .reusable(&v.input_queries(), target)
            });
        });
        cx.update(|w, cx| {
            measure(&format!("completed-frame-{name}"), 10, || {
                w.render_frame(cx)
            })
        });
    }
}

#[gpui_kit::test]
#[ignore = "frozen release deep audio query/frame comparison"]
fn deep_audio_graph_comparison(cx: &mut TestAppContext) {
    use crate::{
        layers::Placement,
        processing::{
            eq::settings::{EqSettings, VERSION},
            inputs::audio::{AudioInput, FilterMetadata, ProcessingMetadata},
        },
        tests::support::pcm_fixture,
    };
    use std::sync::Arc;

    let (view, cx, _) = setup(cx);
    let (_dir, source) = pcm_fixture(2, 17);
    let source = Arc::new(source);
    view.update(cx, |v, _| {
        v.sources.set_original(1, source.clone());
    });
    let mut parent = LayerId::Audio;
    let mut built = 0;
    for depth in [8, 32, 64] {
        cx.update(|w, cx| {
            view.update(cx, |v, cx| {
                while built < depth {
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
                    v.install_layer(id, None);
                    let input = v.analysis_source(id).unwrap();
                    v.publish_audio(
                        id,
                        &input,
                        source.clone(),
                        ProcessingMetadata::FrequencyFilter(FilterMetadata {
                            settings: EqSettings::default(),
                            version: VERSION.into(),
                        }),
                    )
                    .unwrap();
                    parent = id;
                    built += 1;
                }
                v.select_layer(parent, w, cx);
                v.reveal_layer = None;
                v.show_added_layer(parent);
            })
        });
        cx.run_until_parked();
        cx.update(|w, cx| {
            for _ in 0..10 {
                w.render_frame(cx);
            }
        });
        view.read_with(cx, |v, _| {
            assert!(v.computation_current(parent));
            let resolved = v.resolve_source(AudioInput::Layer(parent)).unwrap();
            eprintln!(
                "DEEP_GRAPH_SCENE {depth} {:?} {} {:?}",
                v.timeline_bounds.size, v.layer_offset, resolved.key
            );
            measure(&format!("deep-current-{depth}"), 1000, || {
                v.computation_current(parent)
            });
            measure(&format!("deep-source-{depth}"), 1000, || {
                v.resolve_source_ref(AudioInput::Layer(parent))
            });
            assert_eq!(v.audio_source_ref(parent).unwrap().key, resolved.key);
            measure(&format!("display-source-{depth}"), 1000, || {
                v.audio_source_ref(parent)
            });
        });
        cx.update(|w, cx| measure(&format!("deep-frame-{depth}"), 10, || w.render_frame(cx)));
    }
}
