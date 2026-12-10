use super::*;

#[gpui_kit::test]
fn frequency_filter_ui_audition_replacement_and_stale_child(cx: &mut TestAppContext) {
    use crate::tests::support::Gate;
    use crate::tests::support::Wait;
    let (view, cx, _) = setup(cx);
    let (_dir, id) = add(&view, cx);
    let gate = Arc::new(Gate::default());
    let energy = cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            v.add_child_layer(LayerKind::Energy, id, w, cx).unwrap()
        })
    });
    let (revision, source) = view.update(cx, |v, cx| {
        v.listen_to(AudioInput::Layer(id), cx);
        v.playback.seek(0.25);
        v.playback.set_playing(true);
        let desired = v.playback.desired();
        v.jobs.get_mut(&id).unwrap().gate = Some(Box::pin(Wait(gate.clone())));
        v.request_frequency_filter(id, eq_settings(&[(BandKind::LowPass, 2_000_000)]), true, cx)
            .unwrap();
        (desired.source_revision, desired.source.unwrap())
    });
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        assert_eq!(v.playback.desired().source_revision, revision);
        assert_eq!(v.audition_layer, Some(id));
        assert!(!Arc::ptr_eq(&v.audio_source(id).unwrap().source, &source));
        assert!(v.analysis_source(energy).is_err());
    });
    gate.release();
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        let d = v.playback.desired();
        assert_eq!(d.source_revision, revision);
        assert!((d.seconds - 0.25).abs() < 1e-5);
        assert!(d.playing);
        assert!(v.analysis_source(energy).is_ok());
        assert!(Arc::ptr_eq(&d.source.unwrap(), &source));
    });
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            v.select_layer(energy, w, cx);
            v.analyze_energy(w, cx);
        })
    });
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        assert_eq!(
            v.layers
                .energy_result(&energy)
                .unwrap()
                .output
                .as_ref()
                .unwrap()
                .audio_input
                .as_ref()
                .unwrap()
                .key
                .provider,
            AudioInput::Layer(id)
        )
    });
    let child = cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            v.add_child_layer(LayerKind::FrequencyFilter, id, w, cx)
                .unwrap()
        })
    });
    cx.run_until_parked();
    view.update(cx, |v, cx| {
        v.listen_to(AudioInput::Layer(child), cx);
        v.request_frequency_filter(id, Settings::default(), true, cx)
            .unwrap();
        assert_eq!(v.audition, AudioInput::Layer(child));
    });
    cx.run_until_parked();
}
#[gpui_kit::test]
fn frequency_filter_ui_fast_and_slow_progress(cx: &mut TestAppContext) {
    use crate::tests::support::Gate;
    use crate::tests::support::Wait;
    let (view, cx, _) = setup(cx);
    let (_dir, id) = add(&view, cx);
    cx.executor().advance_clock(Duration::from_millis(160));
    cx.run_until_parked();
    view.read_with(cx, |v, _| assert!(!v.processing_visible(id)));
    let gate = Arc::new(Gate::default());
    view.update(cx, |v, cx| {
        v.jobs.get_mut(&id).unwrap().gate = Some(Box::pin(Wait(gate.clone())));
        v.request_frequency_filter(id, eq_settings(&[(BandKind::LowPass, 250_000)]), true, cx)
            .unwrap();
    });
    cx.run_until_parked();
    cx.executor().advance_clock(Duration::from_millis(140));
    cx.run_until_parked();
    view.read_with(cx, |v, _| assert!(!v.processing_visible(id)));
    cx.executor().advance_clock(Duration::from_millis(20));
    cx.run_until_parked();
    cx.update(|w, cx| {
        view.update(cx, |v, cx| v.select_layer(id, w, cx));
        w.render_frame(cx);
        let overlay = w.find(format!("processing-row-{}", id.key())).bounds();
        assert_eq!(
            overlay.left(),
            w.find(format!("layer-{}", id.key())).bounds().left()
        );
        assert_eq!(
            overlay.right(),
            w.find(format!("lane-{}", id.key())).bounds().right()
        );
        assert!(
            w.find("frequency-filter-progress")
                .label()
                .unwrap()
                .contains("0.0%")
        );
    });
    gate.release();
    cx.run_until_parked();
    view.read_with(cx, |v, _| assert!(!v.processing_visible(id)));
}

