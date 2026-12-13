use crate::app::workspace::Menu;
use crate::{
    layers::{LayerId, LayerKind, Layers},
    tests::support::setup,
    timeline::{
        audio_appearance::AudioDisplay,
        spectrogram::{Channel, FrequencyScale, Overlap, Palette, Settings, WindowFunction},
    },
};
use autolight_audio::test_support::AudioFixture;
use gpui_kit::{Modifiers, MouseButton, TestAppContext, point, test::TestWindowExt};

#[gpui_kit::test]
fn spectrogram_ui_crossed_frequency_endpoints_stay_valid(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    let f = AudioFixture::new(48000, 1, 12000, |_, _| 0.0);
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            v.sources.set_original(1, f.source.clone());
            let mut a = *v.layers.appearance(LayerId::Audio).unwrap();
            a.mode = AudioDisplay::Spectrogram;
            v.set_audio_appearance(LayerId::Audio, a, w, cx);
        });
    });
    for (minimum, value) in [(false, 1.0), (true, 24000.0), (false, 12000.0)] {
        let state = view.read_with(cx, |v, _| {
            let e = &v.spectrogram_editor(LayerId::Audio).unwrap();
            if minimum {
                e.parameters["min"].state.clone()
            } else {
                e.parameters["max"].state.clone()
            }
        });
        cx.update(|w, cx| state.update(cx, |s, cx| s.set_value(value, w, cx)));
        cx.run_until_parked();
        view.read_with(cx, |v, cx| {
            let d = v
                .layers
                .appearance(LayerId::Audio)
                .unwrap()
                .spectrogram
                .display;
            assert!(d.min_millihz < d.max_millihz);
            assert!(d.min_millihz >= 1000 && d.max_millihz <= 24_000_000);
            let e = &v.spectrogram_editor(LayerId::Audio).unwrap();
            for p in [&e.parameters["min"], &e.parameters["max"]] {
                assert!(p.value(cx).is_finite());
                assert!(p.state.read(cx).percentage().end.is_finite());
            }
        });
    }
}

#[gpui_kit::test]
fn spectrogram_ui_frequency_edit_keeps_the_other_handles_position(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    cx.update(|w, cx| {
        w.click("waveform-theme-audio", cx);
        w.click("spectrogram", cx);
    });
    let (min, max) = view.read_with(cx, |v, _| {
        let e = &v.spectrogram_editor(LayerId::Audio).unwrap();
        (
            e.parameters["min"].state.clone(),
            e.parameters["max"].state.clone(),
        )
    });
    let before = min.read_with(cx, |s, _| s.percentage().end);
    cx.update(|w, cx| max.update(cx, |s, cx| s.set_value(10000.0, w, cx)));
    cx.run_until_parked();
    min.read_with(cx, |s, _| assert_eq!(s.percentage().end, before));
    let before = max.read_with(cx, |s, _| s.percentage().end);
    cx.update(|w, cx| min.update(cx, |s, cx| s.set_value(200.0, w, cx)));
    cx.run_until_parked();
    max.read_with(cx, |s, _| assert_eq!(s.percentage().end, before));
}

#[gpui_kit::test]
fn spectrogram_ui_exact_entry_keeps_popover_and_isolates_text_keys(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    cx.update(|w, cx| {
        w.activate_window();
        w.render_frame(cx);
        view.update(cx, |v, cx| {
            v.layers.active_cues_mut().unwrap().add_point(1.0, None);
            cx.notify();
        });
        w.click("waveform-theme-audio", cx);
        w.click("spectrogram", cx);
        w.double_click("spectrogram-gain-value", cx);
    });
    cx.simulate_keystrokes("cmd-a");
    cx.simulate_input("-12");
    cx.simulate_keystrokes("cmd-z");
    view.read_with(cx, |v, _| {
        assert_eq!(v.layers.active_cues().unwrap().items().len(), 1);
        assert!(!v.playback.desired().playing);
    });
    cx.simulate_keystrokes("cmd-a");
    cx.simulate_input("-12");
    cx.simulate_keystrokes("enter");
    view.read_with(cx, |v, _| {
        assert_eq!(
            v.layers
                .appearance(LayerId::Audio)
                .unwrap()
                .spectrogram
                .display
                .gain_db,
            -12
        );
        assert_eq!(v.menus.root, Some(Menu::Audio(LayerId::Audio)));
    });
    cx.update(|w, cx| w.double_click("spectrogram-gain-value", cx));
    cx.simulate_keystrokes("cmd-a");
    cx.simulate_input("8");
    cx.simulate_keystrokes("escape");
    view.read_with(cx, |v, _| {
        assert_eq!(
            v.layers
                .appearance(LayerId::Audio)
                .unwrap()
                .spectrogram
                .display
                .gain_db,
            -12
        );
        assert_eq!(v.menus.root, Some(Menu::Audio(LayerId::Audio)));
        assert_eq!(v.layers.active_cues().unwrap().items().len(), 1);
    });
}

