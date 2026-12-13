use super::dsp::{Algorithm, Profile, Settings};
use super::*;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::Instant;

#[test]
fn selection_edits_reuse_scores_and_score_or_profile_edits_replace_them() {
    let profile = Arc::new(Profile {
        features: (0..120)
            .map(|i| {
                let mut frame = [0.0; dsp::FEATURE_COUNT];
                frame[0] = if i / 20 % 2 == 0 { 2.0 } else { -2.0 };
                frame
            })
            .collect(),
        levels_db: (0..120)
            .map(|i| if i / 20 % 2 == 0 { -20.0 } else { -10.0 })
            .collect(),
        sonara_boundaries: Some(vec![10.0, 30.0, 50.0]),
        duration: 60.0,
        step_seconds: dsp::STEP_SECONDS,
    });
    let cancel = AtomicBool::new(false);
    for algorithm in Algorithm::ALL {
        let settings = Settings {
            algorithm,
            context_seconds: 2.0,
            groups: 2,
            minimum_seconds: 120.0,
            ..Default::default()
        };
        let original = SectionAnalysis::derive(profile.clone(), settings, &cancel).unwrap();
        let selected = original
            .rederive(
                Settings {
                    sensitivity: 100.0,
                    minimum_seconds: 1.0,
                    ..settings
                },
                &cancel,
            )
            .unwrap();
        assert!(Arc::ptr_eq(&original.scores, &selected.scores));
        let expected: Vec<_> = std::iter::once(0.0)
            .chain(
                profile
                    .derive(selected.settings, &cancel)
                    .unwrap()
                    .into_iter()
                    .map(|t| t as f32),
            )
            .collect();
        assert_eq!(selected.starts, expected);
        let changed = selected
            .rederive(
                Settings {
                    algorithm: if algorithm == Algorithm::Sonara {
                        Algorithm::Energy
                    } else {
                        algorithm
                    },
                    context_seconds: 3.0,
                    groups: 3,
                    ..selected.settings
                },
                &cancel,
            )
            .unwrap();
        assert!(!Arc::ptr_eq(&selected.scores, &changed.scores));
        let mut profile = (**selected.scores.profile()).clone();
        profile.levels_db[0] -= 1.0;
        let replaced =
            SectionAnalysis::derive(Arc::new(profile), selected.settings, &cancel).unwrap();
        assert!(!Arc::ptr_eq(&selected.scores, &replaced.scores));
        assert!(
            selected
                .rederive(selected.settings, &AtomicBool::new(true))
                .unwrap_err()
                .contains("cancelled")
        );
    }
}

fn output(duration: f64) -> SectionAnalysis {
    let profile = Arc::new(Profile {
        levels_db: vec![-20.0; (duration / 0.5) as usize],
        sonara_boundaries: None,
        features: vec![[0.0; dsp::FEATURE_COUNT]; (duration / 0.5) as usize],
        duration,
        step_seconds: 0.5,
    });
    let mut output =
        SectionAnalysis::derive(profile, Settings::default(), &AtomicBool::new(false)).unwrap();
    output.starts = vec![0.0, 20.0, 40.0];
    output
}
#[test]
fn boundary_edits_and_merges_keep_the_song_covered_without_gaps() {
    let mut output = output(60.0);
    assert_eq!(output.range(0), Some((0.0, 20.0)));
    assert_eq!(output.range(2), Some((40.0, 60.0)));
    assert!(output.move_boundary(0, 1.0, 48000).is_err());
    for time in [0.0, 40.0, f64::NAN] {
        assert!(output.move_boundary(1, time, 48000).is_err());
        assert_eq!(output.starts, vec![0.0, 20.0, 40.0]);
    }
    output.move_boundary(1, 25.25, 48000).unwrap();
    assert_eq!(output.range(0), Some((0.0, 25.25)));
    assert_eq!(output.range(1), Some((25.25, 40.0)));
    assert!(output.merge_previous(0).is_err());
    output.merge_previous(1).unwrap();
    assert_eq!(output.starts, vec![0.0, 40.0]);
    assert_eq!(output.range(0), Some((0.0, 40.0)));
}
#[test]
fn edge_edits_preserve_the_stored_margin_and_ordered_drag_limits() {
    let mut result = output(80.0);
    result.starts = vec![0.0, 20.0, 40.0, 60.0];
    result.move_boundary(1, 39.999, 48000).unwrap();
    result.move_boundary(3, 40.001, 48000).unwrap();
    let (left, right) = result.boundary_limits(2, 48000).unwrap();
    assert!(left <= right, "inverted drag limits: {left} > {right}");
    for edge in [left, right] {
        result.move_boundary(2, edge, 48000).unwrap();
        assert!(
            result
                .starts
                .windows(2)
                .all(|p| f64::from(p[1]) - f64::from(p[0]) >= 0.001)
        );
    }
}