#[gpui_kit::test]
fn frequency_filter_ui_nested_hpss_and_frozen_events(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    let (_dir, id) = add(&view, cx);
    let (harmonic, strength) = cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            let h = v.add_child_layer(LayerKind::Harmonic, id, w, cx).unwrap();
            v.select_layer(h, w, cx);
            v.separate_audio(w, cx);
            let s = v
                .add_child_layer(LayerKind::OnsetStrength, id, w, cx)
                .unwrap();
            v.select_layer(s, w, cx);
            v.analyze_onsets(w, cx);
            (h, s)
        })
    });
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        assert_eq!(
            v.audio_source(harmonic)
                .unwrap()
                .applied_input
                .as_ref()
                .unwrap()
                .key
                .provider,
            AudioInput::Layer(id)
        );
        assert_eq!(
            v.layers
                .onset_strength_result(&strength)
                .unwrap()
                .output
                .as_ref()
                .unwrap()
                .audio_input
                .as_ref()
                .unwrap()
                .key
                .provider,
            AudioInput::Layer(id)
        );
    });
    let event = cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            crate::tests::support::install_strength_scene(
                v,
                strength,
                Arc::new(
                    autolight_analysis::signal_curve::SignalCurve::new(
                        vec![0.0, 0.8, 0.0, 0.6, 0.0],
                        0.2,
                        1.0,
                    )
                    .unwrap(),
                ),
            );
            v.add_child_layer(LayerKind::Events, strength, w, cx)
                .unwrap()
        })
    });
    cx.run_until_parked();
    let frozen = cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            v.select_layer(event, w, cx);
            v.select_event_at(event, 0.2 * v.viewport.pixels_per_second, w, cx);
            v.accept_event(w, cx);
            let frozen = v
                .layers
                .active_cues()
                .unwrap()
                .items()
                .last()
                .unwrap()
                .provenance
                .as_ref()
                .unwrap()
                .audio_input
                .clone()
                .unwrap();
            assert_eq!(frozen.key.provider, AudioInput::Layer(id));
            assert_eq!(
                frozen
                    .lineage
                    .last()
                    .unwrap()
                    .filter
                    .as_ref()
                    .unwrap()
                    .settings,
                Settings::default()
            );
            frozen
        })
    });
    view.update(cx, |v, cx| {
        v.request_frequency_filter(id, eq_settings(&[(BandKind::HighPass, 40_000)]), true, cx)
            .unwrap();
        assert_eq!(
            v.layers
                .active_cues()
                .unwrap()
                .items()
                .last()
                .unwrap()
                .provenance
                .as_ref()
                .unwrap()
                .audio_input
                .as_ref(),
            Some(&frozen)
        );
    });
    cx.run_until_parked();
}
#[gpui_kit::test]
fn frequency_filter_ui_failed_update_keeps_audition_and_retry(cx: &mut TestAppContext) {
    use crate::tests::support::Gate;
    use crate::tests::support::Wait;
    let (view, cx, _) = setup(cx);
    let (_dir, id) = add(&view, cx);
    let gate = Arc::new(Gate::default());
    let revision = view.update(cx, |v, cx| {
        v.listen_to(AudioInput::Layer(id), cx);
        let revision = v.playback.desired().source_revision;
        v.jobs.get_mut(&id).unwrap().gate = Some(Box::pin(Wait(gate.clone())));
        v.request_frequency_filter(id, eq_settings(&[(BandKind::HighPass, 40_000)]), true, cx)
            .unwrap();
        revision
    });
    cx.run_until_parked();
    view.update(cx, |v, cx| {
        v.fail_queued_audio(id, "Cannot read filter input", cx);
        assert_eq!(v.playback.desired().source_revision, revision);
        assert_eq!(v.audition_layer, Some(id));
        assert!(!v.filter_output_is_current(id));
    });
    gate.release();
    cx.run_until_parked();
    cx.update(|w, cx| {
        view.update(cx, |v, cx| v.select_layer(id, w, cx));
        w.render_frame(cx);
        w.click("frequency-filter-retry", cx);
    });
    cx.run_until_parked();
    view.read_with(cx, |v, _| assert!(v.filter_output_is_current(id)));
}
#[gpui_kit::test]
fn eq_ui_own_edit_and_publication_keep_live_stream(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    let (_dir, id) = add(&view, cx);
    let (before, source) = view.update(cx, |v, cx| {
        let original = v.sources.original_source().unwrap().clone();
        v.playback = autolight_playback::Playback::offline(original.clone());
        v.listen_to(AudioInput::Layer(id), cx);
        v.playback.seek(0.25);
        v.playback.set_playing(true);
        let before = v.playback.desired();
        assert!(Arc::ptr_eq(before.source.as_ref().unwrap(), &original));
        let mut settings = crate::processing::eq::settings::EqSettings::default();
        settings.bands[0].frequency_millihz = 80000;
        v.request_frequency_filter(id, settings.clone(), false, cx)
            .unwrap();
        assert_eq!(v.playback.desired().revision, before.revision);
        v.request_frequency_filter(id, settings, true, cx).unwrap();
        (before.revision, original)
    });
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        assert_eq!(v.playback.desired().revision, before);
        assert!(Arc::ptr_eq(
            v.playback.desired().source.as_ref().unwrap(),
            &source
        ));
        assert!(v.live_eq.is_some());
    });
}

