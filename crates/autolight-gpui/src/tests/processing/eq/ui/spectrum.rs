use super::*;

#[gpui_kit::test]
fn eq_ui_spectrum_preferences_are_independent_and_undo_without_audio_rendering(
    cx: &mut TestAppContext,
) {
    use crate::processing::eq::spectrum::Resolution;
    use crate::timeline::spectrogram::WindowFunction;
    let (view, cx, _) = setup(cx);
    let (_dir, id) = add(&view, cx);
    let other = cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            v.add_child_layer(LayerKind::FrequencyFilter, LayerId::Audio, w, cx)
                .unwrap()
        })
    });
    cx.run_until_parked();
    let (generation, playback_revision) = cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            v.select_layer(id, w, cx);
            v.playback = autolight_playback::Playback::offline(
                v.sources.original_source().cloned().unwrap(),
            );
            v.listen_to(AudioInput::Layer(id), cx);
            v.record_history(cx);
            (
                v.jobs.get(&id).unwrap().queue().generation,
                v.playback.desired().revision,
            )
        })
    });
    cx.update(|w, cx| {
        w.render_frame(cx);
        w.click("eq-spectrum-settings", cx);
    });
    cx.run_until_parked();
    cx.update(|w, cx| w.click("eq-spectrum-resolution-16384", cx));
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        assert_eq!(
            v.layers.appearance(id).unwrap().spectrum.resolution,
            Resolution::Detailed
        );
        assert_eq!(
            v.layers.appearance(other).unwrap().spectrum.resolution,
            Resolution::Fast
        );
        assert_eq!(v.jobs.get(&id).unwrap().queue().generation, generation);
        assert_eq!(v.playback.desired().revision, playback_revision);
    });
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            v.undo_cue(&UndoCue, w, cx);
            assert_eq!(
                v.layers.appearance(id).unwrap().spectrum.resolution,
                Resolution::Fast
            );
            v.redo_cue(&RedoCue, w, cx);
            assert_eq!(
                v.layers.appearance(id).unwrap().spectrum.resolution,
                Resolution::Detailed
            );
            assert_eq!(v.playback.desired().revision, playback_revision);
        })
    });
    for window in [
        WindowFunction::Hamming,
        WindowFunction::Blackman,
        WindowFunction::Rectangular,
    ] {
        if !view.read_with(cx, |v, _| v.filter_editor(id).unwrap().spectrum.open) {
            cx.update(|w, cx| {
                w.render_frame(cx);
                w.click("eq-spectrum-settings", cx);
            });
            cx.run_until_parked();
        }
        cx.update(|w, cx| {
            w.render_frame(cx);
            w.click(format!("eq-spectrum-window-{window:?}"), cx);
        });
        cx.run_until_parked();
        view.read_with(cx, |v, _| {
            assert_eq!(v.layers.appearance(id).unwrap().spectrum.window, window);
            assert_eq!(
                v.layers.appearance(other).unwrap().spectrum.window,
                WindowFunction::Hann
            );
            assert_eq!(v.jobs.get(&id).unwrap().queue().generation, generation);
            assert_eq!(v.playback.desired().revision, playback_revision);
        });
    }
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            v.undo_cue(&UndoCue, w, cx);
            assert_eq!(
                v.layers.appearance(id).unwrap().spectrum.window,
                WindowFunction::Blackman
            );
            v.redo_cue(&RedoCue, w, cx);
            assert_eq!(
                v.layers.appearance(id).unwrap().spectrum.window,
                WindowFunction::Rectangular
            );
        })
    });
    let copy = cx.update(|w, cx| view.update(cx, |v, cx| v.duplicate_layer(id, w, cx).unwrap()));
    cx.run_until_parked();
    view.read_with(cx, |v, cx| {
        assert_eq!(
            v.layers.appearance(copy).unwrap().spectrum.resolution,
            Resolution::Detailed
        );
        assert_eq!(
            v.layers.appearance(copy).unwrap().spectrum.window,
            WindowFunction::Rectangular
        );
        assert_eq!(
            v.filter_editor(copy).unwrap().spectrum.parameters["attack"].value(cx),
            v.layers.appearance(copy).unwrap().spectrum.attack_ms as f32
        );
    });
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            let mut appearance = *v.layers.appearance(id).unwrap();
            appearance.spectrum.attack_ms = 125;
            v.set_audio_appearance(id, appearance, w, cx);
            let copy = v.duplicate_layer(id, w, cx).unwrap();
            assert_eq!(
                v.filter_editor(copy).unwrap().spectrum.parameters["attack"].value(cx),
                125.0
            );
        })
    });
}
#[gpui_kit::test]
fn eq_ui_spectrum_presets_preserve_window_and_undo_as_one_change(cx: &mut TestAppContext) {
    use crate::timeline::spectrogram::WindowFunction;
    let (view, cx, _) = setup(cx);
    let (_dir, id) = add(&view, cx);
    cx.update(|w, cx| {
        w.render_frame(cx);
        w.click("eq-spectrum-settings", cx);
    });
    cx.run_until_parked();
    cx.update(|w, cx| w.click("eq-spectrum-window-Hamming", cx));
    cx.run_until_parked();
    let (before, generation) = view.read_with(cx, |v, _| {
        (
            v.layers.appearance(id).unwrap().spectrum,
            v.jobs.get(&id).unwrap().queue().generation,
        )
    });
    cx.update(|w, cx| w.click("eq-spectrum-preset-Responsive", cx));
    cx.run_until_parked();
    view.read_with(cx, |v, cx| {
        let s = v.layers.appearance(id).unwrap().spectrum;
        assert_eq!(s.resolution.samples(), 2048);
        assert_eq!(s.window, WindowFunction::Hamming);
        assert_eq!(
            v.filter_editor(id).unwrap().spectrum.parameters["attack"].value(cx),
            f32::from(s.attack_ms)
        );
        assert_eq!(v.jobs.get(&id).unwrap().queue().generation, generation);
    });
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            v.undo_cue(&UndoCue, w, cx);
            assert_eq!(v.layers.appearance(id).unwrap().spectrum, before);
            v.redo_cue(&RedoCue, w, cx);
            assert_eq!(
                v.layers
                    .appearance(id)
                    .unwrap()
                    .spectrum
                    .resolution
                    .samples(),
                2048
            );
        })
    });
}

