use super::*;

#[gpui_kit::test]
fn detail_preparation_preserves_editing_and_playback_state(cx: &mut gpui_kit::TestAppContext) {
    let (view, cx, bounds) = setup(cx);
    view.update(cx, |v, cx| {
        let source = v.sources.original_source().cloned().unwrap();
        v.sources.set_original(0, source.clone());
        v.detail.borrow_mut().set_sources(vec![
            v.resolve_source(crate::processing::inputs::audio::AudioInput::Original)
                .unwrap(),
        ]);
        v.playback = autolight_playback::Playback::offline(source);
        v.playback.seek(3.0);
        v.playback.set_playing(true);
        v.layers.active_cues_mut().unwrap().add(4.0);
        v.viewport.zoom(10.0, 0.0, v.width());
        let start = v.viewport.start_seconds;
        let scale = v.viewport.pixels_per_second;
        let revision = v.playback.desired().revision;
        let cue = v.layers.active_cues().unwrap().selected().cloned();
        v.prepare_detail(f64::from(bounds.size.width), 2.0, cx);
        assert_eq!(v.viewport.start_seconds, start);
        assert_eq!(v.viewport.pixels_per_second, scale);
        assert_eq!(v.playback.desired().revision, revision);
        assert!(v.playback.desired().playing);
        assert_eq!(v.layers.active_cues().unwrap().selected(), cue.as_ref());
    });
}

#[gpui_kit::test]
fn space_toggles_play_and_pause_with_transport_focus(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    view.update(cx, |v, _| {
        v.playback =
            autolight_playback::Playback::offline(v.sources.original_source().cloned().unwrap());
    });
    cx.update(|window, cx| {
        cx.bind_keys([gpui_kit::KeyBinding::new(
            "space",
            super::TogglePlayback,
            Some("Workspace"),
        )]);
        window.render_frame(cx);
    });
    cx.simulate_keystrokes("space");
    assert!(view.read_with(cx, |v, _| v.playback.desired().playing));
    cx.update(|window, cx| {
        window.blur(cx);
        for _ in 0..64 {
            window.focus_next(cx);
            window.render_frame(cx);
            if window.find("play").focused() == Some(true) {
                break;
            }
        }
        assert_eq!(window.find("play").focused(), Some(true));
        window.render_frame(cx);
    });
    cx.simulate_keystrokes("space");
    assert!(!view.read_with(cx, |v, _| v.playback.desired().playing));
    let scale = view.read_with(cx, |v, _| v.viewport.pixels_per_second);
    cx.update(|window, cx| {
        window.blur(cx);
        for _ in 0..64 {
            window.focus_next(cx);
            window.render_frame(cx);
            if window.find("zoom-out").focused() == Some(true) {
                break;
            }
        }
        assert_eq!(window.find("zoom-out").focused(), Some(true));
    });
    cx.simulate_keystrokes("space");
    assert!(view.read_with(cx, |v, _| v.playback.desired().playing));
    assert_eq!(
        view.read_with(cx, |v, _| v.viewport.pixels_per_second),
        scale
    );
}