#[gpui_kit::test]
fn spectrogram_ui_frequency_sliders_follow_display_scale(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    let f = AudioFixture::new(48000, 1, 12000, |_, _| 0.0);
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            v.sources.set_original(1, f.source.clone());
            let mut a = *v.layers.appearance(LayerId::Audio).unwrap();
            a.mode = AudioDisplay::Spectrogram;
            a.spectrogram.display.min_millihz = 20_000;
            a.spectrogram.display.max_millihz = 20_000_000;
            v.set_audio_appearance(LayerId::Audio, a, w, cx);
        });
        w.click("waveform-theme-audio", cx);
        w.click("spectrogram", cx);
    });
    let state = view.read_with(cx, |v, _| {
        v.spectrogram_editor(LayerId::Audio).unwrap().parameters["min"]
            .state
            .clone()
    });
    state.read_with(cx, |s, _| {
        assert!((s.percentage().end - 0.2970).abs() < 0.001)
    });
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            let mut a = *v.layers.appearance(LayerId::Audio).unwrap();
            a.spectrogram.display.scale = FrequencyScale::Linear;
            v.set_audio_appearance(LayerId::Audio, a, w, cx);
        });
    });
    state.read_with(cx, |s, _| {
        assert!((s.percentage().end - 0.0008333).abs() < 0.0001)
    });
}

#[gpui_kit::test]
fn spectrogram_ui_target_roundtrip_and_preferences(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    let id = cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            v.duplicate_layer(LayerId::Audio, w, cx).unwrap()
        })
    });
    cx.update(|w, cx| view.update(cx, |v, cx| v.select_layer(LayerId::Audio, w, cx)));
    let before = view.read_with(cx, |v, _| {
        (
            v.layers.selected,
            v.audition_layer,
            v.playback.desired().revision,
            *v.layers.appearance(LayerId::Audio).unwrap(),
            v.default_waveform_theme().id,
        )
    });
    cx.update(|w, cx| {
        w.render_frame(cx);
        w.click(format!("waveform-theme-{}", id.key()), cx);
    });
    cx.update(|w, cx| {
        w.render_frame(cx);
        w.click("spectrogram", cx);
    });
    view.read_with(cx, |v, _| {
        assert_eq!(
            v.layers.appearance(id).unwrap().mode,
            AudioDisplay::Spectrogram
        );
        assert_eq!(v.menus.root, Some(Menu::Audio(id)));
        assert_eq!(
            (
                v.layers.selected,
                v.audition_layer,
                v.playback.desired().revision
            ),
            (before.0, before.1, before.2)
        );
        assert_eq!(*v.layers.appearance(LayerId::Audio).unwrap(), before.3);
        assert_eq!(v.default_waveform_theme().id, before.4);
    });
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            let mut a = *v.layers.appearance(id).unwrap();
            a.spectrogram.display.gain_db = 9;
            v.set_audio_appearance(id, a, w, cx);
            v.select_layer_theme(
                id,
                crate::timeline::waveform::theme::by_id("rgb").unwrap(),
                cx,
            );
        })
    });
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            let mut a = *v.layers.appearance(id).unwrap();
            a.mode = AudioDisplay::Spectrogram;
            v.set_audio_appearance(id, a, w, cx);
        })
    });
    view.read_with(cx, |v, _| {
        assert_eq!(
            v.layers.appearance(id).unwrap().spectrogram.display.gain_db,
            9
        );
        assert_eq!(v.default_waveform_theme().id, "rgb");
    });
}