#[gpui_kit::test]
fn eq_ui_other_and_descendant_listening(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    let (_dir, id) = add(&view, cx);
    let (other, harmonic) = cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            let other = v
                .add_child_layer(LayerKind::FrequencyFilter, LayerId::Audio, w, cx)
                .unwrap();
            let harmonic = v.add_child_layer(LayerKind::Harmonic, id, w, cx).unwrap();
            v.select_layer(harmonic, w, cx);
            v.separate_audio(w, cx);
            (other, harmonic)
        })
    });
    cx.run_until_parked();
    for (index, heard) in [
        AudioInput::Original,
        AudioInput::Layer(other),
        AudioInput::Layer(harmonic),
    ]
    .into_iter()
    .enumerate()
    {
        if heard == AudioInput::Layer(harmonic) {
            cx.update(|w, cx| {
                view.update(cx, |v, cx| {
                    v.select_layer(harmonic, w, cx);
                    v.separate_audio(w, cx);
                })
            });
            cx.run_until_parked();
        }
        view.update(cx, |v, cx| {
            v.listen_to(heard, cx);
            v.playback.seek(0.25);
            let before = v.playback.desired();
            let mut settings = (*v.layers.eq(id).unwrap()).clone();
            settings.bands[0].frequency_millihz = 60000 + index as u64 * 10000;
            v.request_frequency_filter(id, settings.clone(), false, cx)
                .unwrap();
            assert_eq!(v.audition, heard);
            assert_eq!(v.playback.desired().revision, before.revision);
            if heard == AudioInput::Layer(harmonic) {
                assert!(v.resolve_source(heard).is_err());
                assert!(v.audio_source(harmonic).is_some());
                assert!(Arc::ptr_eq(
                    v.playback.desired().source.as_ref().unwrap(),
                    before.source.as_ref().unwrap()
                ));
            }
            v.request_frequency_filter(id, settings, true, cx).unwrap();
        });
        cx.run_until_parked();
        view.read_with(cx, |v, _| assert_eq!(v.audition, heard));
    }
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            v.select_layer(harmonic, w, cx);
            v.separate_audio(w, cx);
        })
    });
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        assert_eq!(v.audition, AudioInput::Layer(harmonic));
        assert!((v.playback.desired().seconds - 0.25).abs() < 1e-6);
    });
}

#[gpui_kit::test]
fn eq_ui_history_removing_listened_layer_clears_live_eq(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    let (_dir, source) = crate::tests::support::pcm_fixture(1, 8193);
    let original = Arc::new(source);
    let id = cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            v.sources.set_original(1, original.clone());
            v.playback = autolight_playback::Playback::offline(original.clone());
            v.record_history(cx);
            v.add_child_layer(LayerKind::FrequencyFilter, LayerId::Audio, w, cx)
                .unwrap()
        })
    });
    cx.run_until_parked();
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            v.listen_to(AudioInput::Layer(id), cx);
            v.playback.seek(0.08);
            v.playback.set_playing(true);
            assert!(v.live_eq.is_some());
            assert!(v.playback.desired().eq_active());
            v.undo_cue(&UndoCue, w, cx);
            assert!(v.layers.binding(id).is_none());
            assert_eq!(v.audition, AudioInput::Original);
            assert_eq!(v.audition_layer, Some(LayerId::Audio));
            assert!(v.live_eq.is_none());
            let desired = v.playback.desired();
            assert!(!desired.eq_active());
            assert!(Arc::ptr_eq(desired.source.as_ref().unwrap(), &original));
            assert!(desired.playing);
            assert!((desired.seconds - 0.08).abs() < 1e-6);
            v.redo_cue(&RedoCue, w, cx);
            assert!(v.layers.binding(id).is_some());
            assert_eq!(v.audition, AudioInput::Original);
            assert!(!v.playback.desired().eq_active());
        })
    });
}

