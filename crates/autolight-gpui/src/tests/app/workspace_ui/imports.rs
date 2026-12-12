use super::*;
use crate::layers::LayerId;

#[gpui_kit::test]
fn successful_replacement_cannot_keep_an_old_detection(cx: &mut gpui_kit::TestAppContext) {
    let (view, cx, _) = setup(cx);
    view.update(cx, |v, cx| {
        let token = v
            .begin_job(v.grid_analysis_layer.unwrap_or(LayerId::Beats))
            .unwrap();
        let revision = v.import.begin();
        v.finish_import(
            revision,
            Ok(metadata_source("replacement.wav")),
            std::time::Duration::ZERO,
            cx,
        );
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
        );
        assert!(v.grid_analysis().unwrap().estimate.is_none());
    });
}

#[gpui_kit::test]
fn replacement_import_synchronizes_every_beat_offset_and_completed_grid(cx: &mut TestAppContext) {
    use crate::layers::LayerKind;
    use crate::processing::beat_detection::BeatAnalysis;
    use std::{sync::atomic::Ordering, time::Duration};
    let (view, cx, _) = setup(cx);
    cx.update(|window, cx| {
        view.update(cx, |v, cx| {
            v.playback = autolight_playback::Playback::offline(
                v.sources.original_source().cloned().unwrap(),
            );
            let beats_copy = v.duplicate_layer(LayerId::Beats, window, cx).unwrap();
            let downbeats = v.add_layer(LayerKind::Downbeats, window, cx).unwrap();
            let downbeats_copy = v.duplicate_layer(downbeats, window, cx).unwrap();
            let cases = [
                (LayerId::Beats, 1200.0, 0.5, vec![0.5], 0.6),
                (beats_copy, -1200.0, -0.5, vec![0.0], 1.6),
                (downbeats, 125.0, 0.125, vec![0.125, 0.375], 0.225),
                (downbeats_copy, -250.0, -0.25, vec![0.0, 0.25], 1.85),
            ];
            let mut pending = Vec::new();
            for (id, millis, _, _, _) in &cases {
                v.apply_beat_offset_for(*id, *millis, cx);

                v.layers
                    .analysis_result_mut(id)
                    .unwrap()
                    .set_offset_seconds(f64::from(*millis) / 1000.0, 100.0)
                    .unwrap();
                pending.push((*id, v.begin_job(*id).unwrap()));
            }
            v.record_history(cx);
            v.grid_visible = true;
            v.record_history(cx);
            assert!(v.history.can_undo());
            let replacement = || {
                let mut source = metadata_source("half-second.wav");
                std::sync::Arc::get_mut(&mut source).unwrap().frames = 24000;
                source
            };
            let failed = v.import.begin();
            v.finish_import(failed, Err("bad audio".into()), Duration::ZERO, cx);
            let stale = v.import.begin();
            let current = v.import.begin();
            v.finish_import(stale, Ok(replacement()), Duration::ZERO, cx);
            for (id, millis, _, _, _) in &cases {
                assert_eq!(v.layers.offset(*id).unwrap(), *millis);
                assert_eq!(
                    v.layers.analysis_result(id).unwrap().offset_seconds,
                    f64::from(*millis) / 1000.0
                );
            }
            assert!(
                pending
                    .iter()
                    .all(|(_, token)| !token.load(Ordering::Relaxed))
            );
            v.finish_import(current, Ok(replacement()), Duration::ZERO, cx);
            v.record_history(cx);
            assert!(!v.history.can_undo());
            let output = || BeatAnalysis {
                audio_input: None,
                beats: vec![0.0, 0.25, 0.5],
                downbeats: vec![0.0, 0.25, 0.5],
                grid: Ok(autolight_analysis::beat_detection::grid_fit::Estimate {
                    grid: autolight_analysis::beat_grid::BeatGrid::new(120.0, 0.1, 0.5).unwrap(),
                    bar_aligned: true,
                    error_ms: 0.0,
                }),
            };
            for (id, token) in &pending {
                assert!(token.load(Ordering::Relaxed));
                v.finish_beat_analysis(*id, token, Ok(output()), window, cx);
                assert!(v.layers.analysis_result(id).unwrap().output.is_none());
            }
            for (id, _, expected_offset, expected_events, expected_first) in cases {
                let displayed = f64::from(v.layers.offset(id).unwrap()) / 1000.0;
                assert_eq!(displayed, expected_offset);
                assert_eq!(
                    v.layers.analysis_result(&id).unwrap().offset_seconds,
                    displayed
                );
                let token = v.begin_job(id).unwrap();
                v.finish_beat_analysis(id, &token, Ok(output()), window, cx);
                let result = v
                    .layers
                    .analysis_result(&id)
                    .unwrap()
                    .output
                    .as_ref()
                    .unwrap();
                assert_eq!(result.beats, expected_events);
                assert_eq!(result.downbeats, expected_events);
                assert!((v.grid.first_beat - expected_first).abs() < 1e-9);
            }
        });
    });
}