#[gpui_kit::test]
fn eq_ui_spectrum_exact_entry_displays_canonical_units(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    let (_dir, id) = add(&view, cx);
    cx.update(|w, cx| {
        w.render_frame(cx);
        w.click("eq-spectrum-settings", cx);
    });
    cx.run_until_parked();
    cx.update(|w, cx| w.double_click("eq-spectrum-attack-value", cx));
    cx.simulate_keystrokes("cmd-a");
    cx.simulate_input("20.4");
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    view.read_with(cx, |v, cx| {
        let s = v.layers.appearance(id).unwrap().spectrum;
        assert_eq!(s.attack_ms, 20);
        assert_eq!(
            v.filter_editor(id).unwrap().spectrum.parameters["attack"].value(cx),
            f32::from(s.attack_ms)
        );
    });
}

#[gpui_kit::test]
fn eq_ui_overlay_toggles_are_display_only_and_undoable(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    let (_dir, id) = add(&view, cx);
    let (generation, revision, listening) = view.read_with(cx, |v, _| {
        (
            v.jobs.get(&id).unwrap().queue().generation,
            v.playback.desired().revision,
            v.audition_layer,
        )
    });
    cx.update(|w, cx| {
        w.render_frame(cx);
        w.click("eq-spectrum-Input", cx);
    });
    cx.run_until_parked();
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            assert!(!v.layers.appearance(id).unwrap().spectrum.show_pre);
            assert!(v.layers.appearance(id).unwrap().spectrum.show_post);
            assert_eq!(v.jobs.get(&id).unwrap().queue().generation, generation);
            assert_eq!(v.playback.desired().revision, revision);
            assert_eq!(v.audition_layer, listening);
            v.undo_cue(&UndoCue, w, cx);
            assert!(v.layers.appearance(id).unwrap().spectrum.show_pre);
            v.redo_cue(&RedoCue, w, cx);
            assert!(!v.layers.appearance(id).unwrap().spectrum.show_pre);
        })
    });
}