#[gpui_kit::test]
fn eq_ui_history_parent_edit_keeps_retained_hpss_audition(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    let (_dir, parent) = add(&view, cx);
    let harmonic = cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            let id = v
                .add_child_layer(LayerKind::Harmonic, parent, w, cx)
                .unwrap();
            v.select_layer(id, w, cx);
            v.separate_audio(w, cx);
            id
        })
    });
    cx.run_until_parked();
    let before = view.update(cx, |v, cx| {
        v.playback =
            autolight_playback::Playback::offline(v.sources.original_source().cloned().unwrap());
        v.listen_to(AudioInput::Layer(harmonic), cx);
        v.playback.seek(0.25);
        v.playback.set_playing(true);
        v.record_history(cx);
        let before = v.playback.desired();
        let mut settings = (*v.layers.eq(parent).unwrap()).clone();
        settings.bands[0].frequency_millihz = 80000;
        v.request_frequency_filter(parent, settings, true, cx)
            .unwrap();
        v.record_history(cx);
        before
    });
    cx.run_until_parked();
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            for redo in [false, true] {
                if redo {
                    v.redo_cue(&RedoCue, w, cx);
                    assert!(v.resolve_source(AudioInput::Layer(harmonic)).is_err());
                    assert!(!v.can_listen_to(harmonic));
                    assert!(v.audio_from_parent_ref(Some(harmonic)).is_err());
                } else {
                    v.undo_cue(&UndoCue, w, cx);
                }
                assert_eq!(v.audition, AudioInput::Layer(harmonic));
                assert_eq!(v.audition_layer, Some(harmonic));
                assert!(v.live_eq.is_none());
                let desired = v.playback.desired();
                assert_eq!(desired.source_revision, before.source_revision);
                assert!(Arc::ptr_eq(
                    desired.source.as_ref().unwrap(),
                    before.source.as_ref().unwrap()
                ));
                assert!(!desired.eq_active());
                assert!(desired.playing);
                assert!((desired.seconds - 0.25).abs() < 1e-6);
            }
        })
    });
}

#[gpui_kit::test]
fn eq_ui_hpss_parent_publication_retains_live_descendant(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    let (_dir, parent) = add(&view, cx);
    let harmonic = cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            let h = v
                .add_child_layer(LayerKind::Harmonic, parent, w, cx)
                .unwrap();
            v.select_layer(h, w, cx);
            v.separate_audio(w, cx);
            h
        })
    });
    cx.run_until_parked();
    let child = cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            v.add_child_layer(LayerKind::FrequencyFilter, harmonic, w, cx)
                .unwrap()
        })
    });
    cx.run_until_parked();
    let before = view.update(cx, |v, cx| {
        v.listen_to(AudioInput::Layer(child), cx);
        v.playback.seek(0.25);
        let before = v.playback.desired().source_revision;
        let mut settings = (*v.layers.eq(parent).unwrap()).clone();
        settings.bands[0].frequency_millihz = 80000;
        v.request_frequency_filter(parent, settings, true, cx)
            .unwrap();
        assert_eq!(v.audition, AudioInput::Layer(child));
        before
    });
    cx.run_until_parked();
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            v.select_layer(harmonic, w, cx);
            v.separate_audio(w, cx);
        })
    });
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        assert_eq!(v.audition, AudioInput::Layer(child));
        assert!(v.playback.desired().source_revision > before);
        assert!((v.playback.desired().seconds - 0.25).abs() < 1e-6);
        let parent = v.analysis_source(child).unwrap();
        assert!(Arc::ptr_eq(
            v.playback.desired().source.as_ref().unwrap(),
            &parent.audio.source
        ));
        assert_eq!(v.live_eq.unwrap().1, parent.audio.key);
    });
}

