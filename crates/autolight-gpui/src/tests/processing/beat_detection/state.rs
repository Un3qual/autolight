use autolight_analysis::beat_detection::grid_fit::Estimate;
use autolight_analysis::beat_grid::BeatGrid;
use std::sync::Arc;
use std::sync::atomic::Ordering;
fn estimate() -> super::super::BeatAnalysis {
    super::super::BeatAnalysis {
        audio_input: None,
        beats: vec![],
        downbeats: vec![],
        grid: Ok(Estimate {
            grid: BeatGrid::new(128.0, 0.137, 180.0).unwrap(),
            bar_aligned: true,
            error_ms: 10.0,
        }),
    }
}
#[gpui_kit::test]
fn cancellation_keeps_one_job_until_its_completion_and_rejects_result(
    cx: &mut gpui_kit::TestAppContext,
) {
    let (view, cx, _) = crate::tests::support::setup(cx);
    cx.update(|window, cx| {
        view.update(cx, |v, cx| {
            let id = crate::layers::LayerId::Beats;
            let source = crate::tests::support::readable_source();

            v.sources.set_original(1, source);

            let token = v.begin_job(id).unwrap();
            v.cancel_beat_analysis(window, cx);
            assert!(token.load(Ordering::Relaxed));
            assert!(v.begin_job(id).is_none());
            v.publish_test_beats(id, &token, Ok(estimate()), f64::INFINITY);
            assert!(v.layers.analysis_result(&id).unwrap().estimate.is_none());
            assert!(v.begin_job(id).is_some());
        })
    });
}
#[gpui_kit::test]
fn result_can_be_reviewed_and_manual_edit_or_import_invalidates_it(
    cx: &mut gpui_kit::TestAppContext,
) {
    let (view, cx, _) = crate::tests::support::setup(cx);
    cx.update(|window, cx| {
        view.update(cx, |v, cx| {
            let id = crate::layers::LayerId::Beats;
            let source = crate::tests::support::readable_source();

            v.sources.set_original(1, source);

            let token = v.begin_job(id).unwrap();
            v.publish_test_beats(id, &token, Ok(estimate()), f64::INFINITY);
            assert!(
                (v.layers
                    .analysis_result(&id)
                    .unwrap()
                    .estimate
                    .unwrap()
                    .grid
                    .bpm
                    - 128.0)
                    .abs()
                    < 0.001
            );
            v.cancel_beat_analysis(window, cx);
            assert!(v.layers.analysis_result(&id).unwrap().estimate.is_none());
        })
    });
}
#[gpui_kit::test]
fn old_completion_cannot_stop_newer_work(cx: &mut gpui_kit::TestAppContext) {
    let (view, cx, _) = crate::tests::support::setup(cx);
    cx.update(|_window, cx| {
        view.update(cx, |v, _cx| {
            let id = crate::layers::LayerId::Beats;
            let source = crate::tests::support::readable_source();

            v.sources.set_original(1, source);

            let old = v.begin_job(id).unwrap();
            v.publish_test_beats(id, &old, Err("bad".into()), f64::INFINITY);
            let new = v.begin_job(id).unwrap();
            v.publish_test_beats(id, &old, Ok(estimate()), f64::INFINITY);
            assert!(Arc::ptr_eq(v.job(id).unwrap().token().unwrap(), &new));
            assert!(v.layers.analysis_result(&id).unwrap().estimate.is_none());
        })
    });
}