#[gpui_kit::test]
fn spectrogram_ui_choices_reset_and_keyboard(cx: &mut TestAppContext) {
    let (view, cx, _) = crate::tests::support::setup_layers(
        cx,
        crate::app::preferences::Preferences::at(None),
        Layers::default(),
    );
    cx.simulate_resize(gpui_kit::size(gpui_kit::px(820.0), gpui_kit::px(460.0)));
    cx.run_until_parked();
    let f = AudioFixture::new(48000, 2, 12000, |_, _| 0.0);
    view.update(cx, |v, cx| {
        v.sources.set_original(1, f.source.clone());
        cx.notify();
    });
    cx.update(|w, cx| {
        w.render_frame(cx);
        w.click("waveform-theme-audio", cx);
    });
    cx.update(|w, cx| {
        w.render_frame(cx);
        w.click("spectrogram", cx);
    });
    cx.update(|w, cx| {
        w.render_frame(cx);
        w.click("spectrogram-advanced", cx);
    });
    for (key, index) in [
        ("spectrogram-fft", 5),
        ("spectrogram-scale", 1),
        ("spectrogram-palette", 1),
        ("spectrogram-window", 2),
        ("spectrogram-overlap", 3),
        ("spectrogram-channel", 4),
    ] {
        cx.update(|w, cx| {
            w.render_frame(cx);
            w.click(format!("{key}-button"), cx);
        });
        cx.update(|w, cx| {
            w.render_frame(cx);
            w.click(format!("{key}-{index}"), cx);
        });
    }
    view.read_with(cx, |v, _| {
        let a = v.layers.appearance(LayerId::Audio).unwrap();
        assert_eq!(a.spectrogram.compute.fft_size, 8192);
        assert_eq!(a.spectrogram.compute.window, WindowFunction::Blackman);
        assert_eq!(a.spectrogram.compute.overlap, Overlap::SevenEighths);
        assert_eq!(a.spectrogram.compute.channel, Channel::Side);
        assert_eq!(a.spectrogram.display.scale, FrequencyScale::Linear);
        assert_eq!(a.spectrogram.display.palette, Palette::Viridis);
        assert_eq!(v.menus.root, Some(Menu::Audio(LayerId::Audio)));
    });
    let before = view.read_with(cx, |v, _| {
        (
            v.layers.active_cues().unwrap().items().len(),
            v.playback.desired().playing,
        )
    });
    cx.update(|w, cx| {
        let focus = view
            .read(cx)
            .spectrogram_editor(LayerId::Audio)
            .unwrap()
            .parameters["gain"]
            .focus
            .clone();
        focus.focus(w, cx)
    });
    cx.simulate_keystrokes("right space c backspace");
    view.read_with(cx, |v, _| {
        assert_eq!(
            v.layers
                .appearance(LayerId::Audio)
                .unwrap()
                .spectrogram
                .display
                .gain_db,
            1
        );
        assert_eq!(v.menus.root, Some(Menu::Audio(LayerId::Audio)));
    });
    view.read_with(cx, |v, _| {
        assert_eq!(
            (
                v.layers.active_cues().unwrap().items().len(),
                v.playback.desired().playing
            ),
            before
        )
    });
    cx.update(|w, cx| {
        w.render_frame(cx);
        w.click("spectrogram-advanced", cx);
        w.render_frame(cx);
        w.click("spectrogram-reset", cx);
    });
    view.read_with(cx, |v, _| {
        assert_eq!(
            v.layers.appearance(LayerId::Audio).unwrap().spectrogram,
            Settings::default().resolved(48000, 2)
        )
    });
    cx.simulate_keystrokes("escape");
    view.read_with(cx, |v, _| {
        assert!(!matches!(v.menus.root, Some(Menu::Audio(_))))
    });
}

