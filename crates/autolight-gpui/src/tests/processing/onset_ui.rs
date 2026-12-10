use crate::{
    layers::LayerId,
    processing::{
        event_detection::AdaptivePeakSettings as Settings, onset_detection::dsp::Strength,
    },
    tests::support::{OnsetFixture as OnsetAnalysis, metadata_source, setup},
};
use gpui_kit::{Modifiers, MouseButton, TestAppContext, point, px, test::TestWindowExt};
use std::sync::Arc;
fn output() -> OnsetAnalysis {
    let mut values = vec![0.0; 2000];
    values[25] = 1.0;
    values[35] = 0.2;
    values[45] = 0.8;
    let curve = Arc::new(Strength::new(values, 0.05, 100.0).unwrap());
    OnsetAnalysis {
        events: crate::tests::support::pick(&curve, Settings::default()),
        curve,
        settings: Settings::default(),
    }
}
#[gpui_kit::test]
fn onset_acceptance_and_real_settings_controls_preserve_audio_cues_and_cached_curve(
    cx: &mut TestAppContext,
) {
    let (view, cx, _) = setup(cx);
    view.update(cx, |v, _| {
        v.sources
            .set_original(0, crate::tests::support::readable_source());
    });
    let beat_token = view.update(cx, |v, cx| {
        v.playback =
            autolight_playback::Playback::offline(v.sources.original_source().cloned().unwrap());
        v.playback.seek(3.0);
        v.playback.set_playing(true);
        v.layers.active_cues_mut().unwrap().add(4.0);
        crate::tests::support::install_event_scene(v, LayerId::Events, output());
        let token = v
            .begin_job(v.grid_analysis_layer.unwrap_or(LayerId::Beats))
            .unwrap();
        cx.notify();
        token
    });
    cx.run_until_parked();
    let before = view.read_with(cx, |v, _| {
        (
            v.playback.desired().revision,
            v.viewport,
            v.layers
                .events_result(&LayerId::Events)
                .unwrap()
                .output
                .as_ref()
                .unwrap()
                .root_curve()
                .1
                .clone(),
        )
    });
    let p = cx.update(|window, cx| {
        let row = window.find("lane-events").bounds();
        point(
            row.left() + px((1.25 * view.read(cx).viewport.pixels_per_second) as f32),
            row.center().y,
        )
    });
    cx.simulate_mouse_down(p, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_up(p, MouseButton::Left, Modifiers::default());
    assert_eq!(
        view.read_with(cx, |v, _| v.selected_event()),
        Some((LayerId::Events, 1.25))
    );
    cx.update(|window, cx| window.click("accept-event", cx));
    cx.run_until_parked();
    cx.update(|window, _| {
        assert!(
            window.find("cue-provenance").bounds().bottom()
                <= window.find("cue-inspector").bounds().bottom()
        );
    });
    let cue = view.read_with(cx, |v, _| {
        v.layers.active_cues().unwrap().selected().unwrap().clone()
    });
    let origin = cue.provenance.as_ref().unwrap();
    assert_eq!(origin.processor.as_ref(), "Curve events");
    assert_eq!(origin.event, "Adaptive peak");
    assert_eq!(
        origin.settings,
        Some(Settings::default().description().into())
    );
    assert!(cue.is_point());
    assert_eq!(cue.start_frame, 125);
    cx.update(|window, cx| view.update(cx, |v, cx| v.select_layer(LayerId::Events, window, cx)));
    cx.update(|_window, cx| {
        view.update(cx, |v, cx| {
            v.set_numeric_value(LayerId::Events, "sensitivity", 0.0, cx);
            v.set_numeric_value(LayerId::Events, "spacing", 1200.0, cx);
        })
    });
    cx.update(|_, cx| {
        view.update(cx, |v, cx| {
            let _ = v.queue_live_update(v.layers.selected, true, cx);
        })
    });
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        assert_eq!(v.layers.events_result(&LayerId::Events).unwrap().run, 2);
        let output = v
            .layers
            .events_result(&LayerId::Events)
            .unwrap()
            .output
            .as_ref()
            .unwrap();
        assert!(Arc::ptr_eq(&before.2, output.root_curve().1));
        assert_eq!(output.events.times(), vec![1.25]);
        assert!(v.layers.event.is_none());
        assert_eq!(v.layers.active_cues().unwrap().items().len(), 2);
        assert_eq!(
            v.layers
                .active_cues()
                .unwrap()
                .items()
                .iter()
                .find(|c| c.id == cue.id)
                .unwrap(),
            &cue
        );
        assert_eq!(v.playback.desired().revision, before.0);
        assert_eq!(v.viewport.start_seconds, before.1.start_seconds);
        assert_eq!(v.viewport.pixels_per_second, before.1.pixels_per_second);
        assert!(Arc::ptr_eq(
            v.job(v.grid_analysis_layer.unwrap())
                .unwrap()
                .token()
                .unwrap(),
            &beat_token
        ));
        assert!(v.event_accepted(LayerId::Events, 1.25));
    });
    cx.update(|window, cx| {
        view.update(cx, |v, cx| {
            v.select_event_at(
                LayerId::Events,
                1.25 * v.viewport.pixels_per_second,
                window,
                cx,
            )
        })
    });
    cx.update(|window, cx| window.click("accept-event", cx));
    assert_eq!(
        view.read_with(cx, |v, _| v.layers.active_cues().unwrap().items().len()),
        2
    );
    cx.simulate_keystrokes("cmd-z");
    assert_eq!(
        view.read_with(cx, |v, _| v.layers.active_cues().unwrap().items().len()),
        2,
        "Undo restores the latest analysis settings first"
    );
    cx.simulate_keystrokes("cmd-z");
    assert_eq!(
        view.read_with(cx, |v, _| v.layers.active_cues().unwrap().items().len()),
        1
    );
}
#[gpui_kit::test]
fn invalid_settings_do_not_replace_output_and_successful_import_rejects_pending_onsets(
    cx: &mut TestAppContext,
) {
    let (view, cx, _) = setup(cx);
    view.update(cx, |v, cx| {
        crate::tests::support::install_event_scene(v, LayerId::Events, output());
        cx.notify();
    });
    cx.update(|window, cx| view.update(cx, |v, cx| v.select_layer(LayerId::Events, window, cx)));
    cx.update(|_window, cx| {
        view.update(cx, |v, cx| {
            v.set_numeric_value(LayerId::Events, "sensitivity", f32::NAN, cx)
        })
    });
    cx.run_until_parked();
    view.read_with(cx, |v, cx| {
        assert_eq!(v.layers.events_result(&LayerId::Events).unwrap().run, 1);
        assert_eq!(
            v.numeric_controls_for(LayerId::Events).unwrap()["sensitivity"].value(cx),
            50.0
        );
        assert!(
            v.numeric_controls_for(LayerId::Events)
                .unwrap()
                .error
                .is_none()
        );
    });
    view.update(cx, |v, cx| {
        let result = v
            .layers
            .events_result(&LayerId::Events)
            .unwrap()
            .output
            .as_ref()
            .unwrap()
            .as_ref()
            .clone();
        let token = v.begin_job(LayerId::Events).unwrap();
        let rev = v.import.begin();
        v.finish_import(
            rev,
            Err("invalid source".into()),
            std::time::Duration::ZERO,
            cx,
        );
        assert!(
            v.layers
                .events_result(&LayerId::Events)
                .unwrap()
                .output
                .is_some()
        );
        let rev = v.import.begin();
        v.finish_import(
            rev,
            Ok(metadata_source("replacement.wav")),
            std::time::Duration::ZERO,
            cx,
        );
        v.publish_result(LayerId::Events, &token, Ok(result), |v, id| {
            v.events_result_mut(&id)
        });
        assert!(
            v.layers
                .events_result(&LayerId::Events)
                .unwrap()
                .output
                .is_none()
        );
        assert!(v.jobs.get(&LayerId::Events).unwrap().token().is_none());
    });
}
#[gpui_kit::test]
fn all_onset_layers_and_controls_fit_the_minimum_window(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    cx.simulate_resize(gpui_kit::size(px(820.0), px(460.0)));
    view.update(cx, |v, cx| {
        crate::tests::support::install_event_scene(v, LayerId::Events, output());
        cx.notify();
    });
    cx.update(|window, cx| view.update(cx, |v, cx| v.select_layer(LayerId::Events, window, cx)));
    cx.run_until_parked();
    cx.update(|window, _| {
        let inspector = window.find("layer-inspector").bounds();
        for id in [
            "layer-audio",
            "layer-beats",
            "layer-downbeats",
            "layer-onset-strength",
            "layer-events",
            "lane-events",
            "lane-onset-strength",
            "lane-audio",
        ] {
            assert!(window.find(id).bounds().bottom() <= inspector.top(), "{id}");
        }
        for id in [
            "adaptive-peaks-sensitivity",
            "adaptive-peaks-spacing",
            "accept-event",
        ] {
            let bounds = window.find(id).bounds();
            assert!(
                bounds.left() >= inspector.left() && bounds.right() <= inspector.right(),
                "{id} {bounds:?}"
            );
            assert!(
                bounds.top() >= inspector.top() && bounds.bottom() <= inspector.bottom(),
                "{id}"
            );
        }
    });
}
#[gpui_kit::test]
fn unrelated_beat_completion_preserves_selected_onset(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    cx.update(|window, cx| {
        view.update(cx, |v, cx| {
            crate::tests::support::install_event_scene(v, LayerId::Events, output());
            // The fixture path is absent: the real background job fails before model loading.
            v.analyze_beats(window, cx);
            v.select_event_at(
                LayerId::Events,
                1.25 * v.viewport.pixels_per_second,
                window,
                cx,
            );
            assert!(v.selected_event().is_some());
        })
    });
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        assert!(
            v.job(v.grid_analysis_layer.unwrap())
                .unwrap()
                .token()
                .is_none()
        );
        assert!(
            v.job(v.grid_analysis_layer.unwrap())
                .unwrap()
                .message
                .is_some()
        );
        assert_eq!(v.selected_event(), Some((LayerId::Events, 1.25)));
    });
}

