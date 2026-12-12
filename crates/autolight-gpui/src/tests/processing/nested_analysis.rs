use crate::{
    layers::{LayerId, LayerKind, Placement},
    processing::{
        beat_detection::BeatAnalysis, inputs::audio::AudioInput, section_detection::dsp::Algorithm,
    },
    tests::support::setup,
};
use gpui_kit::TestAppContext;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

#[gpui_kit::test]
fn nested_review_duplicate_bindings_never_revalidate(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    let (_dir, source) = crate::tests::support::pcm_fixture(1, 48001);
    let (p, _) = crate::tests::support::pair(&view, cx, Arc::new(source));
    let section = cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            let id = v.add_layer(LayerKind::Sections, w, cx).unwrap();
            v.reparent_layer(
                id,
                Placement {
                    parent: Some(p),
                    before: None,
                },
                cx,
            )
            .unwrap();
            v.analyze_sections(w, cx);
            id
        })
    });
    cx.run_until_parked();
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            assert!(
                !v.layers
                    .sections_result(&section)
                    .unwrap()
                    .output
                    .as_ref()
                    .unwrap()
                    .starts
                    .is_empty()
            );
            assert!(!v.input_stale(section));
            assert_eq!(v.layers.binding(section).unwrap().revision, 1);
            let clone = v.duplicate_layer(p, w, cx).unwrap();
            let copied = v
                .layers
                .subtree_ids(clone)
                .into_iter()
                .find(|id| id.kind() == LayerKind::Sections)
                .unwrap();
            assert!(v.input_stale(copied));
            v.reparent_layer(
                copied,
                Placement {
                    parent: Some(p),
                    before: None,
                },
                cx,
            )
            .unwrap();
            assert!(
                v.input_stale(copied),
                "moving a copy back to its original parent must not revive its retained result"
            );
            assert!(v.input_queries().live_demand(copied).is_err());
            v.select_layer(copied, w, cx);
            v.select_event_at(copied, 0.0, w, cx);
            assert!(v.event_selection().is_some());
            let before = v.layers.active_cues().unwrap().items().to_vec();
            v.accept_event(w, cx);
            assert_eq!(v.layers.active_cues().unwrap().items(), before.as_slice());
        })
    });
}

#[gpui_kit::test]
fn nested_review_clipboard_keeps_deep_provenance(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    let (_dir, source) = crate::tests::support::pcm_fixture(1, 8193);
    let (_, mut parent) = crate::tests::support::pair(&view, cx, Arc::new(source));
    for _ in 0..8 {
        parent = cx.update(|w, cx| {
            view.update(cx, |v, cx| {
                let id = v
                    .add_child_layer(LayerKind::Harmonic, parent, w, cx)
                    .unwrap();
                v.separate_audio(w, cx);
                id
            })
        });
        cx.run_until_parked();
    }
    let provenance = cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            let beats = v.add_child_layer(LayerKind::Beats, parent, w, cx).unwrap();
            let input = v.analysis_source(beats).unwrap();
            assert_eq!(input.audio.lineage.len(), 11);
            let mut output =
                BeatAnalysis::from_events(vec![0.0, 0.05, 0.1, 0.15], vec![0.0], 8193.0 / 48000.0)
                    .unwrap();
            output.audio_input = Some(input.provenance());
            let token = v
                .begin_job(v.grid_analysis_layer.unwrap_or(LayerId::Beats))
                .unwrap();
            v.publish_test_beats(
                v.grid_analysis_layer.unwrap_or(LayerId::Beats),
                &token,
                Ok(output),
                8193.0 / 48000.0,
            );
            v.select_event_at(beats, 0.05, w, cx);
            v.accept_event(w, cx);
            assert_eq!(v.layers.active_cues().unwrap().items().len(), 1);
            let cue = v.layers.active_cues().unwrap().items()[0].clone();
            v.layers.active_cues_mut().unwrap().select(cue.id);
            v.copy_cue(&crate::app::workspace::CopyCue, w, cx);
            assert!(cx.read_from_clipboard().unwrap().metadata().unwrap().len() > 2048);
            v.preview_seconds = 0.1;
            v.paste_cue(&crate::app::workspace::PasteCue, w, cx);
            assert_eq!(
                v.layers.active_cues().unwrap().items().len(),
                2,
                "Autolight must paste its own deep-chain cue metadata"
            );
            assert_eq!(
                v.layers
                    .active_cues()
                    .unwrap()
                    .selected()
                    .unwrap()
                    .provenance,
                cue.provenance
            );
            cue.provenance
        })
    });
    cx.simulate_keystrokes("cmd-z");
    view.read_with(cx, |v, _| {
        assert_eq!(v.layers.active_cues().unwrap().items().len(), 1)
    });
    cx.simulate_keystrokes("cmd-shift-z");
    view.read_with(cx, |v, _| {
        assert_eq!(v.layers.active_cues().unwrap().items().len(), 2);
        assert!(v.layers.active_cues().unwrap().selected().is_none());
        assert_eq!(
            v.layers.active_cues().unwrap().items()[1].provenance,
            provenance
        );
    });
}

