use super::*;
use crate::app::workspace::Menu;
use crate::layers::LayerId;
use crate::layers::LayerLayout;

#[gpui_kit::test]
fn sidebar_rows_match_timeline_geometry_after_resize_collapse_and_reorder(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    for size in [(1200.0, 740.0), (820.0, 460.0)] {
        cx.simulate_resize(gpui_kit::size(px(size.0), px(size.1)));
        for collapsed in [false, true] {
            view.update(cx, |v, cx| {
                v.layers.test_records_mut()[0].header.collapsed = collapsed;
                v.layers.selected = LayerId::Events;
                v.layers.move_selected(-1);
                cx.notify();
            });
            cx.run_until_parked();
            let rows = view.read_with(cx, |v, _| {
                v.layers.rows(f32::from(v.timeline_bounds.size.height))
            });
            cx.update(|window, _| {
                for row in rows {
                    let header = window
                        .find(format!("layer-{}", row.layer.id.key()))
                        .bounds();
                    let lane = window
                        .find(if row.layer.id == LayerId::Annotations {
                            "cue-lane".to_owned()
                        } else {
                            format!("lane-{}", row.layer.id.key())
                        })
                        .bounds();
                    assert_eq!(header.top(), lane.top(), "{:?}", row.layer.id);
                    assert_eq!(header.size.height, lane.size.height, "{:?}", row.layer.id);
                }
            });
        }
    }
}

#[gpui_kit::test]
fn layer_hiding_collapse_and_reorder_remove_edit_targets_and_fit_minimum_window(
    cx: &mut TestAppContext,
) {
    let (view, cx, _) = setup(cx);
    cx.simulate_resize(gpui_kit::size(px(820.0), px(460.0)));
    cx.update(|window, cx| view.update(cx, |v, cx| v.select_layer(LayerId::Beats, window, cx)));
    cx.run_until_parked();
    let (from, to) = cx.update(|window, _| {
        (
            window.find("drag-layer-beats").bounds().center(),
            window.find("layer-audio").bounds().origin + point(px(16.0), px(1.0)),
        )
    });
    cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_move(to, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::default());
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        assert_eq!(v.layers.records()[0].id, LayerId::Audio)
    });
    cx.update(|window, cx| {
        view.update(cx, |v, cx| v.select_layer(LayerId::Annotations, window, cx))
    });
    cx.run_until_parked();
    cx.update(|window, cx| window.click("visible-annotations", cx));
    cx.run_until_parked();
    assert!(!view.read_with(cx, |v, _| { v.layers.expanded(LayerId::Annotations) }));
    cx.update(|window, cx| view.update(cx, |v, cx| v.select_layer(LayerId::Audio, window, cx)));
    cx.run_until_parked();
    cx.update(|window, cx| window.click("collapse-audio", cx));
    cx.run_until_parked();
    assert!(!view.read_with(cx, |v, _| v.layers.expanded(LayerId::Audio)));
    cx.update(|window, _| {
        let inspector = window.find("layer-inspector").bounds();
        for id in ["layer-audio", "lane-audio"] {
            let bounds = window.find(id).bounds();
            assert!(bounds.bottom() <= inspector.top(), "{id} {bounds:?}");
        }
    });
    cx.update(|window, _| assert!(window.try_find("layer-annotations").is_none()));
    cx.update(|window, cx| window.click("hidden-layers", cx));
    cx.update(|window, cx| window.click("show-layer-annotations", cx));
    cx.update(|window, cx| window.click("add-point", cx));
    cx.run_until_parked();
    assert!(view.read_with(cx, |v, _| {
        v.layers.expanded(LayerId::Annotations)
            && v.layers
                .active_cues()
                .unwrap()
                .selected()
                .unwrap()
                .is_point()
    }));
    let p = cue_point(&view, cx, 0.0);
    cx.simulate_mouse_down(p, MouseButton::Left, Modifiers::default());
    let moved = point(p.x + px(12.0), p.y);
    cx.simulate_mouse_move(moved, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_up(moved, MouseButton::Left, Modifiers::default());
    view.read_with(cx, |v, _| {
        assert!(
            v.layers
                .active_cues()
                .unwrap()
                .selected()
                .unwrap()
                .is_point()
        )
    });
}

