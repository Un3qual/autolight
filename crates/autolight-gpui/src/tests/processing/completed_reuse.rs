use crate::{
    layers::{LayerId, LayerKind},
    processing::{
        beat_detection::BeatAnalysis,
        job_progress::JobProgress,
        onset_detection::{self, OnsetAnalysis},
    },
    tests::support::setup,
};
use autolight_audio::{source::WaveformSource, test_support::AudioFixture};
use gpui_kit::TestAppContext;
use std::sync::{Arc, atomic::AtomicBool};

fn source() -> Arc<WaveformSource> {
    AudioFixture::new(8000, 1, 16017, |frame, _| {
        let level = if frame % 4000 < 100 { 0.7 } else { 0.1 };
        level * (std::f32::consts::TAU * 440.0 * frame as f32 / 8000.0).sin()
    })
    .source
}

#[gpui_kit::test]
fn completed_beats_reuse_unshifted_events_and_keep_offsets_local(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    let source = source();
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            v.sources.set_original(0, source.clone());
            // A known completed detector result, deliberately distinct from this fixture's inference.
            let mut output =
                BeatAnalysis::from_events(vec![0.25, 0.75, 1.75], vec![0.25], 2.0).unwrap();
            output.audio_input = Some(v.analysis_source(LayerId::Beats).unwrap().provenance());

            let token = v.begin_job(LayerId::Beats).unwrap();
            v.publish_test_beats(
                LayerId::Beats,
                &token,
                Ok(output),
                source.duration_seconds(),
            );
            v.layers
                .analysis_result_mut(&LayerId::Beats)
                .unwrap()
                .set_offset_seconds(0.5, source.duration_seconds())
                .unwrap();
            v.select_layer(LayerId::Downbeats, w, cx);
            v.analyze_beats(w, cx);
        })
    });
    cx.run_until_parked();
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            assert_eq!(
                v.layers
                    .analysis_result(&LayerId::Beats)
                    .unwrap()
                    .output
                    .as_ref()
                    .unwrap()
                    .beats
                    .as_slice(),
                &[0.75, 1.25]
            );

            let output = v
                .layers
                .analysis_result(&LayerId::Downbeats)
                .unwrap()
                .output
                .as_ref()
                .expect("completed beats should be reused");
            assert_eq!(output.beats.as_slice(), &[0.25, 0.75, 1.75]);
            assert_eq!(output.downbeats.as_slice(), &[0.25]);
            assert_eq!(
                v.layers
                    .analysis_result(&LayerId::Downbeats)
                    .unwrap()
                    .completed
                    .run,
                1
            );
            assert_eq!(
                output.audio_input.as_ref().unwrap().binding,
                v.layers.binding(LayerId::Downbeats)
            );
            v.layers
                .analysis_result_mut(&LayerId::Downbeats)
                .unwrap()
                .set_offset_seconds(-0.25, source.duration_seconds())
                .unwrap();
            assert_eq!(
                v.layers
                    .analysis_result(&LayerId::Downbeats)
                    .unwrap()
                    .output
                    .as_ref()
                    .unwrap()
                    .beats
                    .as_slice(),
                &[0.0, 0.5, 1.5]
            );
            // Explicit reruns remain new per-layer runs, even when inference can be reused.
            v.analyze_beats(w, cx);
        })
    });
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        assert_eq!(
            v.layers
                .analysis_result(&LayerId::Downbeats)
                .unwrap()
                .completed
                .run,
            3
        );
        assert_eq!(
            v.layers
                .analysis_result(&LayerId::Beats)
                .unwrap()
                .completed
                .run,
            2
        );
        assert_eq!(
            v.layers
                .analysis_result(&LayerId::Beats)
                .unwrap()
                .output
                .as_ref()
                .unwrap()
                .beats
                .as_slice(),
            &[0.75, 1.25]
        );
    });
}