#[gpui_kit::test]
fn nested_analysis_all_families_and_cache(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    let (_dir, source) = crate::tests::support::pcm_fixture(1, 48001);
    let (_, h) = crate::tests::support::pair(&view, cx, Arc::new(source));
    let parent = view.read_with(cx, |v, _| v.audio_source(h).unwrap());
    let direct_energy = crate::processing::energy_detection::methods::analyze(
        &parent.source,
        &AtomicBool::new(false),
        &crate::processing::job_progress::JobProgress::default(),
    )
    .unwrap();
    let direct_onsets = crate::processing::onset_detection::analyze(
        &parent.source,
        &AtomicBool::new(false),
        &crate::processing::job_progress::JobProgress::default(),
    )
    .unwrap();
    let direct_sections = crate::processing::section_detection::analyze(
        &parent.source,
        &AtomicBool::new(false),
        &crate::processing::job_progress::JobProgress::default(),
    )
    .unwrap();
    let mut tested = Vec::new();
    for kind in [
        LayerKind::Energy,
        LayerKind::Changes,
        LayerKind::Events,
        LayerKind::OnsetStrength,
        LayerKind::Sections,
    ] {
        let id = cx.update(|w, cx| {
            view.update(cx, |v, cx| {
                if kind == LayerKind::Changes {
                    let energy = v.add_child_layer(LayerKind::Energy, h, w, cx).unwrap();
                    crate::tests::support::install_energy_scene(
                        v,
                        energy,
                        Default::default(),
                        None,
                    );
                    v.add_child_layer(kind, energy, w, cx).unwrap()
                } else {
                    crate::tests::support::add_under(v, kind, h, w, cx)
                }
            })
        });
        let algorithms: &[Algorithm] = if kind == LayerKind::Sections {
            &Algorithm::ALL
        } else {
            &[Algorithm::TimbreHarmony]
        };
        for &algorithm in algorithms {
            cx.update(|w, cx| {
                view.update(cx, |v, cx| {
                    v.select_layer(id, w, cx);
                    if kind.is_energy() {
                        v.analyze_energy(w, cx);
                    } else if kind.is_curve_event() {
                        v.analyze_selected_events(cx);
                    } else if kind.is_onset() {
                        v.analyze_onsets(w, cx);
                    } else {
                        v.layers.sections_mut(id).unwrap().algorithm = algorithm;
                        v.analyze_sections(w, cx);
                    }
                })
            });
            cx.run_until_parked();
            view.read_with(cx, |v, _| {
                let input = v.analysis_source(id).unwrap();
                let applied = v.applied_input(id).unwrap();
                assert_eq!(input.audio.key, parent.key);
                assert_eq!(applied.binding, Some(input.binding));
                assert_eq!(applied.lineage.len(), 3);
                assert_eq!(applied.key, input.audio.key);
                assert!(!v.input_stale(id));
                match kind {
                    LayerKind::Energy => assert_eq!(
                        v.layers
                            .energy_result(&id)
                            .unwrap()
                            .output
                            .as_ref()
                            .unwrap()
                            .features()
                            .unwrap()
                            .powers(),
                        direct_energy.powers()
                    ),
                    LayerKind::Changes => {
                        let output = v
                            .layers
                            .events_result(&id)
                            .unwrap()
                            .output
                            .as_ref()
                            .unwrap();
                        let energy = v
                            .layers
                            .energy_result(&output.root_curve().0.clone().parent)
                            .unwrap()
                            .output
                            .as_ref()
                            .unwrap();
                        assert!(Arc::ptr_eq(output.root_curve().1, &energy.curve));
                        assert_eq!(energy.features().unwrap().powers(), direct_energy.powers());
                    }
                    LayerKind::Events => assert_eq!(
                        v.layers
                            .events_result(&id)
                            .unwrap()
                            .output
                            .as_ref()
                            .unwrap()
                            .root_curve()
                            .1
                            .values(),
                        direct_onsets.values()
                    ),
                    LayerKind::OnsetStrength => assert_eq!(
                        v.layers
                            .onset_strength_result(&id)
                            .unwrap()
                            .output
                            .as_ref()
                            .unwrap()
                            .curve
                            .values(),
                        direct_onsets.values()
                    ),
                    _ => {
                        let output = v
                            .layers
                            .sections_result(&id)
                            .unwrap()
                            .output
                            .as_ref()
                            .unwrap();
                        assert_eq!(output.scores.profile().features, direct_sections.features);
                        assert_eq!(output.settings.algorithm, algorithm);
                        if algorithm == Algorithm::Sonara {
                            assert!(output.scores.profile().sonara_boundaries.is_some());
                        }
                    }
                }
            });
        }
        let old_input = view.read_with(cx, |v, _| v.analysis_source(id).unwrap());
        view.update(cx, |v, cx| {
            assert!(
                v.reparent_layer(
                    id,
                    Placement {
                        parent: None,
                        before: None,
                    },
                    cx,
                )
                .is_err()
            );
            assert!(v.input_queries().input_is_current(id, &old_input));
            assert!(!v.input_stale(id));
        });
        tested.push((id, old_input));
    }
    // Upstream replacement still invalidates caches, even though unsafe moves
    // are now rejected before they can alter these computed layers.
    view.update(cx, |v, cx| {
        let input = v.analysis_source(h).unwrap();
        let token = v.begin_job(h).unwrap();
        v.finish_hpss(
            h,
            &input,
            &token,
            crate::processing::hpss::Settings::default(),
            Ok(parent.source.clone()),
            cx,
        );
        for (id, old_input) in tested {
            assert!(v.input_stale(id));
            assert!(!v.input_queries().input_is_current(id, &old_input));
            if id.kind() != LayerKind::OnsetStrength {
                assert!(v.input_queries().live_demand(id).is_err());
            }
        }
    });
}