#[gpui_kit::test]
fn eq_ui_audition_toggle_survives_release_and_internal_focus(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    let (_dir, id) = add(&view, cx);
    let before = cx.update(|_, cx| {
        view.update(cx, |v, cx| {
            v.playback = autolight_playback::Playback::offline(
                v.sources.original_source().cloned().unwrap(),
            );
            v.listen_to(AudioInput::Layer(id), cx);
            v.playback.set_playing(true);
            v.record_history(cx);
            (
                (*v.layers.eq(id).unwrap()).clone(),
                v.jobs.get(&id).unwrap().queue().generation,
                v.playback.desired().revision,
            )
        })
    });
    cx.update(|w, cx| {
        w.render_frame(cx);
        w.click("eq-audition-band", cx);
    });
    cx.run_until_parked();
    view.read_with(cx, |v, _| assert!(v.eq_band_audition.is_some()));
    cx.update(|w, cx| {
        let focus = view.read(cx).filter_editor(id).unwrap().graph_focus.clone();
        focus.focus(w, cx);
        w.render_frame(cx);
    });
    cx.run_until_parked();
    cx.update(|w, cx| view.update(cx, |v, cx| v.select_layer(id, w, cx)));
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        assert!(
            v.eq_band_audition.is_some(),
            "selected {:?}, live {:?}, playing {}",
            v.filter_editor(id).unwrap().popup.selected(),
            v.live_eq,
            v.playback.desired().playing
        );
        assert!(v.playback.eq_audition_active());
        assert_eq!((*v.layers.eq(id).unwrap()), before.0);
        assert_eq!(v.jobs.get(&id).unwrap().queue().generation, before.1);
        assert_eq!(v.playback.desired().revision, before.2);
    });
    view.read_with(cx, |v, _| {
        assert_eq!(
            v.eq_band_audition,
            Some((id, crate::processing::eq::settings::BandId(1)))
        )
    });
    let handle = cx.update(|w, cx| {
        w.render_frame(cx);
        w.find("eq-handle-1").bounds().center()
    });
    let end = handle + gpui_kit::point(gpui_kit::px(45.0), gpui_kit::px(0.0));
    cx.simulate_mouse_down(
        handle,
        gpui_kit::MouseButton::Left,
        gpui_kit::Modifiers::default(),
    );
    cx.simulate_mouse_move(
        end,
        gpui_kit::MouseButton::Left,
        gpui_kit::Modifiers::default(),
    );
    cx.simulate_mouse_up(
        end,
        gpui_kit::MouseButton::Left,
        gpui_kit::Modifiers::default(),
    );
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        assert!(
            v.eq_band_audition.is_some(),
            "selected {:?}, live {:?}, playing {}",
            v.filter_editor(id).unwrap().popup.selected(),
            v.live_eq,
            v.playback.desired().playing
        );
        assert_ne!(
            v.layers.eq(id).unwrap().bands[0].frequency_millihz,
            before.0.bands[0].frequency_millihz
        );
        assert!(v.playback.desired().eq_revision() > 1);
    });
    cx.update(|w, cx| w.click("eq-audition-band", cx));
    cx.run_until_parked();
    view.read_with(cx, |v, _| assert!(!v.playback.eq_audition_active()));
    cx.update(|w, cx| w.click("eq-audition-band", cx));
    cx.run_until_parked();
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    view.read_with(cx, |v, _| assert!(!v.playback.eq_audition_active()));
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            let band = v.filter_editor(id).unwrap().popup.selected().unwrap();
            assert!(v.start_eq_band_audition(id, band));
            v.playback.set_playing(false);
            v.validate_eq_band_audition();
            assert!(v.eq_band_audition.is_none());
            v.playback.set_playing(true);
            assert!(v.start_eq_band_audition(id, band));
            v.remove_eq_band(id, band, w, cx);
            assert!(v.eq_band_audition.is_none());
        })
    });
}

#[gpui_kit::test]
fn eq_ui_audition_keyboard_toggle_and_listening_selection(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    let (_dir, id) = add(&view, cx);
    cx.update(|_, cx| {
        view.update(cx, |v, cx| {
            v.playback = autolight_playback::Playback::offline(
                v.sources.original_source().cloned().unwrap(),
            );
            v.listen_to(AudioInput::Layer(id), cx);
            v.playback.set_playing(true);
        })
    });
    cx.update(|w, cx| {
        w.render_frame(cx);
        let focus = view
            .read(cx)
            .filter_editor(id)
            .unwrap()
            .audition_focus
            .clone();
        focus.focus(w, cx);
    });
    for key in ["space", "enter"] {
        cx.simulate_keystrokes(key);
        cx.run_until_parked();
        view.read_with(cx, |v, _| assert!(v.eq_band_audition.is_some(), "{key}"));
        cx.simulate_event(gpui_kit::KeyDownEvent {
            keystroke: gpui_kit::Keystroke::parse(key).unwrap(),
            is_held: true,
            prefer_character_input: false,
        });
        cx.run_until_parked();
        view.read_with(cx, |v, _| assert!(v.eq_band_audition.is_some()));
        cx.simulate_keystrokes(key);
        cx.run_until_parked();
        view.read_with(cx, |v, _| {
            assert!(v.eq_band_audition.is_none());
            assert!(v.playback.desired().playing);
        });
    }
    cx.update(|_, cx| {
        view.update(cx, |v, cx| {
            let band = v.filter_editor(id).unwrap().popup.selected().unwrap();
            assert!(v.start_eq_band_audition(id, band));
            v.listen_to(AudioInput::Original, cx);
            assert!(!v.start_eq_band_audition(id, band));
            assert!(!v.playback.eq_audition_active());
        })
    });
}