#[gpui_kit::test]
fn completed_onset_curve_is_shared_with_consumer_provenance(cx: &mut TestAppContext) {
    let source = source();
    let expected = Arc::new(
        onset_detection::analyze(&source, &AtomicBool::new(false), &JobProgress::default())
            .unwrap(),
    );
    let (view, cx, _) = setup(cx);
    let id = cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            v.sources.set_original(0, source);
            let input = v
                .analysis_source(LayerId::OnsetStrength)
                .unwrap()
                .provenance();

            let token = v.begin_job(LayerId::OnsetStrength).unwrap();
            v.publish_result(
                LayerId::OnsetStrength,
                &token,
                Ok(OnsetAnalysis::strength(Some(input), expected.clone())),
                |v, id| v.onset_strength_result_mut(&id),
            );
            let id = v
                .add_child_layer(LayerKind::OnsetStrength, LayerId::Audio, w, cx)
                .unwrap();
            v.select_layer(id, w, cx);
            v.analyze_onsets(w, cx);
            id
        })
    });
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        let output = v
            .layers
            .onset_strength_result(&id)
            .unwrap()
            .output
            .as_ref()
            .unwrap();
        assert_eq!(output.curve.values(), expected.values());
        assert!(
            Arc::ptr_eq(&output.curve, &expected),
            "recomputed the completed SuperFlux curve"
        );
        assert_eq!(
            output.audio_input.as_ref().unwrap().binding,
            v.layers.binding(id)
        );
        assert_eq!(v.layers.onset_strength_result(&id).unwrap().run, 1);
    });
}

#[gpui_kit::test]
fn completed_beat_reuse_matches_a_fresh_model_result(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            let source = source();

            v.sources.set_original(0, source);
            v.select_layer(LayerId::Beats, w, cx);
            v.analyze_beats(w, cx);
        })
    });
    cx.run_until_parked();
    let fresh = view.read_with(cx, |v, _| {
        v.layers
            .analysis_result(&LayerId::Beats)
            .unwrap()
            .output
            .clone()
            .unwrap()
    });
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            // Move an unanalyzed consumer away and back so its binding revision differs.
            let harmonic = v
                .add_child_layer(LayerKind::Harmonic, LayerId::Audio, w, cx)
                .unwrap();
            for parent in [harmonic, LayerId::Audio] {
                v.layers
                    .move_subtree(
                        LayerId::Downbeats,
                        crate::layers::Placement {
                            parent: Some(parent),
                            before: None,
                        },
                    )
                    .unwrap();
            }
            v.select_layer(LayerId::Downbeats, w, cx);
            v.analyze_beats(w, cx);
        })
    });
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        let reused = v
            .layers
            .analysis_result(&LayerId::Downbeats)
            .unwrap()
            .output
            .as_ref()
            .unwrap();
        assert_eq!(reused.beats, fresh.beats);
        assert_eq!(reused.downbeats, fresh.downbeats);
        assert_eq!(
            reused.grid.as_ref().map(|e| e.grid),
            fresh.grid.as_ref().map(|e| e.grid)
        );
        assert_ne!(
            reused.audio_input.as_ref().unwrap().binding,
            fresh.audio_input.as_ref().unwrap().binding
        );
    });
}

fn seed(v: &mut crate::app::workspace::Workspace, source: Arc<WaveformSource>) {
    v.sources.set_original(0, source);
    let input = v.analysis_source(LayerId::Beats).unwrap().provenance();

    let token = v.begin_job(LayerId::Beats).unwrap();
    let mut output = BeatAnalysis::from_events(vec![0.25, 0.75], vec![0.25], 2.0).unwrap();
    output.audio_input = Some(input);
    v.publish_test_beats(LayerId::Beats, &token, Ok(output), 2.0);
    let input = v
        .analysis_source(LayerId::OnsetStrength)
        .unwrap()
        .provenance();

    let token = v.begin_job(LayerId::OnsetStrength).unwrap();
    v.publish_result(
        LayerId::OnsetStrength,
        &token,
        Ok(OnsetAnalysis::strength(
            Some(input),
            Arc::new(onset_detection::dsp::Strength::new(vec![0.1; 40], 0.05, 2.0).unwrap()),
        )),
        |v, id| v.onset_strength_result_mut(&id),
    );
}