#[gpui_kit::test]
fn replacement_import_offset_extrema_fit_fractional_and_one_frame_audio(cx: &mut TestAppContext) {
    use gpui_kit::component::slider::SliderEvent;
    let (view, cx, _) = setup(cx);
    view.update(cx, |v, _| {
        v.playback =
            autolight_playback::Playback::offline(v.sources.original_source().cloned().unwrap());
    });
    for frames in [24001, 17, 1] {
        let (_dir, source) = crate::tests::support::pcm_fixture(1, frames);
        let duration = source.duration_seconds();
        view.update(cx, |v, cx| {
            let revision = v.import.begin();
            v.finish_import(
                revision,
                Ok(std::sync::Arc::new(source)),
                Default::default(),
                cx,
            );
        });
        cx.run_until_parked();
        let (added, duplicate) = cx.update(|window, cx| {
            view.update(cx, |v, cx| {
                let added = v
                    .add_layer(crate::layers::LayerKind::Downbeats, window, cx)
                    .unwrap();
                let duplicate = v.duplicate_layer(added, window, cx).unwrap();
                (added, duplicate)
            })
        });
        cx.run_until_parked();
        for id in [LayerId::Beats, added, duplicate] {
            cx.update(|window, cx| view.update(cx, |v, cx| v.select_layer(id, window, cx)));
            let (min, max) = view.read_with(cx, |v, cx| {
                let control = v.beat_offset_editor(id).unwrap().state.read(cx);
                (control.min_value(), control.max_value())
            });
            assert!(max > 0.0 && f64::from(max) / 1000.0 <= duration);
            assert_eq!(min, -max);
            // Use the real slider subscription at both exposed edges, including raw
            // values past an edge from positional step rounding.
            for value in [max, min, max + 1.0, min - 1.0] {
                cx.update(|window, cx| {
                    view.update(cx, |v, cx| {
                        v.beat_offset_editor(id).unwrap().state.update(cx, |s, cx| {
                            s.set_value(value, window, cx);
                            cx.emit(SliderEvent::Change(value.into()));
                        });
                    });
                });
                cx.run_until_parked();
                view.read_with(cx, |v, _cx| {
                    let displayed = f64::from(v.layers.offset(id).unwrap()) / 1000.0;

                    assert_eq!(
                        v.layers.analysis_result(&id).unwrap().offset_seconds,
                        displayed
                    );
                    assert!(displayed.abs() <= duration);
                    assert_eq!(
                        v.jobs.get(&id).unwrap().message.as_deref(),
                        Some("Timing offset applied.")
                    );
                });
            }
        }
    }
}

#[gpui_kit::test]
fn clipboard_cue_survives_source_replacement_and_converts_rate(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    view.update(cx, |v, cx| {
        v.layers.active_cues_mut().unwrap().add(20.0);
        let id = v.layers.active_cues().unwrap().selected().unwrap().id;
        v.layers
            .active_cues_mut()
            .unwrap()
            .rename(id, "Break")
            .unwrap();
        v.layers
            .active_cues_mut()
            .unwrap()
            .set_color(crate::annotations::cues::CueColor::Mint);
        v.history_changed(cx);
    });
    cx.simulate_keystrokes("cmd-c");
    view.update(cx, |v, cx| {
        *v.layers.active_cues_mut().unwrap() =
            crate::annotations::cues::CueEditor::new(480000, 48000);
        v.preview_seconds = 3.0;
        v.history_changed(cx);
    });
    cx.simulate_keystrokes("cmd-v");
    view.read_with(cx, |v, _| {
        let cue = v.layers.active_cues().unwrap().selected().unwrap();
        assert_eq!(cue.name, "Break");
        assert_eq!(cue.color, crate::annotations::cues::CueColor::Mint);
        assert_eq!((cue.start_frame, cue.end_frame), (144000, 240000));
    });
    cx.simulate_keystrokes("cmd-z");
    view.read_with(cx, |v, _| {
        assert!(v.layers.active_cues().unwrap().items().is_empty());
    });
}

