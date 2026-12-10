use super::*;
use crate::app::workspace::Menu;
use crate::layers::LayerId;

#[gpui_kit::test]
fn theme_changes_preserve_audio_cues_view_and_save_latest_choice(cx: &mut TestAppContext) {
    let file = crate::app::preferences::tests::Fixture::new();
    let (view, cx, _) = setup_with_preferences(cx, file.prefs());
    view.update(cx, |v, cx| {
        v.playback =
            autolight_playback::Playback::offline(v.sources.original_source().cloned().unwrap());
        v.playback.set_playing(true);
        v.layers.active_cues_mut().unwrap().add(2.0);
        v.preview_seconds = 3.0;
        let audio = v.playback.desired();
        let viewport = v.viewport;
        let cue = v.layers.active_cues().unwrap().selected().unwrap().clone();
        let source = v.sources.original_source().cloned().unwrap();
        for theme in crate::timeline::waveform::theme::THEMES.iter().rev() {
            v.select_layer_theme(LayerId::Audio, theme, cx);
        }
        v.select_layer_theme(
            LayerId::Audio,
            crate::timeline::waveform::theme::by_id("rgb").unwrap(),
            cx,
        );
        assert_eq!(v.layers.appearance(LayerId::Audio).unwrap().theme, "rgb");
        assert_eq!(v.playback.desired().revision, audio.revision);
        assert_eq!(v.playback.desired().playing, audio.playing);
        assert_eq!(v.viewport.start_seconds, viewport.start_seconds);
        assert_eq!(v.viewport.pixels_per_second, viewport.pixels_per_second);
        assert_eq!(v.viewport.duration_seconds, viewport.duration_seconds);
        assert_eq!(v.layers.active_cues().unwrap().selected().unwrap(), &cue);
        assert_eq!(v.preview_seconds, 3.0);
        assert!(std::sync::Arc::ptr_eq(
            v.sources.original_source().unwrap(),
            &source
        ));
    });
    cx.run_until_parked();
    assert_eq!(file.prefs().load().id, "rgb");
    view.update(cx, |v, _| assert!(v.preference_error.is_none()));
}

#[gpui_kit::test]
fn shutdown_flushes_latest_theme_while_an_older_save_is_pending(cx: &mut TestAppContext) {
    let file = crate::app::preferences::tests::Fixture::new();
    let (view, cx, _) = setup_with_preferences(cx, file.prefs());
    view.update(cx, |v, cx| {
        v.select_layer_theme(
            LayerId::Audio,
            crate::timeline::waveform::theme::by_id("rgb").unwrap(),
            cx,
        );
        assert!(v.saving_theme);
        v.select_layer_theme(
            LayerId::Audio,
            crate::timeline::waveform::theme::by_id("3-band").unwrap(),
            cx,
        );
    });
    cx.cx.update(|cx| cx.shutdown());
    assert_eq!(file.prefs().load().id, "3-band");
}

#[gpui_kit::test]
fn theme_save_error_keeps_active_theme_and_popover_keys_local(cx: &mut TestAppContext) {
    let file = crate::app::preferences::tests::Fixture::new();
    std::fs::write(file.0.path().join("blocked"), "file").unwrap();
    let (view, cx, _) = setup_with_preferences(
        cx,
        crate::app::preferences::Preferences::at(Some(file.0.path().join("blocked/theme"))),
    );
    view.update(cx, |v, cx| {
        v.select_layer_theme(
            LayerId::Audio,
            crate::timeline::waveform::theme::by_id("3-band").unwrap(),
            cx,
        );
        v.menus.set(Menu::Audio(LayerId::Audio), true);
        v.layers.active_cues_mut().unwrap().add(2.0);
        cx.notify();
    });
    cx.run_until_parked();
    let revision = view.read_with(cx, |v, _| v.playback.desired().revision);
    cx.simulate_keystrokes("c backspace space");
    view.read_with(cx, |v, _| {
        assert_eq!(v.layers.active_cues().unwrap().items().len(), 1);
        assert_eq!(v.playback.desired().revision, revision);
        assert_eq!(v.layers.appearance(LayerId::Audio).unwrap().theme, "3-band");
        assert!(v.preference_error.is_some());
    });
    cx.simulate_keystrokes("escape");
    view.read_with(cx, |v, _| {
        assert!(!matches!(v.menus.root, Some(Menu::Audio(_))))
    });
}