#[gpui_kit::test]
fn nested_analysis_stale_acceptance_and_frozen_history(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    let (_dir, source) = crate::tests::support::pcm_fixture(1, 48001);
    let (p, h) = crate::tests::support::pair(&view, cx, Arc::new(source));
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            let id = v.add_layer(LayerKind::Sections, w, cx).unwrap();
            v.reparent_layer(
                id,
                Placement {
                    parent: Some(h),
                    before: None,
                },
                cx,
            )
            .unwrap();
            v.analyze_sections(w, cx);
        })
    });
    cx.run_until_parked();
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            let section = v.layers.selected;
            v.select_event_at(section, 0.0, w, cx);
            v.accept_event(w, cx);
            let cue = v.layers.active_cues().unwrap().items()[0].clone();
            let provenance = cue.provenance.clone().unwrap();
            assert_eq!(provenance.audio_input.as_ref().unwrap().lineage.len(), 3);
            let json = serde_json::to_string(&provenance).unwrap();
            assert_eq!(
                serde_json::from_str::<crate::annotations::cues::CueProvenance>(&json).unwrap(),
                provenance
            );
            v.layers
                .active_cues_mut()
                .unwrap()
                .rename(cue.id, "Reviewed verse")
                .unwrap();
            let accepted_before = v.layers.active_cues().unwrap().items().to_vec();
            let old_input = v.analysis_source(section).unwrap();
            let beats = v.add_layer(LayerKind::Beats, w, cx).unwrap();
            v.reparent_layer(
                beats,
                Placement {
                    parent: Some(h),
                    before: None,
                },
                cx,
            )
            .unwrap();
            let input = v.analysis_source(beats).unwrap();
            let mut output =
                BeatAnalysis::from_events(vec![0.0, 0.25, 0.5, 0.75], vec![0.0], 1.0).unwrap();
            output.audio_input = Some(input.provenance());
            let token = v
                .begin_job(v.grid_analysis_layer.unwrap_or(LayerId::Beats))
                .unwrap();
            v.publish_test_beats(
                v.grid_analysis_layer.unwrap_or(LayerId::Beats),
                &token,
                Ok(output),
                1.0,
            );
            v.layers
                .analysis_result_mut(&v.grid_analysis_layer.unwrap_or(LayerId::Beats))
                .unwrap()
                .set_offset_seconds(0.01, 1.0)
                .unwrap();
            assert_eq!(v.applied_input(beats).unwrap().binding, Some(input.binding));
            let grid_before = (v.grid.bpm, v.grid.first_beat);
            v.record_history(cx);
            let alias = v.add_layer(LayerKind::Audio, w, cx).unwrap();
            v.record_history(cx);
            v.reparent_layer(
                p,
                Placement {
                    parent: Some(alias),
                    before: None,
                },
                cx,
            )
            .unwrap();
            assert!(v.input_stale(section));
            assert!(v.input_stale(beats));
            assert!(!v.input_queries().input_is_current(section, &old_input));
            v.select_layer(section, w, cx);
            v.select_event_at(section, 0.0, w, cx);
            v.accept_event(w, cx);
            assert_eq!(
                v.layers.active_cues().unwrap().items(),
                accepted_before.as_slice()
            );
            v.select_layer(beats, w, cx);
            v.select_event_at(beats, 0.51, w, cx);
            assert!(v.event_selection().is_some());
            v.accept_event(w, cx);
            assert_eq!(
                v.layers.active_cues().unwrap().items(),
                accepted_before.as_slice()
            );
            // Keep an applicable estimate to exercise the stale-input guard itself.
            v.layers
                .analysis_result_mut(&v.grid_analysis_layer.unwrap_or(LayerId::Beats))
                .unwrap()
                .estimate = Some(autolight_analysis::beat_detection::grid_fit::Estimate {
                grid: autolight_analysis::beat_grid::BeatGrid::new(240.0, 0.1, 1.0).unwrap(),
                bar_aligned: true,
                error_ms: 0.0,
            });
            v.apply_detected_grid(beats, w, cx);
            assert_eq!((v.grid.bpm, v.grid.first_beat), grid_before);
            assert!(v.analysis_source(section).is_err());
            v.undo_cue(&crate::app::workspace::UndoCue, w, cx);
            v.redo_cue(&crate::app::workspace::RedoCue, w, cx);
            assert_eq!(
                v.layers.active_cues().unwrap().items(),
                accepted_before.as_slice()
            );
            assert_eq!(
                v.layers.active_cues().unwrap().items()[0].provenance,
                cue.provenance
            );
        })
    });
}