#[test]
fn inverted_neighbor_corridors_have_no_drag_limits() {
    let mut result = output(60.0);
    result.starts = vec![0.0, 40.0_f32.next_down(), 40.0, 40.0_f32.next_up()];
    let before = result.starts.clone();
    assert_eq!(result.boundary_limits(2, 48000), None);
    assert!(result.move_boundary(2, 40.0, 48000).is_err());
    assert_eq!(result.starts, before);
}

#[test]
fn a_corridor_without_a_storable_time_rejects_edits_atomically() {
    let mut result = output(60.0);
    result.starts = vec![0.0, 40.0, 40.001, 40.002_003];
    let before = result.starts.clone();
    let (left, right) = result.boundary_limits(2, 48000).unwrap();
    assert!(left <= right);
    assert!(result.move_boundary(2, left, 48000).is_err());
    assert_eq!(result.starts, before);
}
#[gpui_kit::test]
fn cancelled_section_work_cannot_publish_or_overwrite_another_job(
    cx: &mut gpui_kit::TestAppContext,
) {
    use crate::{
        layers::LayerId,
        processing::jobs::{Outcome, Output},
        tests::support::{import_tone, setup},
    };
    let (view, cx, _) = setup(cx);
    view.update(cx, |v, _| {
        import_tone(v);
        let id = LayerId::Sections;
        let input = v.analysis_source(id).unwrap();
        let result = || {
            let mut sections = output(60.0);
            sections.audio_input = Some(input.provenance());
            Ok(Output::Sections(sections))
        };
        let old = v.begin_job(id).unwrap();
        v.job_mut(id).unwrap().cancel();
        assert!(v.begin_job(id).is_none());
        let completion = v.check_completion(id, &input, &old).unwrap();
        assert_eq!(
            v.complete_analysis(completion, result()),
            Outcome::Cancelled
        );
        assert!(v.layers.sections_result(&id).unwrap().output.is_none());
        let current = v.begin_job(id).unwrap();
        assert!(v.check_completion(id, &input, &old).is_none());
        let completion = v.check_completion(id, &input, &current).unwrap();
        assert_eq!(
            v.complete_analysis(completion, result()),
            Outcome::Published
        );
        let state = v.layers.sections_result(&id).unwrap();
        assert!(state.output.is_some());
        assert_eq!(state.run, 1);
    });
}

#[test]
fn streaming_cancellation_precedes_file_access_and_import_formats_share_pcm() {
    let source = crate::tests::support::metadata_source("missing.wav");
    assert!(
        analyze(
            &source,
            &AtomicBool::new(true),
            &crate::processing::job_progress::JobProgress::default()
        )
        .unwrap_err()
        .contains("cancelled")
    );
    for file in ["tone.mp3", "tone-aac.m4a", "tone.flac"] {
        let path = autolight_audio::test_support::fixture(file);
        let source = autolight_audio::audio_import::load_audio(
            &path,
            &crate::processing::job_progress::JobProgress::default(),
        )
        .unwrap();
        let profile = analyze(
            &source,
            &AtomicBool::new(false),
            &crate::processing::job_progress::JobProgress::default(),
        )
        .unwrap();
        assert!((profile.duration - source.duration_seconds()).abs() < 1e-6);
        let result = SectionAnalysis::derive(
            Arc::new(profile),
            Settings::default(),
            &AtomicBool::new(false),
        )
        .unwrap();
        assert_eq!(result.starts, vec![0.0]);
        assert_eq!(result.range(0), Some((0.0, source.duration_seconds())));
    }
}