#[gpui_kit::test]
fn completed_reuse_keeps_cancellation_local_and_rejects_replaced_input(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    let source = source();
    let id = cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            seed(v, source.clone());
            let id = v
                .add_child_layer(LayerKind::OnsetStrength, LayerId::Audio, w, cx)
                .unwrap();
            v.select_layer(LayerId::Downbeats, w, cx);
            v.analyze_beats(w, cx);
            v.cancel_beat_analysis(w, cx);
            v.select_layer(id, w, cx);
            v.analyze_onsets(w, cx);
            v.cancel_onsets(w, cx);
            id
        })
    });
    cx.run_until_parked();
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            assert!(
                v.layers
                    .analysis_result(&LayerId::Downbeats)
                    .unwrap()
                    .output
                    .is_none()
            );
            assert!(
                v.layers
                    .onset_strength_result(&id)
                    .unwrap()
                    .output
                    .is_none()
            );
            assert_eq!(
                v.layers
                    .analysis_result(&LayerId::Beats)
                    .unwrap()
                    .completed
                    .run,
                1
            );
            assert_eq!(
                v.layers
                    .onset_strength_result(&LayerId::OnsetStrength)
                    .unwrap()
                    .run,
                1
            );
            v.select_layer(LayerId::Downbeats, w, cx);
            v.analyze_beats(w, cx);
            v.select_layer(id, w, cx);
            v.analyze_onsets(w, cx);
            // Replace after capture, before either completed-result hit can publish.
            v.sources.set_original(1, source);
            let captured = v.analysis_source(id).unwrap();
            assert!(v.reusable_beat_analysis(&captured).is_none());
            assert!(v.reusable_onset_curve(&captured).is_none());
        })
    });
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        assert!(
            v.jobs.get(&LayerId::Downbeats).unwrap().token().is_none()
                && v.jobs.get(&id).unwrap().token().is_none()
        );
        assert!(
            v.layers
                .analysis_result(&LayerId::Downbeats)
                .unwrap()
                .output
                .is_none()
                && v.layers
                    .onset_strength_result(&id)
                    .unwrap()
                    .output
                    .is_none()
        );
        assert_eq!(
            (
                v.layers
                    .analysis_result(&LayerId::Downbeats)
                    .unwrap()
                    .completed
                    .run,
                v.layers.onset_strength_result(&id).unwrap().run
            ),
            (0, 0)
        );
    });
}

#[gpui_kit::test]
fn completed_reuse_still_validates_pcm(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    let id = cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            let source = source();
            seed(v, source.clone());
            let id = v
                .add_child_layer(LayerKind::OnsetStrength, LayerId::Audio, w, cx)
                .unwrap();
            std::fs::write(source.audio_path(), b"corrupt PCM").unwrap();
            v.select_layer(LayerId::Downbeats, w, cx);
            v.analyze_beats(w, cx);
            v.select_layer(id, w, cx);
            v.analyze_onsets(w, cx);
            id
        })
    });
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        assert!(
            v.layers
                .analysis_result(&LayerId::Downbeats)
                .unwrap()
                .output
                .is_none()
                && v.layers
                    .onset_strength_result(&id)
                    .unwrap()
                    .output
                    .is_none()
        );
        assert_eq!(
            (
                v.layers
                    .analysis_result(&LayerId::Downbeats)
                    .unwrap()
                    .completed
                    .run,
                v.layers.onset_strength_result(&id).unwrap().run
            ),
            (0, 0)
        );
        assert!(
            v.jobs.get(&LayerId::Downbeats).unwrap().message.is_some()
                && v.jobs.get(&id).unwrap().message.is_some()
        );
    });
}