#[gpui_kit::test]
fn eq_ui_inspection_is_temporary_and_range_tilt_are_undoable(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    let (_dir, id) = add(&view, cx);
    let generation = view.read_with(cx, |v, _| v.jobs.get(&id).unwrap().queue().generation);
    cx.update(|w, cx| {
        w.render_frame(cx);
        w.click("eq-spectrum-freeze", cx);
    });
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        assert!(v.filter_editor(id).unwrap().inspection.borrow().frozen)
    });
    cx.update(|w, cx| {
        w.click("eq-spectrum-hold", cx);
        w.click("eq-spectrum-settings", cx);
    });
    cx.run_until_parked();
    cx.update(|w, cx| w.click("eq-spectrum-range-120", cx));
    cx.run_until_parked();
    cx.update(|w, cx| w.click("eq-spectrum-tilt-6", cx));
    cx.run_until_parked();
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            assert_eq!(v.layers.appearance(id).unwrap().spectrum.range_db, 120);
            assert_eq!(v.layers.appearance(id).unwrap().spectrum.tilt_half_db, 6);
            assert_eq!(v.jobs.get(&id).unwrap().queue().generation, generation);
            assert!(v.filter_editor(id).unwrap().inspection.borrow().frozen);
            v.undo_cue(&UndoCue, w, cx);
            assert_eq!(v.layers.appearance(id).unwrap().spectrum.tilt_half_db, 0);
            v.undo_cue(&UndoCue, w, cx);
            assert_eq!(v.layers.appearance(id).unwrap().spectrum.range_db, 90);
        })
    });
}

#[gpui_kit::test]
fn eq_ui_new_windows_are_selectable_and_undoable(cx: &mut TestAppContext) {
    use crate::timeline::spectrogram::WindowFunction;
    let (view, cx, _) = setup(cx);
    let (_dir, id) = add(&view, cx);
    for window in [WindowFunction::BlackmanHarris, WindowFunction::FlatTop] {
        cx.update(|w, cx| {
            w.render_frame(cx);
            if !view.read(cx).filter_editor(id).unwrap().spectrum.open {
                w.click("eq-spectrum-settings", cx);
            }
        });
        cx.run_until_parked();
        cx.update(|w, cx| w.click(format!("eq-spectrum-window-{window:?}"), cx));
        cx.run_until_parked();
        view.read_with(cx, |v, _| {
            assert_eq!(v.layers.appearance(id).unwrap().spectrum.window, window)
        });
        cx.update(|w, cx| {
            view.update(cx, |v, cx| {
                v.undo_cue(&UndoCue, w, cx);
                assert_eq!(
                    v.layers.appearance(id).unwrap().spectrum.window,
                    WindowFunction::Hann
                );
            })
        });
        cx.run_until_parked();
    }
}

#[gpui_kit::test]
fn eq_ui_unlistened_spectrum_uses_its_parent_instead_of_heard_audio(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    let (_dir, id) = add(&view, cx);
    let heard = cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            let heard = v
                .add_child_layer(LayerKind::Harmonic, LayerId::Audio, w, cx)
                .unwrap();
            v.select_layer(heard, w, cx);
            v.separate_audio(w, cx);
            heard
        })
    });
    cx.run_until_parked();
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            v.playback = autolight_playback::Playback::offline(
                v.sources.original_source().cloned().unwrap(),
            );
            v.listen_to(AudioInput::Layer(heard), cx);
            v.playback.seek(0.75);
            v.playback.set_playing(true);
            v.select_layer(id, w, cx);
            v.sync_eq_spectrum_source(cx);
        })
    });
    cx.run_until_parked();
    view.read_with(cx, |v, cx| {
        let (pre, post) = v.eq_spectrum_pair(id, cx);
        assert!(
            pre.is_some() && post.is_some(),
            "EQ must show its own input/output pair while another branch is heard"
        );
        assert_eq!(v.audition, AudioInput::Layer(heard));
        assert!(!v.playback.desired().eq_active());
    });
}

#[gpui_kit::test]
fn eq_ui_unlistened_spectrum_fades_on_pause(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    let (_dir, id) = add(&view, cx);
    cx.update(|_, cx| {
        view.update(cx, |v, cx| {
            v.playback = autolight_playback::Playback::offline(
                v.sources.original_source().cloned().unwrap(),
            );
            v.playback.seek(0.75);
            v.playback.set_playing(true);
            v.sync_eq_spectrum_source(cx);
        })
    });
    cx.run_until_parked();
    let before = view.read_with(cx, |v, cx| v.eq_spectrum_pair(id, cx).0.unwrap());
    // Observe a fade publication, rather than assuming real-time worker cadence
    // stays synchronized with the test executor's virtual clock under load.
    let faded = std::rc::Rc::new(std::cell::RefCell::new(None));
    let published = faded.clone();
    let reference = before.clone();
    let _observer = view.update(cx, |_, cx| {
        cx.observe(&cx.entity(), move |v, _, cx| {
            if published.borrow().is_none()
                && let Some(frame) = v.eq_spectrum_pair(id, cx).0
                && frame
                    .bins_dbfs
                    .iter()
                    .zip(&reference.bins_dbfs)
                    .any(|(a, b)| a < b)
            {
                *published.borrow_mut() = Some(frame);
            }
        })
    });
    cx.update(|_, cx| {
        view.update(cx, |v, cx| {
            v.playback.set_playing(false);
            v.sync_eq_spectrum_source(cx);
            assert!(
                v.eq_spectrum_pair(id, cx).0.is_some(),
                "Pause must fade the retained source spectrum instead of clearing it"
            );
        })
    });
    cx.executor().advance_clock(Duration::from_millis(50));
    cx.run_until_parked();
    view.read_with(cx, |_, _| {
        let faded = faded.borrow();
        let faded = faded.as_ref().expect("paused spectrum must publish a fade");
        assert!(
            faded
                .bins_dbfs
                .iter()
                .zip(&before.bins_dbfs)
                .any(|(a, b)| a < b)
        );
        assert!(
            faded
                .bins_dbfs
                .iter()
                .zip(&before.bins_dbfs)
                .all(|(a, b)| a <= b)
        );
    });
}

