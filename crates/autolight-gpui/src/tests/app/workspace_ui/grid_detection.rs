use super::*;
use crate::layers::LayerId;

#[gpui_kit::test]
fn detected_grid_automatically_applies_and_preserves_navigation_cues_audio_and_snap(
    cx: &mut gpui_kit::TestAppContext,
) {
    let (view, cx, _) = setup(cx);
    let token = view.update(cx, |v, cx| {
        v.playback =
            autolight_playback::Playback::offline(v.sources.original_source().cloned().unwrap());
        v.playback.seek(3.0);
        v.playback.set_playing(true);
        v.layers.active_cues_mut().unwrap().add(4.0);
        v.grid_visible = true;
        v.snap_enabled = true;
        cx.notify();
        v.begin_job(v.grid_analysis_layer.unwrap_or(LayerId::Beats))
            .unwrap()
    });
    let before = view.read_with(cx, |v, _| {
        (
            v.layers.active_cues().unwrap().selected().cloned(),
            v.playback.desired().revision,
            v.viewport,
        )
    });
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            v.finish_beat_analysis(
                LayerId::Beats,
                &token,
                Ok(crate::processing::beat_detection::BeatAnalysis {
                    audio_input: None,
                    beats: vec![],
                    downbeats: vec![],
                    grid: Ok(autolight_analysis::beat_detection::grid_fit::Estimate {
                        grid: autolight_analysis::beat_grid::BeatGrid::new(128.0, 0.137, 100.0)
                            .unwrap(),
                        bar_aligned: true,
                        error_ms: 10.0,
                    }),
                }),
                w,
                cx,
            );
            assert_eq!(v.grid.bpm, 128.0);
            assert_eq!(v.grid_editor.bpm.read(cx).value(), "128");
            cx.notify();
        })
    });
    view.read_with(cx, |v, _| {
        assert_eq!(v.grid.bpm, 128.0);
        assert!((v.grid.first_beat - 0.137).abs() < 1e-9);
        assert!(v.grid_visible && v.snap_enabled);
        assert_eq!(
            v.layers.active_cues().unwrap().selected(),
            before.0.as_ref()
        );
        assert_eq!(v.playback.desired().revision, before.1);
        assert_eq!(v.viewport.start_seconds, before.2.start_seconds);
        assert_eq!(v.viewport.pixels_per_second, before.2.pixels_per_second);
    });
}

#[gpui_kit::test]
fn applying_detected_grid_rounds_bpm_and_preserves_beat_one(cx: &mut gpui_kit::TestAppContext) {
    let (view, cx, _) = setup(cx);
    for (detected, rounded) in [
        (71.99757, 72.0),
        (110.60935, 111.0),
        (128.49, 128.0),
        (127.5, 128.0),
    ] {
        cx.update(|w, cx| {
            view.update(cx, |v, cx| {
                let token = v
                    .begin_job(v.grid_analysis_layer.unwrap_or(LayerId::Beats))
                    .unwrap();
                v.finish_beat_analysis(
                    LayerId::Beats,
                    &token,
                    Ok(crate::processing::beat_detection::BeatAnalysis {
                        audio_input: None,
                        beats: vec![],
                        downbeats: vec![],
                        grid: Ok(autolight_analysis::beat_detection::grid_fit::Estimate {
                            grid: autolight_analysis::beat_grid::BeatGrid::new(
                                detected, 2.153, 100.0,
                            )
                            .unwrap(),
                            bar_aligned: true,
                            error_ms: 20.0,
                        }),
                    }),
                    w,
                    cx,
                );
            })
        });
        view.read_with(cx, |v, cx| {
            assert_eq!(v.grid.bpm, rounded, "Detected BPM: {detected}");
            assert_eq!(v.grid.first_beat, 2.153);
            assert_eq!(v.grid_editor.bpm.read(cx).value(), rounded.to_string());
        });
    }
}

#[gpui_kit::test]
fn manual_grid_edit_cancels_pending_detection(cx: &mut gpui_kit::TestAppContext) {
    let (view, cx, _) = setup(cx);
    let token = view.update(cx, |v, _| {
        v.begin_job(v.grid_analysis_layer.unwrap_or(LayerId::Beats))
            .unwrap()
    });
    cx.update(|window, cx| view.update(cx, |v, cx| v.set_grid(130.0, 0.2, window, cx).unwrap()));
    view.update(cx, |v, _| {
        v.publish_test_beats(
            v.grid_analysis_layer.unwrap_or(LayerId::Beats),
            &token,
            Ok(crate::processing::beat_detection::BeatAnalysis {
                audio_input: None,
                beats: vec![],
                downbeats: vec![],
                grid: Ok(autolight_analysis::beat_detection::grid_fit::Estimate {
                    grid: autolight_analysis::beat_grid::BeatGrid::default(),
                    bar_aligned: true,
                    error_ms: 10.0,
                }),
            }),
            f64::INFINITY,
        );
        assert_eq!(v.grid.bpm, 130.0);
        assert!(v.grid_analysis().unwrap().estimate.is_none());
    });
}