#[gpui_kit::test]
fn live_output_scope_and_meter_are_next_to_import(cx: &mut TestAppContext) {
    let (_, cx, _) = setup(cx);
    cx.simulate_resize(gpui_kit::size(px(820.0), px(460.0)));
    cx.run_until_parked();
    cx.update(|window, _| {
        let scope = window.find("output-scope").bounds();
        let meter = window.find("output-meter").bounds();
        let rail = window.find("output-meter-rail").bounds();
        let import = window.find("import").bounds();
        assert!(scope.size.width >= px(120.0));
        assert!(meter.size.width >= px(80.0));
        assert!(
            rail.size.height >= px(7.0),
            "meter rail shrank to {:?}",
            rail.size.height
        );
        assert!(rail.size.width >= px(80.0));
        assert!(rail.top() >= meter.top() && rail.bottom() <= meter.bottom());
        assert!(scope.right() <= meter.left());
        assert!(meter.right() <= import.left());
        assert!(import.right() <= px(820.0));
        assert!(scope.bottom() < px(60.0));
        assert!(meter.bottom() < px(60.0));
    });
}

#[gpui_kit::test]
fn only_successful_current_import_resets_grid_and_snap(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    cx.update(|window, cx| {
        view.update(cx, |v, cx| {
            v.set_grid(160.0, 2.0, window, cx).unwrap();
            v.grid_visible = true;
            v.snap_enabled = true;
            let failed = v.import.begin();
            v.finish_import(failed, Err("bad".into()), std::time::Duration::ZERO, cx);
            assert_eq!(v.grid.bpm, 160.0);
            assert!(v.snap_enabled);
            let old = v.import.begin();
            let latest = v.import.begin();
            let generation = v.sources.revision();
            v.finish_import(
                old,
                Ok(metadata_source("old.wav")),
                std::time::Duration::ZERO,
                cx,
            );
            assert!(v.import.loading);
            assert_eq!(v.sources.revision(), generation);
            assert!(v.snap_enabled);
            assert_eq!(v.grid.first_beat, 2.0);
            v.finish_import(
                latest,
                Ok(metadata_source("new.wav")),
                std::time::Duration::ZERO,
                cx,
            );
            assert!(!v.import.loading);
            assert_eq!(v.sources.revision(), generation + 1);
            assert_eq!(
                v.sources.original_source().unwrap().path,
                std::path::Path::new("new.wav")
            );
            assert_eq!(v.grid.bpm, 120.0);
            assert_eq!(v.grid.first_beat, 0.0);
            assert!(!v.grid_visible);
            assert!(!v.snap_enabled);
            v.tap_grid_at(11.0, window, cx);
            assert_eq!(v.grid.bpm, 120.0);
        })
    });
}

#[gpui_kit::test]
fn failed_or_stale_import_keeps_cues_successful_import_resets_history(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    view.update(cx, |v, cx| {
        v.layers.active_cues_mut().unwrap().add(10.0);
        let failed = v.import.begin();
        v.finish_import(failed, Err("Bad WAV".into()), std::time::Duration::ZERO, cx);
        assert_eq!(v.layers.active_cues().unwrap().items().len(), 1);
        let stale = v.import.begin();
        let current = v.import.begin();
        v.finish_import(
            stale,
            Ok(metadata_source("stale.wav")),
            std::time::Duration::ZERO,
            cx,
        );
        assert_eq!(v.layers.active_cues().unwrap().items().len(), 1);
        v.finish_import(
            current,
            Ok(metadata_source("new.wav")),
            std::time::Duration::ZERO,
            cx,
        );
        assert!(v.layers.active_cues().unwrap().items().is_empty());
        assert!(!v.history.can_undo());
        assert!(!v.history.can_redo());
    });
}

#[gpui_kit::test]
fn replacing_audio_warns_and_cancel_preserves_cues(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    view.update(cx, |v, _| {
        v.layers.active_cues_mut().unwrap().add(10.0);
    });
    cx.update(|window, cx| {
        view.update(cx, |v, cx| v.choose_audio(&super::ImportAudio, window, cx));
    });
    cx.simulate_prompt_answer("Cancel");
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        assert_eq!(v.layers.active_cues().unwrap().items().len(), 1);
        assert_eq!(v.import.revision, 0);
        assert!(!v.import.loading);
    });
}