#[gpui_kit::test]
fn eq_ui_handle_drag_sends_live_controls_before_release(cx: &mut TestAppContext) {
    use gpui_kit::{Modifiers, MouseButton, point, px};
    let (view, cx, _) = setup(cx);
    let (_dir, id) = add(&view, cx);
    cx.update(|_, cx| {
        view.update(cx, |v, cx| {
            v.playback = autolight_playback::Playback::offline(
                v.sources.original_source().cloned().unwrap(),
            );
            v.listen_to(AudioInput::Layer(id), cx);
            v.playback.set_playing(true);
        })
    });
    for band in [1, 2] {
        let (handle, before) = cx.update(|w, cx| {
            view.update(cx, |v, cx| {
                v.select_eq_band(id, crate::processing::eq::settings::BandId(band), w, cx)
            });
            w.render_frame(cx);
            (
                w.find(format!("eq-handle-{band}")).bounds().center(),
                view.read(cx).playback.desired().eq_revision(),
            )
        });
        cx.simulate_mouse_down(handle, MouseButton::Left, Modifiers::default());
        let end = handle + point(px(55.0), px(0.0));
        cx.simulate_mouse_move(end, MouseButton::Left, Modifiers::default());
        cx.run_until_parked();
        view.read_with(cx, |v, _| {
            assert!(
                v.playback.desired().eq_revision() > before,
                "Band {band} must update live before release"
            );
            assert!(v.jobs.pending_eq(id).is_some_and(|(_, ready)| !ready));
        });
        cx.simulate_mouse_up(end, MouseButton::Left, Modifiers::default());
        cx.run_until_parked();
    }
}

#[gpui_kit::test]
fn eq_ui_sibling_listening_keeps_streaming_frames_during_band_edits(cx: &mut TestAppContext) {
    use crate::tests::support::Gate;
    use crate::tests::support::Wait;
    let (view, cx, _) = setup(cx);
    let (_dir, eq) = add(&view, cx);
    let harmonic = cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            let harmonic = v
                .add_child_layer(LayerKind::Harmonic, LayerId::Audio, w, cx)
                .unwrap();
            v.select_layer(harmonic, w, cx);
            v.separate_audio(w, cx);
            harmonic
        })
    });
    cx.run_until_parked();
    let gate = Arc::new(Gate::default());
    let next_frame = Arc::new(Gate::default());
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            v.playback = autolight_playback::Playback::offline(
                v.sources.original_source().cloned().unwrap(),
            );
            v.listen_to(AudioInput::Layer(harmonic), cx);
            v.playback.seek(0.75);
            v.playback.set_playing(true);
            v.eq_spectrum_source.gate = Some(Box::pin(Wait(gate.clone())));
            v.select_layer(eq, w, cx);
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
            let mut settings = (*v.layers.eq(eq).unwrap()).clone();
            settings.bands[1].frequency_millihz = 350_000;
            v.request_frequency_filter(eq, settings, false, cx).unwrap();
            v.eq_spectrum_source.gate = Some(Box::pin(Wait(next_frame.clone())));
        });
        w.render_frame(cx);
    });
    cx.run_until_parked();
    gate.release();
    cx.run_until_parked();
    view.read_with(cx, |v, cx| {
        let (pre, post) = v.eq_spectrum_pair(eq, cx);
        assert!(pre.is_some() && post.is_some(), "An in-flight frame from the same audio/seek must keep animation moving while the next EQ target is queued");
        assert_eq!(v.audition, AudioInput::Layer(harmonic));
        assert!(v.jobs.pending_eq(eq).is_some_and(|(_, ready)| !ready));
    });
    next_frame.release();
}