#[gpui_kit::test]
fn spectrogram_ui_live_sliders_and_independent_editors(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    let f = AudioFixture::new(48000, 2, 12000, |_, _| 0.0);
    let copy = cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            v.sources.set_original(1, f.source.clone());
            v.duplicate_layer(LayerId::Audio, w, cx).unwrap()
        })
    });
    cx.update(|w, cx| {
        w.render_frame(cx);
        w.click(format!("waveform-theme-{}", copy.key()), cx);
    });
    cx.update(|w, cx| {
        w.render_frame(cx);
        w.click("spectrogram", cx);
    });
    for key in [
        "spectrogram-min",
        "spectrogram-max",
        "spectrogram-gain",
        "spectrogram-range",
    ] {
        let b = cx.update(|w, cx| {
            w.render_frame(cx);
            w.find(key).bounds()
        });
        let pos = |f| point(b.left() + b.size.width * f, b.center().y);
        cx.simulate_mouse_down(pos(0.1), MouseButton::Left, Modifiers::default());
        cx.simulate_mouse_move(pos(0.2), MouseButton::Left, Modifiers::default());
        cx.simulate_mouse_move(pos(0.7), MouseButton::Left, Modifiers::default());
        cx.run_until_parked();
        view.read_with(cx, |v, cx| {
            let a = v.layers.appearance(copy).unwrap();
            let e = v.spectrogram_editor(copy).unwrap();
            assert_eq!(
                a.spectrogram.display.gain_db,
                e.parameters["gain"].value(cx).round() as i16
            );
            assert_eq!(
                a.spectrogram.display.range_db,
                e.parameters["range"].value(cx).round() as u16
            );
            assert_eq!(
                a.spectrogram.display.min_millihz,
                (e.parameters["min"].value(cx) * 1000.0).round() as u64
            );
            assert_eq!(
                a.spectrogram.display.max_millihz,
                (e.parameters["max"].value(cx) * 1000.0).round() as u64
            );
            assert_eq!(
                v.layers.appearance(LayerId::Audio).unwrap().mode,
                AudioDisplay::Waveform
            );
        });
        cx.simulate_mouse_up(pos(0.7), MouseButton::Left, Modifiers::default());
        cx.run_until_parked();
        view.read_with(cx, |v, cx| {
            let e = &v.spectrogram_editor(copy).unwrap();
            assert!(
                [
                    &e.parameters["min"],
                    &e.parameters["max"],
                    &e.parameters["gain"],
                    &e.parameters["range"]
                ]
                .iter()
                .all(|p| !p.dragging(cx))
            );
        });
    }
    let configured = view.read_with(cx, |v, _| v.layers.appearance(copy).unwrap().spectrogram);
    assert_ne!(configured, Settings::default());
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            let previous_gain = v.spectrogram_editor(copy).unwrap().parameters["gain"]
                .state
                .entity_id();
            let id = v.duplicate_layer(copy, w, cx).unwrap();
            assert_eq!(
                *v.layers.appearance(id).unwrap(),
                *v.layers.appearance(copy).unwrap()
            );
            assert_ne!(
                v.spectrogram_editor(id).unwrap().parameters["gain"]
                    .state
                    .entity_id(),
                previous_gain
            );
            v.remove_layer(copy, w, cx);
            assert!(v.layers.appearance(copy).is_none());
            assert!(v.spectrogram_editor(copy).is_none());
            let a = *v.layers.appearance(id).unwrap();
            v.set_audio_appearance(copy, a, w, cx);
            assert!(v.layers.appearance(copy).is_none());
        })
    });
}

#[gpui_kit::test]
fn spectrogram_ui_reimport_resolves_channels_and_nyquist(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    let stereo = AudioFixture::new(48000, 2, 12000, |_, _| 0.0);
    let mono = AudioFixture::new(8000, 1, 10, |_, _| 0.0);
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            v.sources.set_original(1, stereo.source.clone());
            let mut a = *v.layers.appearance(LayerId::Audio).unwrap();
            a.spectrogram.compute.channel = Channel::Side;
            v.set_audio_appearance(LayerId::Audio, a, w, cx);
            let token = v.import.begin();
            v.finish_import(
                token,
                Ok(mono.source.clone()),
                std::time::Duration::ZERO,
                cx,
            );
        })
    });
    view.read_with(cx, |v, _| {
        let s = v.layers.appearance(LayerId::Audio).unwrap().spectrogram;
        assert_eq!(s.compute.channel, Channel::Combined);
        assert_eq!(s.display.scale, FrequencyScale::Logarithmic);
        assert!(s.display.min_millihz < s.display.max_millihz);
        assert_eq!(s.display.max_millihz, 4_000_000);
    });
}