#[gpui_kit::test]
fn events_survive_grid_invalidation_and_failed_or_cancelled_reruns(
    cx: &mut gpui_kit::TestAppContext,
) {
    let (view, cx, _) = crate::tests::support::setup(cx);
    cx.update(|window, cx| {
        view.update(cx, |v, cx| {
            let id = crate::layers::LayerId::Beats;
            let source = crate::tests::support::readable_source();

            v.sources.set_original(1, source);

            let output =
                super::super::BeatAnalysis::from_events(vec![0.25, 0.75], vec![0.25], 2.0).unwrap();
            assert!(output.grid.is_err()); // Too short for fitting; still useful event suggestions.

            let token = v.begin_job(id).unwrap();
            v.publish_test_beats(id, &token, Ok(output), f64::INFINITY);
            assert_eq!(
                v.layers
                    .analysis_result(&id)
                    .unwrap()
                    .output
                    .as_ref()
                    .unwrap()
                    .beats,
                vec![0.25, 0.75]
            );
            assert_eq!(v.layers.analysis_result(&id).unwrap().completed.run, 1);
            v.cancel_beat_analysis(window, cx);
            assert!(v.layers.analysis_result(&id).unwrap().output.is_some());
            let token = v.begin_job(id).unwrap();
            v.publish_test_beats(id, &token, Err("failed rerun".into()), f64::INFINITY);
            assert!(v.layers.analysis_result(&id).unwrap().output.is_some());
            let token = v.begin_job(id).unwrap();
            v.cancel_beat_analysis(window, cx);
            v.publish_test_beats(
                id,
                &token,
                Ok(super::super::BeatAnalysis::from_events(vec![1.0], vec![], 2.0).unwrap()),
                f64::INFINITY,
            );
            assert_eq!(
                v.layers
                    .analysis_result(&id)
                    .unwrap()
                    .output
                    .as_ref()
                    .unwrap()
                    .beats,
                vec![0.25, 0.75]
            );
            assert_eq!(v.layers.analysis_result(&id).unwrap().completed.run, 1);
            {
                v.cancel_beat_analysis(window, cx);
                v.layers.analysis_result_mut(&id).unwrap().output = None;
            };
            assert!(v.layers.analysis_result(&id).unwrap().output.is_none());
        })
    });
}

#[test]
fn invalid_events_are_rejected_without_sorting_or_clipping_model_output() {
    for beats in [
        vec![f32::NAN],
        vec![-0.1],
        vec![2.1],
        vec![0.5, 0.5],
        vec![1.0, 0.5],
    ] {
        assert!(super::super::BeatAnalysis::from_events(beats, vec![], 2.0).is_err());
    }
}

#[gpui_kit::test]
fn removed_instance_completion_cannot_replace_selected_instance_work(
    cx: &mut gpui_kit::TestAppContext,
) {
    use crate::layers::{LayerId, LayerKind};
    let (view, cx, _) = crate::tests::support::setup(cx);
    cx.update(|window, cx| {
        view.update(cx, |v, cx| {
            let source = crate::tests::support::readable_source();

            v.sources.set_original(1, source);
            let original = LayerId::Beats;
            let old_token = v.begin_job(original).unwrap();
            let duplicate = v
                .add_child_layer(LayerKind::Beats, LayerId::Audio, window, cx)
                .unwrap();
            let new_token = v.begin_job(duplicate).unwrap();
            v.remove_layer(original, window, cx);
            assert!(old_token.load(Ordering::Relaxed));
            assert!(!v.publish_test_beats(original, &old_token, Ok(estimate()), f64::INFINITY));
            assert!(Arc::ptr_eq(
                v.job(duplicate).unwrap().token().unwrap(),
                &new_token
            ));
            assert!(
                v.layers
                    .analysis_result(&duplicate)
                    .unwrap()
                    .output
                    .is_none()
            );
        })
    });
}

#[gpui_kit::test]
fn completion_updates_origin_while_selected_duplicate_keeps_its_running_job(
    cx: &mut gpui_kit::TestAppContext,
) {
    use crate::layers::{LayerId, LayerKind};
    let (view, cx, _) = crate::tests::support::setup(cx);
    cx.update(|window, cx| {
        view.update(cx, |v, cx| {
            let source = crate::tests::support::readable_source();

            v.sources.set_original(1, source);
            let original = LayerId::Beats;
            let old_token = v.begin_job(original).unwrap();
            let duplicate = v
                .add_child_layer(LayerKind::Beats, LayerId::Audio, window, cx)
                .unwrap();
            let new_token = v.begin_job(duplicate).unwrap();
            assert!(v.publish_test_beats(original, &old_token, Ok(estimate()), f64::INFINITY));
            assert!(
                v.layers
                    .analysis_result(&original)
                    .unwrap()
                    .output
                    .is_some()
            );
            assert!(Arc::ptr_eq(
                v.job(duplicate).unwrap().token().unwrap(),
                &new_token
            ));
            assert!(
                v.layers
                    .analysis_result(&duplicate)
                    .unwrap()
                    .output
                    .is_none()
            );
        })
    });
}