#[gpui_kit::test]
fn completed_sections_share_profiles_and_scores_but_rederive_boundaries(cx: &mut TestAppContext) {
    use crate::processing::section_detection::{
        SectionAnalysis,
        dsp::{Algorithm, Settings},
    };
    for algorithm in Algorithm::ALL {
        let (view, cx, _) = setup(cx);
        let source = source();
        let mut profile = autolight_analysis::section_detection::analyze(
            &source,
            &AtomicBool::new(false),
            &JobProgress::default(),
        )
        .unwrap();
        profile.sonara_boundaries = Some(Vec::new());
        let profile = Arc::new(profile);
        let expected = view.update(cx, |v, cx| {
            v.sources.set_original(0, source.clone());
            let mut output = SectionAnalysis::derive(
                profile.clone(),
                Settings {
                    algorithm,
                    ..Default::default()
                },
                &AtomicBool::new(false),
            )
            .unwrap();
            output.audio_input = Some(v.analysis_source(LayerId::Sections).unwrap().provenance());
            let expected = output.clone();
            output.starts.push(1.0); // Manual edits must remain local to the producer.

            let token = v.begin_job(LayerId::Sections).unwrap();
            v.publish_result(LayerId::Sections, &token, Ok(output), |v, id| {
                v.sections_result_mut(&id)
            });
            cx.notify();
            expected
        });
        let id = cx.update(|w, cx| {
            view.update(cx, |v, cx| {
                let id = v
                    .add_child_layer(LayerKind::Sections, LayerId::Audio, w, cx)
                    .unwrap();
                v.layers.sections_mut(id).unwrap().algorithm = algorithm;
                v.analyze_sections(w, cx);
                id
            })
        });
        cx.run_until_parked();
        view.read_with(cx, |v, _| {
            let output = v
                .layers
                .sections_result(&id)
                .unwrap()
                .output
                .as_ref()
                .expect("reuse must produce sections");
            assert!(
                Arc::ptr_eq(&profile, output.scores.profile()),
                "{algorithm:?} rebuilt the profile"
            );
            assert!(Arc::ptr_eq(&expected.scores, &output.scores));
            assert_eq!(output.starts, expected.starts);
            assert_eq!(
                output.audio_input.as_ref().unwrap().binding,
                v.layers.binding(id)
            );
            assert_eq!(
                v.layers
                    .sections_result(&LayerId::Sections)
                    .unwrap()
                    .output
                    .as_ref()
                    .unwrap()
                    .starts,
                vec![0.0, 1.0]
            );
        });
    }
}

#[gpui_kit::test]
fn completed_sections_require_native_data_and_current_readable_pcm(cx: &mut TestAppContext) {
    use crate::processing::section_detection::{
        SectionAnalysis,
        dsp::{Algorithm, Settings},
    };
    let (view, cx, _) = setup(cx);
    let source = source();
    let original = view.update(cx, |v, _| {
        v.sources.set_original(0, source.clone());
        let input = v.analysis_source(LayerId::Sections).unwrap();
        let profile = autolight_analysis::section_detection::analyze(
            &source,
            &AtomicBool::new(false),
            &JobProgress::default(),
        )
        .unwrap();
        let mut output = SectionAnalysis::derive(
            Arc::new(profile),
            Settings::default(),
            &AtomicBool::new(false),
        )
        .unwrap();
        output.audio_input = Some(input.provenance());

        let token = v.begin_job(LayerId::Sections).unwrap();
        v.publish_result(LayerId::Sections, &token, Ok(output), |v, id| {
            v.sections_result_mut(&id)
        });
        assert!(
            v.reusable_section_analysis(
                &input,
                Settings {
                    algorithm: Algorithm::Sonara,
                    ..Default::default()
                }
            )
            .is_none()
        );
        v.layers
            .sections_result(&LayerId::Sections)
            .unwrap()
            .output
            .clone()
            .unwrap()
    });
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            std::fs::write(source.audio_path(), b"corrupt PCM").unwrap();
            v.select_layer(LayerId::Sections, w, cx);
            v.analyze_sections(w, cx);
        })
    });
    cx.run_until_parked();
    view.update(cx, |v, _| {
        assert_eq!(v.layers.sections_result(&LayerId::Sections).unwrap().run, 1);
        assert!(v.jobs.get(&LayerId::Sections).unwrap().message.is_some());
        assert!(Arc::ptr_eq(
            v.layers
                .sections_result(&LayerId::Sections)
                .unwrap()
                .output
                .as_ref()
                .unwrap(),
            &original
        ));
        v.sources.set_original(1, source.clone());
        let input = v.analysis_source(LayerId::Sections).unwrap();
        assert!(
            v.reusable_section_analysis(&input, Settings::default())
                .is_none()
        );
    });
}