#[gpui_kit::test]
fn spectrogram_ui_nested_sources_removal_and_stale_slider(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    let f = AudioFixture::new(8000, 1, 1000, |_, _| 0.0);
    let (parent, child, state) = cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            v.sources.set_original(1, f.source.clone());
            let parent = v
                .add_child_layer(LayerKind::Harmonic, LayerId::Audio, w, cx)
                .unwrap();
            let input = v.analysis_source(parent).unwrap();
            let metadata = crate::processing::inputs::audio::SeparationMetadata {
                component: crate::processing::hpss::Component::Harmonic,
                settings: Default::default(),
                version: crate::processing::hpss::VERSION.into(),
            };
            let output = v
                .publish_audio(parent, &input, f.source.clone(), metadata.clone())
                .unwrap();
            let child = v
                .add_child_layer(LayerKind::Percussive, parent, w, cx)
                .unwrap();
            let child_input = v.analysis_source(child).unwrap();
            assert_eq!(child_input.audio.key, output.key);
            let output = v
                .publish_audio(child, &child_input, f.source.clone(), metadata)
                .unwrap();
            assert_eq!(v.audio_source(child).unwrap().key, output.key);
            let mut a = *v.layers.appearance(child).unwrap();
            a.mode = AudioDisplay::Spectrogram;
            a.spectrogram.compute.channel = Channel::Side;
            v.set_audio_appearance(child, a, w, cx);
            assert_eq!(
                v.layers
                    .appearance(child)
                    .unwrap()
                    .spectrogram
                    .compute
                    .channel,
                Channel::Combined
            );
            (
                parent,
                child,
                v.spectrogram_editor(child).unwrap().parameters["gain"]
                    .state
                    .clone(),
            )
        })
    });
    cx.update(|w, cx| view.update(cx, |v, cx| v.remove_layer(parent, w, cx)));
    cx.update(|w, cx| state.update(cx, |s, cx| s.set_value(20.0, w, cx)));
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        for id in [parent, child] {
            assert!(v.layers.appearance(id).is_none());
            assert!(v.spectrogram_editor(id).is_none());
        }
        assert!(
            v.resolve_source(crate::processing::inputs::audio::AudioInput::Layer(child))
                .is_err()
        );
    });
}

#[gpui_kit::test]
fn spectrogram_layers_keep_authored_settings_with_one_mounted_editor(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    let f = AudioFixture::new(22050, 1, 4096, |_, _| 0.0);
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            v.sources.set_original(1, f.source.clone());
            v.resolve_audio_appearances(cx);
            let original = *v.layers.appearance(LayerId::Audio).unwrap();
            let p = v
                .add_child_layer(LayerKind::Percussive, LayerId::Audio, w, cx)
                .unwrap();
            let h = v.add_child_layer(LayerKind::Harmonic, p, w, cx).unwrap();
            let mut appearance = *v.layers.appearance(h).unwrap();
            appearance.spectrogram.display.gain_db = 12;
            v.set_audio_appearance(h, appearance, w, cx);
            let copy = v.duplicate_layer(p, w, cx).unwrap();
            let ids = v.layers.subtree_ids(copy);
            assert_eq!(ids.len(), 2);
            assert_eq!(*v.layers.appearance(LayerId::Audio).unwrap(), original);
            for id in [p, h, ids[0], ids[1]] {
                let appearance = *v.layers.appearance(id).unwrap();
                assert_eq!(appearance.spectrogram.compute.channel, Channel::Combined);
                assert_eq!(appearance.spectrogram.display.max_millihz, 11_025_000);
                v.mount_spectrogram_controls(id, w, cx);
                assert_eq!(v.editors.spectrogram.as_ref().unwrap().0, id);
                assert_eq!(
                    v.spectrogram_editor(id).unwrap().parameters["max"].value(cx),
                    11025.0
                );
                assert_eq!(
                    v.spectrogram_editor(id).unwrap().parameters["gain"].value(cx),
                    f32::from(appearance.spectrogram.display.gain_db)
                );
                assert_eq!(*v.layers.appearance(id).unwrap(), appearance);
            }
            assert_eq!(
                v.layers
                    .appearance(ids[1])
                    .unwrap()
                    .spectrogram
                    .display
                    .gain_db,
                12
            );
        })
    });
}