#[gpui_kit::test]
fn nested_analysis_beat_jobs_cancel_on_reparent_and_never_use_unready_parent(
    cx: &mut TestAppContext,
) {
    let (view, cx, _) = setup(cx);
    let (_dir, source) = crate::tests::support::pcm_fixture(1, 8193);
    let (_, h) = crate::tests::support::pair(&view, cx, Arc::new(source));
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            for kind in [LayerKind::Beats, LayerKind::Downbeats] {
                let id = v.add_layer(kind, w, cx).unwrap();
                v.reparent_layer(
                    id,
                    Placement {
                        parent: Some(h),
                        before: None,
                    },
                    cx,
                )
                .unwrap();
                let captured = v.analysis_source(id).unwrap();
                assert_eq!(captured.audio.key.provider, AudioInput::Layer(h));
                v.analyze_beats(w, cx);
                let token = v
                    .job(v.grid_analysis_layer.unwrap())
                    .unwrap()
                    .token()
                    .cloned()
                    .unwrap();
                v.reparent_layer(
                    id,
                    Placement {
                        parent: Some(LayerId::Audio),
                        before: None,
                    },
                    cx,
                )
                .unwrap();
                assert!(token.load(Ordering::Relaxed));
                assert!(!v.input_queries().input_is_current(id, &captured));
            }
        })
    });
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        assert!(v.layers.analysis_results().all(|(_, s)| s.output.is_none()))
    });
}