#[gpui_kit::test]
fn eq_ui_switching_unlistened_eqs_resets_the_processed_spectrum(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    let (_dir, first) = add(&view, cx);
    let second = cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            let second = v
                .add_child_layer(LayerKind::FrequencyFilter, LayerId::Audio, w, cx)
                .unwrap();
            v.request_frequency_filter(
                second,
                Settings {
                    bands: vec![],
                    next_band_id: 1,
                },
                true,
                cx,
            )
            .unwrap();
            v.playback = autolight_playback::Playback::offline(
                v.sources.original_source().cloned().unwrap(),
            );
            v.playback.seek(0.75);
            v.playback.set_playing(true);
            v.select_layer(first, w, cx);
            v.sync_eq_spectrum_source(cx);
            second
        })
    });
    cx.run_until_parked();
    assert!(view.read_with(cx, |v, cx| v.eq_spectrum_pair(first, cx).1.is_some()));
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            v.select_layer(second, w, cx);
            v.sync_eq_spectrum_source(cx);
        })
    });
    cx.executor().advance_clock(Duration::from_millis(20));
    cx.run_until_parked();
    view.read_with(cx, |v, cx| {
        let (pre, post) = v.eq_spectrum_pair(second, cx);
        let (pre, post) = (pre.unwrap(), post.unwrap());
        let error = pre.bins_dbfs.iter().zip(&post.bins_dbfs).map(|(a, b)| (a - b).abs()).fold(0.0, f32::max);
        assert!(error < 0.001, "The identity EQ must show its own processed output, not retain the previous EQ's filtering: {error} dB");
    });
}

#[gpui_kit::test]
fn eq_ui_inflight_spectrum_rejects_audio_source_and_seek_changes(cx: &mut TestAppContext) {
    use crate::tests::support::Gate;
    use crate::tests::support::Wait;
    for seek in [false, true] {
        let (view, cx, _) = setup(cx);
        let (_dir, eq) = add(&view, cx);
        let gate = Arc::new(Gate::default());
        let next_frame = Arc::new(Gate::default());
        cx.update(|_, cx| {
            view.update(cx, |v, cx| {
                v.playback = autolight_playback::Playback::offline(
                    v.sources.original_source().cloned().unwrap(),
                );
                v.playback.seek(0.75);
                v.playback.set_playing(true);
                v.eq_spectrum_source.gate = Some(Box::pin(Wait(gate.clone())));
                v.sync_eq_spectrum_source(cx);
            })
        });
        cx.run_until_parked();
        view.read_with(cx, |v, cx| {
            assert!(v.eq_spectrum_source.gate.is_none());
            assert!(v.eq_spectrum_pair(eq, cx).0.is_none());
        });
        cx.update(|w, cx| {
            view.update(cx, |v, cx| {
                if seek {
                    v.playback.seek(0.25);
                } else {
                    v.sources
                        .set_original(2, v.sources.original_source().cloned().unwrap());
                }
                v.eq_spectrum_source.gate = Some(Box::pin(Wait(next_frame.clone())));
                v.sync_eq_spectrum_source(cx);
            });
            w.render_frame(cx);
        });
        gate.release();
        cx.run_until_parked();
        view.read_with(cx, |v, cx| {
            let (pre, post) = v.eq_spectrum_pair(eq, cx);
            assert!(
                pre.is_none() && post.is_none(),
                "An old audio/seek frame must stay hidden: seek={seek}"
            );
        });
        next_frame.release();
    }
}