#[gpui_kit::test]
fn manual_grid_edit_rejects_pending_results_from_other_beat_layers(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    let (first, second, second_token) = cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            let first = v
                .begin_job(v.grid_analysis_layer.unwrap_or(LayerId::Beats))
                .unwrap();
            let second = v.duplicate_layer(LayerId::Beats, w, cx).unwrap();
            let second_token = v
                .begin_job(v.grid_analysis_layer.unwrap_or(LayerId::Beats))
                .unwrap();
            v.select_layer(LayerId::Energy, w, cx);
            v.set_grid(130.0, 0.2, w, cx).unwrap();
            (first, second, second_token)
        })
    });
    for (id, token) in [(LayerId::Beats, first), (second, second_token)] {
        assert!(token.load(std::sync::atomic::Ordering::Relaxed));
        cx.update(|w, cx| {
            view.update(cx, |v, cx| {
                v.finish_beat_analysis(
                    id,
                    &token,
                    Ok(crate::processing::beat_detection::BeatAnalysis {
                        audio_input: None,
                        beats: vec![],
                        downbeats: vec![],
                        grid: Ok(autolight_analysis::beat_detection::grid_fit::Estimate {
                            grid: autolight_analysis::beat_grid::BeatGrid::new(99.0, 0.1, 100.0)
                                .unwrap(),
                            bar_aligned: true,
                            error_ms: 0.0,
                        }),
                    }),
                    w,
                    cx,
                );
                assert_eq!((v.grid.bpm, v.grid.first_beat), (130.0, 0.2));
                assert_eq!(v.layers.analysis_result(&id).unwrap().completed.run, 0);
            })
        });
    }
}

#[gpui_kit::test]
fn failed_detection_and_unfittable_events_preserve_the_manual_grid(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            v.set_grid(135.0, 0.123, w, cx).unwrap();
            for result in [
                Err("Model failed".into()),
                crate::processing::beat_detection::BeatAnalysis::from_events(
                    vec![0.25, 0.75],
                    vec![0.25],
                    2.0,
                ),
            ] {
                let token = v
                    .begin_job(v.grid_analysis_layer.unwrap_or(LayerId::Beats))
                    .unwrap();
                v.finish_beat_analysis(LayerId::Beats, &token, result, w, cx);
                assert_eq!((v.grid.bpm, v.grid.first_beat), (135.0, 0.123));
                assert!(
                    v.job(v.grid_analysis_layer.unwrap())
                        .unwrap()
                        .message
                        .is_some()
                );
            }
            assert_eq!(
                v.grid_analysis().unwrap().output.as_ref().unwrap().beats,
                vec![0.25, 0.75]
            );
        })
    });
}

#[gpui_kit::test]
fn detected_grid_refreshes_children_once_even_when_grid_was_hidden(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            crate::tests::support::install_grid_energy(v);
            v.grid_visible = false;
            let before = v.perf.borrow().grid_refreshes;
            let token = v
                .begin_job(v.grid_analysis_layer.unwrap_or(LayerId::Beats))
                .unwrap();
            v.finish_beat_analysis(
                LayerId::Beats,
                &token,
                Ok(crate::processing::beat_detection::BeatAnalysis {
                    audio_input: None,
                    beats: vec![],
                    downbeats: vec![],
                    grid: Ok(autolight_analysis::beat_detection::grid_fit::Estimate {
                        grid: autolight_analysis::beat_grid::BeatGrid::new(128.0, 0.137, 20.0)
                            .unwrap(),
                        bar_aligned: true,
                        error_ms: 10.0,
                    }),
                }),
                w,
                cx,
            );
            assert_eq!(v.perf.borrow().grid_refreshes - before, 1);
        })
    });
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        assert!(v.grid_visible);
        let output = v
            .layers
            .energy_result(&LayerId::Energy)
            .unwrap()
            .output
            .as_ref()
            .unwrap();
        let grid = output.energy().unwrap().grid.unwrap();
        assert_eq!(grid.bpm, 128.0);
        assert_eq!(grid.first_beat, 0.137);
    });
}