#[gpui_kit::test]
fn forward_delete_respects_popover_with_startup_bindings(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    cx.update(|_, cx| cx.bind_keys(crate::app::workspace::editing_bindings()));
    view.update(cx, |v, cx| {
        v.layers.active_cues_mut().unwrap().add(2.0);
        cx.notify();
    });
    cx.run_until_parked();
    cx.update(|window, cx| window.click("waveform-theme-audio", cx));
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        assert!(matches!(v.menus.root, Some(Menu::Audio(_))));
        assert!(v.layers.active_cues().unwrap().selected().is_some());
    });
    cx.simulate_keystrokes("delete");
    view.read_with(cx, |v, _| {
        assert_eq!(v.layers.active_cues().unwrap().items().len(), 1);
        assert!(matches!(v.menus.root, Some(Menu::Audio(_))));
    });
    cx.simulate_keystrokes("escape delete");
    view.read_with(cx, |v, _| {
        assert!(!matches!(v.menus.root, Some(Menu::Audio(_))));
        assert!(v.layers.active_cues().unwrap().items().is_empty());
    });
}

#[gpui_kit::test]
fn theme_popover_pointer_selection_and_escape_restore_transport(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    view.update(cx, |v, _| {
        v.playback =
            autolight_playback::Playback::offline(v.sources.original_source().cloned().unwrap())
    });
    let trigger = cx.update(|window, _| window.find("waveform-theme-audio").bounds().center());
    cx.simulate_click(trigger, Modifiers::default());
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        assert!(matches!(v.menus.root, Some(Menu::Audio(_))))
    });
    cx.update(|window, cx| window.render_frame(cx));
    let choice = cx.update(|window, _| window.find("rgb").bounds().center());
    cx.simulate_click(choice, Modifiers::default());
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        assert_eq!(v.layers.appearance(LayerId::Audio).unwrap().theme, "rgb");
        assert!(!matches!(v.menus.root, Some(Menu::Audio(_))));
    });
    cx.simulate_keystrokes("space");
    view.read_with(cx, |v, _| assert!(v.playback.desired().playing));
    cx.simulate_click(trigger, Modifiers::default());
    cx.run_until_parked();
    cx.simulate_keystrokes("c backspace escape");
    view.read_with(cx, |v, _| {
        assert!(v.layers.active_cues().unwrap().items().is_empty());
        assert!(!matches!(v.menus.root, Some(Menu::Audio(_))));
    });
    cx.simulate_keystrokes("space");
    view.read_with(cx, |v, _| assert!(!v.playback.desired().playing));
    cx.simulate_click(trigger, Modifiers::default());
    cx.run_until_parked();
    cx.update(|window, cx| {
        for _ in 0..64 {
            window.focus_next(cx);
            window.render_frame(cx);
            if window.find("3-band").focused() == Some(true) {
                break;
            }
        }
        assert_eq!(window.find("3-band").focused(), Some(true));
    });
    view.read_with(cx, |v, _| {
        assert!(matches!(v.menus.root, Some(Menu::Audio(_))))
    });
    cx.update(|window, cx| {
        window.draw(cx).clear(cx);
    });
    let keystroke = gpui_kit::Keystroke::parse("space").unwrap();
    cx.simulate_event(gpui_kit::KeyDownEvent {
        keystroke: keystroke.clone(),
        is_held: false,
        prefer_character_input: false,
    });
    cx.simulate_event(gpui_kit::KeyUpEvent { keystroke });
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        assert_eq!(v.layers.appearance(LayerId::Audio).unwrap().theme, "3-band");
        assert!(!matches!(v.menus.root, Some(Menu::Audio(_))));
        assert!(!v.playback.desired().playing);
    });
}

#[gpui_kit::test]
fn menu_ownership_grid_replaces_audio_and_its_nested_selector(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    cx.update(|w, cx| w.click("waveform-theme-audio", cx));
    cx.update(|w, cx| w.click("spectrogram", cx));
    cx.update(|w, cx| w.click("spectrogram-fft-button", cx));
    view.read_with(cx, |v, _| {
        assert_eq!(v.menus.root, Some(Menu::Audio(LayerId::Audio)));
        assert_eq!(v.menus.selector, Some("spectrogram-fft"));
    });
    cx.update(|w, cx| view.update(cx, |v, cx| v.open_grid_settings(w, cx)));
    view.read_with(cx, |v, _| {
        assert!(v.menus.root == Some(Menu::Grid));
        assert!(
            !matches!(v.menus.root, Some(Menu::Audio(_))),
            "previous root remained open"
        );
        assert!(v.menus.selector.is_none(), "orphaned nested selector");
    });
}