#[gpui_kit::test]
fn timing_offset_reapplies_original_events_and_shifts_grid_without_model_work(
    cx: &mut gpui_kit::TestAppContext,
) {
    let (view, cx, _) = crate::tests::support::setup(cx);
    cx.update(|_window, cx| {
        view.update(cx, |v, _cx| {
            let id = crate::layers::LayerId::Beats;
            let source = crate::tests::support::readable_source();

            v.sources.set_original(1, source);

            let mut output = estimate();
            output.beats = vec![0.25, 0.75, 1.75];
            output.downbeats = vec![0.25, 1.75];
            let token = v.begin_job(id).unwrap();
            v.publish_test_beats(id, &token, Ok(output), 2.0);
            v.layers
                .analysis_result_mut(&id)
                .unwrap()
                .set_offset_seconds(0.5, 2.0)
                .unwrap();
            assert_eq!(
                v.layers
                    .analysis_result(&id)
                    .unwrap()
                    .output
                    .as_ref()
                    .unwrap()
                    .beats,
                vec![0.75, 1.25]
            );
            assert_eq!(
                v.layers
                    .analysis_result(&id)
                    .unwrap()
                    .output
                    .as_ref()
                    .unwrap()
                    .downbeats,
                vec![0.75]
            );
            assert!(
                (v.layers
                    .analysis_result(&id)
                    .unwrap()
                    .estimate
                    .unwrap()
                    .grid
                    .first_beat
                    - 0.637)
                    .abs()
                    < 1e-9
            );
            v.layers
                .analysis_result_mut(&id)
                .unwrap()
                .set_offset_seconds(-0.5, 2.0)
                .unwrap();
            assert_eq!(
                v.layers
                    .analysis_result(&id)
                    .unwrap()
                    .output
                    .as_ref()
                    .unwrap()
                    .beats,
                vec![0.25, 1.25]
            );
            assert_eq!(
                v.layers
                    .analysis_result(&id)
                    .unwrap()
                    .output
                    .as_ref()
                    .unwrap()
                    .downbeats,
                vec![1.25]
            );
            v.layers
                .analysis_result_mut(&id)
                .unwrap()
                .set_offset_seconds(0.0, 2.0)
                .unwrap();
            assert_eq!(
                v.layers
                    .analysis_result(&id)
                    .unwrap()
                    .output
                    .as_ref()
                    .unwrap()
                    .beats,
                vec![0.25, 0.75, 1.75]
            );
            assert_eq!(
                v.layers
                    .analysis_result(&id)
                    .unwrap()
                    .output
                    .as_ref()
                    .unwrap()
                    .downbeats,
                vec![0.25, 1.75]
            );
            assert!(v.job(id).unwrap().token().is_none());
        })
    });
}

#[gpui_kit::test]
fn invalid_offset_leaves_completed_output_and_setting_unchanged(cx: &mut gpui_kit::TestAppContext) {
    let (view, cx, _) = crate::tests::support::setup(cx);
    cx.update(|_window, cx| {
        view.update(cx, |v, _cx| {
            let id = crate::layers::LayerId::Beats;
            let source = crate::tests::support::readable_source();

            v.sources.set_original(1, source);

            let token = v.begin_job(id).unwrap();
            v.publish_test_beats(id, &token, Ok(estimate()), f64::INFINITY);
            let original = v
                .layers
                .analysis_result(&id)
                .unwrap()
                .output
                .clone()
                .unwrap();
            assert!(
                v.layers
                    .analysis_result_mut(&id)
                    .unwrap()
                    .set_offset_seconds(f64::NAN, 2.0)
                    .is_err()
            );
            assert_eq!(v.layers.analysis_result(&id).unwrap().offset_seconds, 0.0);
            assert!(Arc::ptr_eq(
                &original,
                v.layers
                    .analysis_result(&id)
                    .unwrap()
                    .output
                    .as_ref()
                    .unwrap()
            ));
        })
    });
}