#[gpui_kit::test]
fn hidden_layer_menu_restores_with_keyboard_and_escape_keeps_transport_local(
    cx: &mut TestAppContext,
) {
    let (view, cx, _) = setup(cx);
    view.update(cx, |v, _| {
        v.playback =
            autolight_playback::Playback::offline(v.sources.original_source().cloned().unwrap());
    });
    cx.update(|window, cx| window.click("visible-beats", cx));
    cx.update(|window, cx| window.click("hidden-layers", cx));
    cx.run_until_parked();
    view.read_with(cx, |v, _| assert!(v.menus.root == Some(Menu::HiddenLayers)));
    cx.simulate_keystrokes("c backspace escape");
    view.read_with(cx, |v, _| {
        assert!(v.menus.root != Some(Menu::HiddenLayers));
        assert!(v.layers.active_cues().unwrap().items().is_empty());
        assert!(!v.playback.desired().playing);
    });
    cx.update(|window, cx| window.click("hidden-layers", cx));
    cx.run_until_parked();
    cx.update(|window, cx| {
        for _ in 0..48 {
            window.focus_next(cx);
            window.render_frame(cx);
            if window.find("show-layer-beats").focused() == Some(true) {
                break;
            }
        }
        assert_eq!(window.find("show-layer-beats").focused(), Some(true));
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
        assert!(v.layers.expanded(LayerId::Beats));
        assert_eq!(v.layers.selected, LayerId::Beats);
        assert!(v.menus.root != Some(Menu::HiddenLayers));
        assert!(!v.playback.desired().playing);
    });
}

#[gpui_kit::test]
fn layer_grips_resize_and_reorder_without_changing_song_state(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    let (grip, before) = cx.update(|window, _| {
        assert!(
            window.try_find("resize-layer-beats").is_some(),
            "Every lane needs a resize grip"
        );
        (
            window.find("resize-layer-beats").bounds().center(),
            window.find("layer-beats").bounds(),
        )
    });
    let unchanged = view.read_with(cx, |v, _| {
        (v.preview_seconds, v.viewport, v.playback.desired().revision)
    });
    cx.simulate_mouse_down(grip, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_move(
        point(grip.x, grip.y + px(40.0)),
        MouseButton::Left,
        Modifiers::default(),
    );
    cx.simulate_mouse_up(
        point(grip.x, grip.y + px(40.0)),
        MouseButton::Left,
        Modifiers::default(),
    );
    cx.update(|window, _| {
        let header = window.find("layer-beats").bounds();
        let lane = window.find("lane-beats").bounds();
        assert_eq!(header.size.height, before.size.height + px(40.0));
        assert_eq!(header.top(), lane.top());
        assert_eq!(header.size.height, lane.size.height);
    });
    let (from, to) = cx.update(|window, _| {
        (
            window.find("drag-layer-beats").bounds().center(),
            window.find("layer-audio").bounds().origin + point(px(16.0), px(10.0)),
        )
    });
    cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_move(to, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::default());
    view.read_with(cx, |v, _| {
        assert_eq!(v.layers.records()[0].id, LayerId::Audio);
        assert_eq!(v.preview_seconds, unchanged.0);
        assert_eq!(v.viewport.pixels_per_second, unchanged.1.pixels_per_second);
        assert_eq!(v.viewport.start_seconds, unchanged.1.start_seconds);
        assert_eq!(v.playback.desired().revision, unchanged.2);
    });
}

#[gpui_kit::test]
fn layer_resize_cancel_scroll_alignment_and_outside_release(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    let grip = cx.update(|window, _| window.find("resize-layer-audio").bounds().center());
    let height = cx.update(|window, _| window.find("layer-audio").bounds().size.height);
    cx.simulate_mouse_down(grip, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_move(
        point(grip.x, grip.y + px(100.0)),
        MouseButton::Left,
        Modifiers::default(),
    );
    cx.simulate_keystrokes("escape");
    cx.update(|window, _| assert_eq!(window.find("layer-audio").bounds().size.height, height));
    cx.simulate_mouse_up(grip, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_down(grip, MouseButton::Left, Modifiers::default());
    let outside = point(grip.x, px(900.0));
    cx.simulate_mouse_move(outside, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_up(outside, MouseButton::Left, Modifiers::default());
    view.read_with(cx, |v, _| assert!(v.layer_edit.is_none()));
    cx.update(|window, cx| {
        window.dispatch_event(
            gpui_kit::ScrollWheelEvent {
                position: point(grip.x, grip.y),
                delta: ScrollDelta::Pixels(point(px(0.0), px(-500.0))),
                modifiers: Modifiers::default(),
                touch_phase: TouchPhase::Moved,
            }
            .to_platform_input(),
            cx,
        )
    });
    cx.run_until_parked();
    view.read_with(cx, |v, _| assert!(v.layer_offset > 0.0));
    cx.update(|window, _| {
        for id in ["beats", "downbeats", "events", "onset-strength"] {
            let left = window.find(format!("layer-{id}")).bounds();
            let right = window.find(format!("lane-{id}")).bounds();
            assert_eq!(left.top(), right.top());
            assert_eq!(left.size.height, right.size.height);
        }
    });
}