#[gpui_kit::test]
fn import_replacement_preserves_audio_on_failure_and_stops_on_success(cx: &mut TestAppContext) {
    let (view, cx, bounds) = setup(cx);
    view.update(cx, |v, _| {
        v.playback =
            autolight_playback::Playback::offline(v.sources.original_source().cloned().unwrap());
        v.playback.set_playing(true);
    });
    let at = point(bounds.center().x, bounds.origin.y + px(12.0));
    cx.simulate_mouse_down(at, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_up(at, MouseButton::Left, Modifiers::default());
    view.update(cx, |v, cx| {
        let desired = v.playback.desired();
        assert!(desired.playing);
        assert!((desired.seconds - 50.0).abs() < 0.01);
        let failed = v.import.begin();
        v.finish_import(
            failed,
            Err("Unreadable WAV".into()),
            std::time::Duration::ZERO,
            cx,
        );
        assert_eq!(v.playback.desired().revision, desired.revision);
        assert!(v.playback.desired().playing);
        let old = v.import.begin();
        let latest = v.import.begin();
        v.finish_import(
            old,
            Ok(metadata_source("stale.wav")),
            std::time::Duration::ZERO,
            cx,
        );
        assert_eq!(v.playback.desired().revision, desired.revision);
        v.finish_import(
            latest,
            Ok(metadata_source("new.wav")),
            std::time::Duration::ZERO,
            cx,
        );
        assert!(!v.playback.desired().playing);
        assert_eq!(v.playback.desired().seconds, 0.0);
        assert_eq!(v.preview_seconds, 0.0);
        let stale = autolight_playback::Snapshot {
            source_revision: desired.source_revision,
            seconds: 60.0,
            playing: true,
            ..Default::default()
        };
        v.accept_audio(stale);
        assert_eq!(v.preview_seconds, 0.0);
    });
}

#[gpui_kit::test]
fn import_error_keeps_chrome_and_transport_in_place(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    let top = view.read_with(cx, |v, _| v.timeline_bounds.origin.y);
    let before = cx.update(|window, _| window.find("import").bounds());
    view.update(cx, |view, cx| {
        view.import.error = Some("Cannot read WAV".into());
        cx.notify();
    });
    cx.update(|window, cx| {
        window.draw(cx).clear(cx);
        assert_eq!(window.find("import").bounds(), before);
        assert!(window.find("import").visible());
        assert!(window.find("play").visible());
    });
    assert_eq!(view.read_with(cx, |v, _| v.timeline_bounds.origin.y), top);
}

#[gpui_kit::test]
fn hpss_ui_failed_import_retains_provider_and_success_rejects_old_completion(
    cx: &mut TestAppContext,
) {
    use crate::layers::LayerKind;
    use crate::processing::hpss::Component;
    use crate::processing::hpss::Settings;
    use crate::processing::hpss::separate;
    use crate::processing::inputs::audio::AudioInput;
    use std::sync::{Arc, atomic::AtomicBool};
    let (view, cx, _) = setup(cx);
    let (_dir, source) = crate::tests::support::pcm_fixture(1, 8193);
    let source = Arc::new(source);
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            v.sources.set_original(1, source.clone());
            v.playback = autolight_playback::Playback::offline(source.clone());
            let id = v.add_layer(LayerKind::Percussive, w, cx).unwrap();
            let root = v.analysis_source(id).unwrap();
            let token = v.begin_job(id).unwrap();
            let output = separate(
                &source,
                Component::Percussive,
                Settings::default(),
                &AtomicBool::new(false),
                |_| {},
            )
            .unwrap();
            v.finish_hpss(
                id,
                &root,
                &token,
                Settings::default(),
                Ok(output.clone()),
                cx,
            );
            let old = v.resolve_source(AudioInput::Layer(id)).unwrap();
            v.playback.seek(0.1);
            v.listen_to(AudioInput::Layer(id), cx);
            let revision = v.import.begin();
            v.finish_import(revision, Err("bad format".into()), Default::default(), cx);
            assert!(v.source_is_current(&old));
            assert_eq!(v.audition, AudioInput::Layer(id));
            let token = v.begin_job(id).unwrap();
            v.finish_hpss(
                id,
                &root,
                &token,
                Settings::default(),
                Ok(output.clone()),
                cx,
            );
            assert!(!v.source_is_current(&old));
            assert_eq!(v.playback.desired().seconds, 0.1);
            let token = v.begin_job(id).unwrap();
            let revision = v.import.begin();
            v.finish_import(revision, Ok(source), Default::default(), cx);
            v.finish_hpss(id, &root, &token, Settings::default(), Ok(output), cx);
            assert!(v.resolve_source(AudioInput::Layer(id)).is_err());
            assert!(
                v.layers
                    .hpss_result(&id)
                    .unwrap()
                    .completed
                    .output
                    .is_none()
            );
            assert_eq!(v.audition, AudioInput::Original);
        })
    });
}