#[gpui_kit::test]
fn layer_brightness_follows_heard_clock_and_clears_during_seek_pause_and_replacement(
    cx: &mut TestAppContext,
) {
    let (view, cx, _) = setup(cx);
    cx.update(|window, cx| {
        view.update(cx, |v, cx| {
            v.playback = autolight_playback::Playback::offline(
                v.sources.original_source().cloned().unwrap(),
            );
            crate::tests::support::install_event_scene(v, LayerId::Events, output());
            let token = v
                .begin_job(v.grid_analysis_layer.unwrap_or(LayerId::Beats))
                .unwrap();
            v.publish_test_beats(
                v.grid_analysis_layer.unwrap_or(LayerId::Beats),
                &token,
                Ok(
                    crate::processing::beat_detection::BeatAnalysis::from_events(
                        vec![1.25, 1.75, 2.25],
                        vec![1.25],
                        100.0,
                    )
                    .unwrap(),
                ),
                f64::INFINITY,
            );
            v.layers
                .test_record_mut(LayerId::Downbeats)
                .unwrap()
                .computation = v
                .layers
                .record(v.grid_analysis_layer.unwrap())
                .unwrap()
                .computation
                .clone();

            v.layers.active_cues_mut().unwrap().add_point(1.25, None);
            v.playback.set_playing(true);
            let desired = v.playback.desired();
            let mut audio = autolight_playback::Snapshot {
                revision: desired.revision,
                source_revision: desired.source_revision,
                seek_revision: desired.seek_revision,
                seconds: 1.0,
                playing: true,
                error: None,
            };
            v.accept_audio(audio.clone());
            audio.seconds = 1.25;
            v.accept_audio(audio);
            v.preview_seconds = 80.0;
            v.viewport.start_seconds = 50.0;
            for id in [
                LayerId::Beats,
                LayerId::Downbeats,
                LayerId::Annotations,
                LayerId::Events,
                LayerId::OnsetStrength,
            ] {
                assert_eq!(v.layer_brightness(id, cx), 1.0, "{id:?}");
            }
            v.toggle_playback(&super::TogglePlayback, window, cx);
            v.toggle_playback(&super::TogglePlayback, window, cx);
            let resumed = v.playback.desired();
            v.accept_audio(autolight_playback::Snapshot {
                revision: resumed.revision,
                source_revision: resumed.source_revision,
                seek_revision: resumed.seek_revision,
                seconds: 1.26,
                playing: true,
                error: None,
            });
            assert_eq!(v.layer_brightness(LayerId::Events, cx), 0.0);
            v.playback.seek(10.0);
            assert_eq!(v.layer_brightness(LayerId::Events, cx), 0.0);
            assert_eq!(v.layer_brightness(LayerId::OnsetStrength, cx), 0.0);
            let desired = v.playback.desired();
            v.accept_audio(autolight_playback::Snapshot {
                revision: desired.revision,
                source_revision: desired.source_revision,
                seek_revision: desired.seek_revision,
                seconds: 10.02,
                playing: true,
                error: None,
            });
            assert_eq!(v.layer_brightness(LayerId::Annotations, cx), 0.0);
            v.playback.set_playing(false);
            assert_eq!(v.layer_brightness(LayerId::Beats, cx), 0.0);
            let revision = v.import.begin();
            v.finish_import(
                revision,
                Ok(metadata_source("new.wav")),
                std::time::Duration::ZERO,
                cx,
            );
            assert_eq!(v.layer_brightness(LayerId::Events, cx), 0.0);
        })
    });
}