// Manual corpus check: external recordings are intentionally absent from the repository.
#[test]
#[ignore = "requires the downloaded section-comparison corpus"]
fn manual_section_corpus() {
    let manifest =
        std::env::var("AUTOLIGHT_SECTION_MANIFEST").expect("Set AUTOLIGHT_SECTION_MANIFEST");
    let report = std::env::var("AUTOLIGHT_SECTION_REPORT").expect("Set AUTOLIGHT_SECTION_REPORT");
    let manifest: serde_json::Value =
        serde_json::from_slice(&std::fs::read(manifest).unwrap()).unwrap();
    let mut rows = Vec::new();
    for track in manifest["tracks"].as_array().unwrap() {
        let source = autolight_audio::audio_import::load_audio(
            std::path::Path::new(track["path"].as_str().unwrap()),
            &crate::processing::job_progress::JobProgress::default(),
        )
        .unwrap();
        let start = Instant::now();
        let profile = analyze(
            &source,
            &AtomicBool::new(false),
            &crate::processing::job_progress::JobProgress::default(),
        )
        .unwrap();
        let count = profile.features.len();
        let output = SectionAnalysis::derive(
            Arc::new(profile),
            Settings::default(),
            &AtomicBool::new(false),
        )
        .unwrap();
        let elapsed = start.elapsed().as_secs_f64();
        println!(
            "{}: {} sections in {:.3}s ({} feature bins)",
            track["name"],
            output.starts.len(),
            elapsed,
            count
        );
        rows.push(serde_json::json!({"name":track["name"], "split":track["split"], "references":track["references"], "duration":source.duration_seconds(), "boundaries": &output.starts[1..], "seconds": elapsed, "feature_bins":count}));
    }
    std::fs::write(report, serde_json::to_vec_pretty(&rows).unwrap()).unwrap();
}

#[test]
fn completed_sections_keep_one_profile_owner_when_results_are_cloned() {
    let profile = Arc::new(Profile {
        features: vec![[0.0; dsp::FEATURE_COUNT]; 40],
        levels_db: vec![-20.0; 40],
        sonara_boundaries: None,
        duration: 20.0,
        step_seconds: dsp::STEP_SECONDS,
    });
    let result = SectionAnalysis::derive(
        profile.clone(),
        Settings::default(),
        &AtomicBool::new(false),
    )
    .unwrap();
    assert_eq!(
        Arc::strong_count(&profile),
        2,
        "the score bundle should be the only result owner"
    );
    let copy = result.clone();
    assert_eq!(
        Arc::strong_count(&profile),
        2,
        "copying a result should share its score bundle"
    );
    assert_eq!(copy.starts, result.starts);
}

#[test]
#[ignore = "release-only section bundle timing probe"]
fn section_bundle_timing() {
    use crate::tests::support::measure::measure;
    let profile = Arc::new(Profile {
        features: (0..240)
            .map(|i| {
                let mut frame = [0.0; dsp::FEATURE_COUNT];
                frame[i % dsp::FEATURE_COUNT] = if i / 40 % 2 == 0 { 2.0 } else { -2.0 };
                frame
            })
            .collect(),
        levels_db: (0..240)
            .map(|i| if i / 40 % 2 == 0 { -20.0 } else { -10.0 })
            .collect(),
        sonara_boundaries: Some(vec![10.0, 30.0, 60.0, 90.0]),
        duration: 120.0,
        step_seconds: dsp::STEP_SECONDS,
    });
    let cancel = AtomicBool::new(false);
    for algorithm in Algorithm::ALL {
        let settings = Settings {
            algorithm,
            groups: 3,
            context_seconds: 2.0,
            ..Default::default()
        };
        let result = SectionAnalysis::derive(profile.clone(), settings, &cancel).unwrap();
        measure(&format!("section-{algorithm:?}-cold"), 60, || {
            SectionAnalysis::derive(profile.clone(), settings, &cancel).unwrap()
        });
        measure(&format!("section-{algorithm:?}-warm"), 1000, || {
            result.rederive(settings, &cancel).unwrap()
        });
    }
}