#[gpui_kit::test]
fn scrub_preview_waits_for_latest_audio_ack_and_preserves_pause(cx: &mut TestAppContext) {
    let (view, cx, bounds) = setup(cx);
    view.update(cx, |v, _| {
        v.playback =
            autolight_playback::Playback::offline(v.sources.original_source().cloned().unwrap());
    });
    let at = point(bounds.center().x, bounds.origin.y + px(12.0));
    cx.simulate_mouse_down(at, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_up(at, MouseButton::Left, Modifiers::default());
    let desired = view.read_with(cx, |v, _| v.playback.desired());
    assert!((desired.seconds - 50.0).abs() < 0.01);
    assert!(!desired.playing);
    view.update(cx, |v, _| {
        v.accept_audio(autolight_playback::Snapshot {
            seconds: 20.0,
            ..Default::default()
        });
        assert!((v.preview_seconds - 50.0).abs() < 0.01);
        v.accept_audio(autolight_playback::Snapshot {
            revision: desired.revision,
            source_revision: desired.source_revision,
            seek_revision: desired.seek_revision,
            seconds: 49.999,
            ..Default::default()
        });
        assert_eq!(v.preview_seconds, 49.999);
        assert!(!v.follow_playback);
    });
}

#[gpui_kit::test]
fn playback_follow_yields_to_navigation_and_resumes_explicitly(cx: &mut TestAppContext) {
    let (view, cx, bounds) = setup(cx);
    let source = view.read_with(cx, |v, _| v.sources.original_source().cloned().unwrap());
    view.update(cx, |v, _| {
        v.playback = autolight_playback::Playback::offline(source.clone());
        v.viewport.zoom(10.0, 0.0, v.width());
        let desired = v.playback.desired();
        v.accept_audio(autolight_playback::Snapshot {
            revision: desired.revision,
            source_revision: desired.source_revision,
            seek_revision: desired.seek_revision,
            seconds: 9.0,
            playing: true,
            ..Default::default()
        });
        assert!(v.viewport.start_seconds > 0.0);
    });
    dispatch_pinch(cx, bounds.center(), 0.5, TouchPhase::Moved);
    let start = view.read_with(cx, |v, _| v.viewport.start_seconds);
    view.update(cx, |v, _| {
        let mut audio = v.audio.clone();
        audio.seconds = 80.0;
        v.accept_audio(audio);
        assert_eq!(v.viewport.start_seconds, start);
    });
    cx.update(|window, cx| window.render_frame(cx));
    let follow = cx.update(|window, _| window.find("follow").bounds().center());
    cx.simulate_click(follow, Modifiers::default());
    view.read_with(cx, |v, _| {
        assert!(v.follow_playback);
        assert!(v.viewport.start_seconds > 70.0);
        assert!(std::sync::Arc::ptr_eq(
            &source,
            v.sources.original_source().unwrap()
        ));
        assert_eq!(v.perf.borrow().peak_builds, 0);
    });
}

#[gpui_kit::test]
fn scrub_release_uses_audio_ack_received_during_drag(cx: &mut TestAppContext) {
    let (view, cx, bounds) = setup(cx);
    view.update(cx, |v, _| {
        v.playback =
            autolight_playback::Playback::offline(v.sources.original_source().cloned().unwrap())
    });
    let at = point(bounds.center().x, bounds.origin.y + px(12.0));
    cx.simulate_mouse_down(at, MouseButton::Left, Modifiers::default());
    view.update(cx, |v, _| {
        let desired = v.playback.desired();
        v.accept_audio(autolight_playback::Snapshot {
            revision: desired.revision,
            source_revision: desired.source_revision,
            seek_revision: desired.seek_revision,
            seconds: 49.999,
            ..Default::default()
        });
        assert!((v.preview_seconds - 50.0).abs() < 0.01);
    });
    cx.simulate_mouse_up(at, MouseButton::Left, Modifiers::default());
    assert_eq!(view.read_with(cx, |v, _| v.preview_seconds), 49.999);
}

#[gpui_kit::test]
fn play_at_eof_restarts_and_empty_workspace_is_inert(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    view.update(cx, |v, _| {
        v.playback =
            autolight_playback::Playback::offline(v.sources.original_source().cloned().unwrap());
        let desired = v.playback.desired();
        v.accept_audio(autolight_playback::Snapshot {
            revision: desired.revision,
            source_revision: desired.source_revision,
            seek_revision: desired.seek_revision,
            seconds: 100.0,
            ..Default::default()
        });
    });
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click("play", cx);
    });
    view.read_with(cx, |v, _| {
        assert!(v.playback.desired().playing);
        assert_eq!(v.playback.desired().seconds, 0.0);
        assert_eq!(v.preview_seconds, 0.0);
    });
    view.update(cx, |v, cx| {
        v.sources = Default::default();
        cx.notify();
    });
    let revision = view.read_with(cx, |v, _| v.playback.desired().revision);
    cx.simulate_keystrokes("space");
    assert_eq!(
        view.read_with(cx, |v, _| v.playback.desired().revision),
        revision
    );
}

#[gpui_kit::test]
fn scrub_dispatch_ends_on_outside_release_and_focus_loss(cx: &mut TestAppContext) {
    let (view, cx, bounds) = setup(cx);
    let middle = point(bounds.center().x, bounds.origin.y + px(12.0));
    cx.simulate_mouse_down(middle, MouseButton::Left, Modifiers::default());
    assert!(view.read_with(cx, |v, _| v.scrubbing));
    assert!((view.read_with(cx, |v, _| v.preview_seconds) - 50.0).abs() < 0.01);
    let outside = point(bounds.right() + px(100.0), bounds.bottom() + px(20.0));
    cx.simulate_mouse_move(outside, MouseButton::Left, Modifiers::default());
    assert_eq!(view.read_with(cx, |v, _| v.preview_seconds), 100.0);
    cx.simulate_mouse_up(outside, MouseButton::Left, Modifiers::default());
    assert!(!view.read_with(cx, |v, _| v.scrubbing));
    cx.simulate_mouse_move(middle, None, Modifiers::default());
    assert_eq!(view.read_with(cx, |v, _| v.preview_seconds), 100.0);
    cx.simulate_mouse_down(middle, MouseButton::Left, Modifiers::default());
    cx.update(|window, cx| {
        window.blur(cx);
        window.render_frame(cx);
    });
    cx.run_until_parked();
    assert!(!view.read_with(cx, |v, _| v.scrubbing));
}
