use super::*;

#[gpui_kit::test]
fn zero_delta_wheel_keeps_follow_and_viewport(cx: &mut gpui_kit::TestAppContext) {
    let (view, cx, bounds) = setup(cx);
    let before = view.read_with(cx, |v, _| v.viewport);
    cx.update(|window, cx| {
        window.dispatch_event(
            ScrollWheelEvent {
                position: bounds.center(),
                delta: ScrollDelta::Pixels(point(px(0.0), px(0.0))),
                modifiers: Modifiers::default(),
                touch_phase: TouchPhase::Moved,
            }
            .to_platform_input(),
            cx,
        );
    });
    view.read_with(cx, |v, _| {
        assert!(v.follow_playback);
        assert_eq!(v.viewport.start_seconds, before.start_seconds);
        assert_eq!(v.viewport.pixels_per_second, before.pixels_per_second);
    });
}

#[gpui_kit::test]
fn resize_preserves_fit_and_navigation_keeps_peak_source(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    let original = view.read_with(cx, |v, _| v.sources.original_source().cloned().unwrap());
    cx.simulate_resize(gpui_kit::size(px(820.0), px(600.0)));
    cx.update(|window, cx| window.render_frame(cx));
    view.read_with(cx, |v, _| {
        assert!((v.viewport.pixels_per_second - v.width() / 100.0).abs() < 0.001);
        assert!(std::sync::Arc::ptr_eq(
            &original,
            v.sources.original_source().unwrap()
        ));
    });
}

#[gpui_kit::test]
fn wheel_zoom_keeps_anchor_and_pan_moves_view(cx: &mut TestAppContext) {
    let (view, cx, bounds) = setup(cx);
    let position = bounds.center();
    cx.update(|window, cx| {
        window.dispatch_event(
            ScrollWheelEvent {
                position,
                delta: ScrollDelta::Pixels(point(px(0.0), px(-100.0))),
                modifiers: Modifiers {
                    platform: true,
                    ..Default::default()
                },
                ..Default::default()
            }
            .to_platform_input(),
            cx,
        );
        window.render_frame(cx);
    });
    let after = view.read_with(cx, |v, _| v.viewport);
    assert!((after.time_at_x(f64::from(bounds.size.width) / 2.0) - 50.0).abs() < 0.01);
    assert!(after.start_seconds > 0.0);
    cx.update(|window, cx| {
        window.dispatch_event(
            ScrollWheelEvent {
                position,
                delta: ScrollDelta::Pixels(point(px(-100.0), px(0.0))),
                ..Default::default()
            }
            .to_platform_input(),
            cx,
        );
        window.render_frame(cx);
    });
    assert!(view.read_with(cx, |v, _| v.viewport.start_seconds) > after.start_seconds);
}

#[gpui_kit::test]
fn pinch_keeps_anchor_through_incremental_zoom(cx: &mut TestAppContext) {
    let (view, cx, bounds) = setup(cx);
    let source = view.read_with(cx, |v, _| v.sources.original_source().cloned().unwrap());
    let anchor = bounds.size.width / 4.0;
    let position = point(bounds.origin.x + anchor, bounds.origin.y + px(12.0));
    let fit_scale = f64::from(bounds.size.width) / 100.0;
    for (phase, delta, scale) in [
        (TouchPhase::Started, 0.5, 1.5),
        (TouchPhase::Moved, 1.0, 3.0),
        (TouchPhase::Ended, -0.5, 1.5),
    ] {
        dispatch_pinch(cx, position, delta, phase);
        view.read_with(cx, |v, _| {
            assert!((v.viewport.pixels_per_second - fit_scale * scale).abs() < 0.001);
            assert!((v.viewport.time_at_x(f64::from(anchor)) - 25.0).abs() < 0.001);
            assert!(std::sync::Arc::ptr_eq(
                &source,
                v.sources.original_source().unwrap()
            ));
            assert_eq!(v.preview_seconds, 0.0);
        });
    }
}

#[gpui_kit::test]
fn pinch_clamps_zoom_and_ignores_invalid_deltas(cx: &mut TestAppContext) {
    let (view, cx, bounds) = setup(cx);
    dispatch_pinch(cx, bounds.center(), f32::MAX, TouchPhase::Moved);
    assert_eq!(
        view.read_with(cx, |v, _| v.viewport.pixels_per_second),
        4096.0
    );
    let before = view.read_with(cx, |v, _| v.viewport);
    for delta in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, -1.0, -2.0, 0.0] {
        dispatch_pinch(cx, bounds.center(), delta, TouchPhase::Moved);
        view.read_with(cx, |v, _| {
            assert_eq!(v.viewport.pixels_per_second, before.pixels_per_second);
            assert_eq!(v.viewport.start_seconds, before.start_seconds);
        });
    }
    dispatch_pinch(cx, bounds.center(), -0.99999, TouchPhase::Moved);
    view.read_with(cx, |v, _| {
        assert_eq!(
            v.viewport.pixels_per_second,
            f64::from(bounds.size.width) / 100.0
        );
        assert_eq!(v.viewport.start_seconds, 0.0);
    });
}

#[gpui_kit::test]
fn pinch_only_zooms_over_a_loaded_timeline(cx: &mut TestAppContext) {
    let (view, cx, bounds) = setup(cx);
    let before = view.read_with(cx, |v, _| v.viewport.pixels_per_second);
    dispatch_pinch(cx, point(px(50.0), px(20.0)), 1.0, TouchPhase::Moved);
    assert_eq!(
        view.read_with(cx, |v, _| v.viewport.pixels_per_second),
        before
    );
    view.update(cx, |v, cx| {
        v.sources = Default::default();
        cx.notify();
    });
    dispatch_pinch(cx, bounds.center(), 1.0, TouchPhase::Moved);
    assert_eq!(
        view.read_with(cx, |v, _| v.viewport.pixels_per_second),
        before
    );
}

#[gpui_kit::test]
fn controls_have_names_keyboard_focus_and_fit_works(cx: &mut TestAppContext) {
    let (view, cx, bounds) = setup(cx);
    view.update(cx, |v, _| {
        v.viewport.zoom(4.0, 0.0, f64::from(bounds.size.width))
    });
    cx.update(|window, cx| {
        window.render_frame(cx);
        assert_eq!(window.find("import").label(), Some("Import Audio"));
        assert_eq!(window.find("fit").label(), Some("Fit waveform"));
        assert_eq!(window.find("zoom-in").label(), Some("Zoom in"));
        let before = view.read(cx).viewport.pixels_per_second;
        window.click("zoom-in", cx);
        assert_eq!(view.read(cx).viewport.pixels_per_second, before * 2.0);
        window.blur(cx);
        window.focus_next(cx);
        window.render_frame(cx);
        assert_eq!(window.find("import").focused(), Some(true));
        window.click("fit", cx);
    });
    assert_eq!(view.read_with(cx, |v, _| v.viewport.start_seconds), 0.0);
    assert!(
        (view.read_with(cx, |v, _| v.viewport.pixels_per_second)
            - f64::from(bounds.size.width) / 100.0)
            .abs()
            < 0.01
    );
}
