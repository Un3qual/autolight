use super::*;

#[gpui_kit::test]
fn eq_ui_popup_fits_visible_parameters(cx: &mut TestAppContext) {
    use gpui_kit::px;
    let (view, cx, _) = setup(cx);
    let (_dir, id) = add(&view, cx);
    for kind in [
        BandKind::Notch,
        BandKind::BandPass,
        BandKind::HighPass,
        BandKind::LowPass,
        BandKind::Bell,
        BandKind::LowShelf,
        BandKind::HighShelf,
        BandKind::TiltShelf,
    ] {
        cx.update(|w, cx| {
            view.update(cx, |v, cx| {
                v.choose_eq_settings(id, Some(kind), None, false, w, cx)
            });
        });
        cx.run_until_parked();
        cx.update(|w, cx| {
            w.render_frame(cx);
            let popup = w.find("eq-band-popup").bounds();
            let last = if kind.is_cut() {
                "eq-slope-select"
            } else {
                "eq-q-value"
            };
            let control = w.find(last).bounds();
            assert!(popup.contains(&control.origin) && popup.contains(&control.bottom_right()));
            let bottom_gap = popup.bottom() - control.bottom();
            assert!(
                bottom_gap >= px(6.0) && bottom_gap <= px(15.0),
                "{kind:?} leaves unused space below its last control: {bottom_gap:?}"
            );
        });
    }
}

#[gpui_kit::test]
fn eq_ui_band_popup_is_inside_window_and_can_be_dismissed(cx: &mut TestAppContext) {
    use gpui_kit::{px, size};
    let (view, cx, _) = setup(cx);
    let (_dir, id) = add(&view, cx);
    cx.simulate_resize(size(px(820.0), px(460.0)));
    cx.update(|w, cx| {
        view.update(cx, |v, cx| v.add_eq_band(id, BandKind::Bell, w, cx));
        w.render_frame(cx);
        let popup = w.find("eq-band-popup").bounds();
        assert!(popup.left() >= px(0.0) && popup.right() <= px(820.0));
        assert!(popup.top() >= px(0.0) && popup.bottom() <= px(460.0));
        assert!(!popup.intersects(&w.find("eq-routing").bounds()));
        for name in [
            "eq-frequency-value",
            "eq-gain-value",
            "eq-q-value",
            "eq-band-type",
            "eq-bypass-band",
            "eq-remove-band",
        ] {
            let b = w.find(name).bounds();
            assert!(
                popup.contains(&b.origin) && popup.contains(&b.bottom_right()),
                "{name} {b:?}"
            );
        }
        w.click("eq-close-popup", cx);
    });
    cx.run_until_parked();
    cx.update(|w, cx| {
        w.render_frame(cx);
        assert!(w.try_find("eq-band-popup").is_none());
        w.click("eq-handle-3", cx);
    });
    cx.run_until_parked();
    cx.update(|w, cx| {
        w.render_frame(cx);
        assert!(w.try_find("eq-band-popup").is_some());
    });
}

#[gpui_kit::test]
fn eq_ui_popup_readouts_are_compact_but_exact_entry_keeps_full_precision(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    let (_dir, id) = add(&view, cx);
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            v.add_eq_band(id, BandKind::Bell, w, cx);
            let mut b = v.layers.eq(id).unwrap().bands[2];
            b.frequency_millihz = 2761007;
            b.gain_millidb = 12906;
            v.edit_eq_band(id, b, true, w, cx).unwrap();
        })
    });
    cx.run_until_parked();
    cx.update(|w, cx| {
        w.render_frame(cx);
        assert_eq!(w.find("eq-frequency-value").label(), Some("2761 Hz"));
        assert_eq!(w.find("eq-gain-value").label(), Some("12.9 dB"));
        w.double_click("eq-frequency-value", cx);
    });
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        assert_eq!(v.layers.eq(id).unwrap().bands[2].frequency_millihz, 2761007)
    });
}

#[gpui_kit::test]
fn eq_ui_popup_readout_drag_stays_under_pointer_until_release(cx: &mut TestAppContext) {
    use gpui_kit::{Modifiers, MouseButton, point};
    let (view, cx, _) = setup(cx);
    let (_dir, id) = add(&view, cx);
    cx.update(|w, cx| view.update(cx, |v, cx| v.add_eq_band(id, BandKind::Bell, w, cx)));
    cx.run_until_parked();
    let (popup, readout) = cx.update(|w, cx| {
        w.render_frame(cx);
        (
            w.find("eq-band-popup").bounds(),
            w.find("eq-gain-value").bounds(),
        )
    });
    let start = readout.center();
    let end = point(start.x, start.y - gpui_kit::px(60.0));
    let before = view.read_with(cx, |v, _| v.layers.eq(id).unwrap().bands[2].gain_millidb);
    cx.simulate_mouse_down(start, MouseButton::Left, Modifiers::default());
    // Native input renders between presses and moves, unlike a batched test drag.
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        assert_eq!(v.layers.eq(id).unwrap().bands[2].gain_millidb, before);
    });
    cx.update(|w, cx| {
        w.render_frame(cx);
        assert_eq!(w.find("eq-band-popup").bounds(), popup);
        assert_eq!(w.find("eq-gain-value").bounds(), readout);
    });
    cx.simulate_mouse_move(end, MouseButton::Left, Modifiers::default());
    cx.run_until_parked();
    cx.update(|w, cx| {
        w.render_frame(cx);
        assert_eq!(w.find("eq-band-popup").bounds(), popup);
        assert_eq!(w.find("eq-gain-value").bounds(), readout);
    });
    // Repeated native moves at the same position must not accumulate changes.
    cx.simulate_mouse_move(end, MouseButton::Left, Modifiers::default());
    cx.run_until_parked();
    let gain = view.read_with(cx, |v, _| {
        let gain = v.layers.eq(id).unwrap().bands[2].gain_millidb;
        assert!(gain > before, "Vertical drag must raise gain");
        gain
    });
    cx.simulate_mouse_move(end, MouseButton::Left, Modifiers::default());
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        assert_eq!(v.layers.eq(id).unwrap().bands[2].gain_millidb, gain)
    });
    cx.simulate_mouse_up(end, MouseButton::Left, Modifiers::default());
    cx.run_until_parked();
    view.read_with(cx, |v, cx| {
        assert!(!v.filter_editor(id).unwrap().gesture_active(cx))
    });
    cx.update(|w, cx| {
        w.render_frame(cx);
        assert_ne!(w.find("eq-band-popup").bounds(), popup);
    });
    cx.update(|w, cx| view.update(cx, |v, cx| v.undo_cue(&UndoCue, w, cx)));
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        assert_eq!(v.layers.eq(id).unwrap().bands[2].gain_millidb, before);
    });
    cx.update(|w, cx| view.update(cx, |v, cx| v.redo_cue(&RedoCue, w, cx)));
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        assert_eq!(v.layers.eq(id).unwrap().bands[2].gain_millidb, gain);
    });
}

#[gpui_kit::test]
fn eq_ui_non_gesture_slider_updates_do_not_pin_popup(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    let (_dir, id) = add(&view, cx);
    cx.update(|w, cx| w.click("eq-handle-2", cx));
    cx.run_until_parked();
    let popup = cx.update(|w, cx| {
        w.render_frame(cx);
        w.find("eq-band-popup").bounds()
    });
    // GPUI accessibility updates notify via set_value, without Change/Release.
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            v.filter_editor(id)
                .unwrap()
                .frequency
                .state
                .update(cx, |s, cx| s.set_value(20000.0, w, cx));
        })
    });
    cx.run_until_parked();
    view.read_with(cx, |v, cx| {
        assert_eq!(
            v.layers.eq(id).unwrap().bands[1].frequency_millihz,
            20000000
        );
        assert!(!v.filter_editor(id).unwrap().gesture_active(cx));
    });
    cx.update(|w, cx| {
        w.render_frame(cx);
        assert_ne!(w.find("eq-band-popup").bounds(), popup);
    });
}

#[gpui_kit::test]
fn eq_ui_compact_popup_keeps_other_handles_clickable(cx: &mut TestAppContext) {
    use gpui_kit::{px, size};
    let (view, cx, _) = setup(cx);
    let (_dir, id) = add(&view, cx);
    cx.simulate_resize(size(px(820.0), px(460.0)));
    cx.update(|w, cx| {
        w.render_frame(cx);
        let popup = w.find("eq-band-popup").bounds();
        let other = w.find("eq-handle-2").bounds().center();
        assert!(
            !popup.contains(&other),
            "popup {popup:?} covers second handle {other:?}"
        );
        w.click("eq-handle-2", cx);
    });
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        assert_eq!(
            v.filter_editor(id).unwrap().popup.selected(),
            Some(crate::processing::eq::settings::BandId(2))
        )
    });
}

#[gpui_kit::test]
fn eq_ui_hover_opens_nearest_band_and_click_pins_it(cx: &mut TestAppContext) {
    use gpui_kit::{MouseMoveEvent, point, px};
    let (view, cx, _) = setup(cx);
    let (_dir, id) = add(&view, cx);
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            let mut band = v.layers.eq(id).unwrap().bands[1];
            band.frequency_millihz = 45000;
            v.edit_eq_band(id, band, true, w, cx).unwrap();
        });
        w.render_frame(cx);
        w.click("eq-close-popup", cx);
    });
    cx.run_until_parked();
    let target = cx.update(|w, cx| {
        w.render_frame(cx);
        let handle = w.find("eq-handle-2").bounds().center();
        let target = point(handle.x + px(7.0), handle.y - px(9.0));
        w.dispatch_event(
            gpui_kit::PlatformInput::MouseMove(MouseMoveEvent {
                position: target,
                ..Default::default()
            }),
            cx,
        );
        target
    });
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        assert!(
            v.filter_editor(id).unwrap().popup.is_open(),
            "Hover near handle should open controls"
        );
        assert_eq!(
            v.filter_editor(id).unwrap().popup.selected(),
            Some(crate::processing::eq::settings::BandId(2))
        );
    });
    let controls = cx.update(|w, cx| {
        w.render_frame(cx);
        w.find("eq-band-popup").bounds().center()
    });
    for step in 1..=20 {
        let position = target + (controls - target) * (step as f32 / 20.0);
        cx.update(|w, cx| {
            w.dispatch_event(
                gpui_kit::PlatformInput::MouseMove(MouseMoveEvent {
                    position,
                    ..Default::default()
                }),
                cx,
            );
        });
        cx.run_until_parked();
        view.read_with(cx, |v, _| {
            assert!(
                v.filter_editor(id).unwrap().popup.is_open(),
                "Controls must stay open on the way to the popup"
            )
        });
    }
    cx.update(|w, cx| {
        w.render_frame(cx);
        w.click("eq-handle-1", cx);
    });
    cx.run_until_parked();
    cx.update(|w, cx| {
        w.dispatch_event(
            gpui_kit::PlatformInput::MouseMove(MouseMoveEvent {
                position: target,
                ..Default::default()
            }),
            cx,
        )
    });
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        assert_eq!(
            v.filter_editor(id).unwrap().popup.selected(),
            Some(crate::processing::eq::settings::BandId(1))
        );
        assert!(v.filter_editor(id).unwrap().popup.is_open());
    });
    let empty = cx.update(|w, cx| {
        w.render_frame(cx);
        let graph = w.find("eq-plot").bounds();
        point(graph.center().x, graph.top() + px(3.0))
    });
    cx.simulate_mouse_down(empty, gpui_kit::MouseButton::Left, Default::default());
    cx.simulate_mouse_up(empty, gpui_kit::MouseButton::Left, Default::default());
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        assert!(!v.filter_editor(id).unwrap().popup.is_open())
    });
}

#[gpui_kit::test]
fn eq_ui_readout_fine_drag_live_revision_exact_entry_and_escape(cx: &mut TestAppContext) {
    use gpui_kit::{Modifiers, MouseButton, point, px};
    let (view, cx, _) = setup(cx);
    let (_dir, id) = add(&view, cx);
    let revision = cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            v.add_eq_band(id, BandKind::Bell, w, cx);
            v.playback = autolight_playback::Playback::offline(
                v.sources.original_source().cloned().unwrap(),
            );
            v.listen_to(AudioInput::Layer(id), cx);
            v.record_history(cx);
            v.playback.desired().eq_revision()
        })
    });
    cx.run_until_parked();
    let start = cx.update(|w, cx| {
        w.render_frame(cx);
        w.find("eq-q-value").bounds().center()
    });
    let end = point(start.x, start.y - px(48.0));
    cx.simulate_mouse_down(start, MouseButton::Left, Modifiers::default());
    cx.run_until_parked();
    cx.simulate_mouse_move(
        end,
        MouseButton::Left,
        Modifiers {
            shift: true,
            ..Default::default()
        },
    );
    cx.run_until_parked();
    view.read_with(cx, |v, cx| {
        let q = v.filter_editor(id).unwrap().q.value(cx);
        assert!(
            q > 1.0 && q < 1.1,
            "Shift drag should make a fine logarithmic adjustment: {q}"
        );
        assert!(
            v.playback.desired().eq_revision() > revision,
            "Live EQ must update before release"
        );
        assert!(v.filter_editor(id).unwrap().gesture_active(cx));
    });
    cx.simulate_mouse_up(end, MouseButton::Left, Modifiers::default());
    cx.run_until_parked();
    cx.update(|w, cx| view.update(cx, |v, cx| v.undo_cue(&UndoCue, w, cx)));
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        assert_eq!(v.layers.eq(id).unwrap().bands[2].q_milli, 1000)
    });
    for (name, number) in [("eq-q-value", "1.234"), ("eq-gain-value", "-3.5")] {
        cx.update(|w, cx| {
            w.render_frame(cx);
            w.double_click(name, cx);
        });
        cx.simulate_keystrokes("cmd-a");
        cx.simulate_input(number);
        cx.simulate_keystrokes("enter");
        cx.run_until_parked();
    }
    view.read_with(cx, |v, _| {
        let band = v.layers.eq(id).unwrap().bands[2];
        assert_eq!(band.q_milli, 1234);
        assert_eq!(band.gain_millidb, -3500);
    });
    let start = cx.update(|w, cx| {
        w.render_frame(cx);
        w.find("eq-gain-value").bounds().center()
    });
    let end = point(start.x, start.y - px(180.0));
    cx.simulate_mouse_down(start, MouseButton::Left, Modifiers::default());
    cx.run_until_parked();
    cx.simulate_mouse_move(end, MouseButton::Left, Modifiers::default());
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        assert!(v.layers.eq(id).unwrap().bands[2].gain_millidb > -3500)
    });
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    cx.simulate_mouse_up(end, MouseButton::Left, Modifiers::default());
    cx.run_until_parked();
    view.read_with(cx, |v, cx| {
        assert_eq!(v.layers.eq(id).unwrap().bands[2].gain_millidb, -3500);
        assert!(!v.filter_editor(id).unwrap().gesture_active(cx));
        assert!(v.filter_editor(id).unwrap().popup.anchor.is_none());
    });
}

#[gpui_kit::test]
fn eq_ui_readout_drag_releases_on_window_deactivation(cx: &mut TestAppContext) {
    use gpui_kit::{Modifiers, MouseButton, point, px};
    let (view, cx, _) = setup(cx);
    let (_dir, id) = add(&view, cx);
    cx.update(|w, cx| {
        w.activate_window();
        view.update(cx, |v, cx| v.add_eq_band(id, BandKind::Bell, w, cx));
    });
    cx.run_until_parked();
    let start = cx.update(|w, cx| {
        w.render_frame(cx);
        w.find("eq-frequency-value").bounds().center()
    });
    let end = point(start.x, start.y - px(80.0));
    cx.simulate_mouse_down(start, MouseButton::Left, Modifiers::default());
    cx.run_until_parked();
    cx.simulate_mouse_move(end, MouseButton::Left, Modifiers::default());
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        assert!(v.layers.eq(id).unwrap().bands[2].frequency_millihz > 1000000)
    });
    cx.deactivate_window();
    cx.run_until_parked();
    view.read_with(cx, |v, cx| {
        assert!(!v.filter_editor(id).unwrap().gesture_active(cx));
        assert!(v.filter_editor(id).unwrap().popup.anchor.is_none());
    });
    cx.update(|w, cx| view.update(cx, |v, cx| v.undo_cue(&UndoCue, w, cx)));
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        assert_eq!(v.layers.eq(id).unwrap().bands[2].frequency_millihz, 1000000)
    });
}

#[gpui_kit::test]
fn eq_ui_popup_outside_click_dismisses_without_consuming_toolbar_action(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    let (_dir, id) = add(&view, cx);
    cx.update(|w, cx| {
        w.render_frame(cx);
        w.click("eq-handle-1", cx);
        w.click("eq-band-type", cx);
    });
    cx.run_until_parked();
    cx.update(|w, cx| w.click("eq-kind-Bell", cx));
    cx.run_until_parked();
    cx.update(|w, cx| {
        w.render_frame(cx);
        assert!(
            w.try_find("eq-band-popup").is_some(),
            "Type menu is part of the popup"
        );
        w.click("grid-toggle", cx);
    });
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        assert!(v.grid_visible, "Outside click still activates the toolbar");
        assert!(
            !v.filter_editor(id).unwrap().popup.is_open(),
            "Toolbar click dismisses the popup"
        );
    });
    cx.update(|w, cx| {
        w.render_frame(cx);
        w.click("eq-handle-1", cx);
        w.click("eq-band-type", cx);
    });
    cx.run_until_parked();
    cx.update(|w, cx| w.click("grid-toggle", cx));
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        assert!(!v.grid_visible);
        assert!(!v.filter_editor(id).unwrap().popup.is_open());
        assert!(
            !v.filter_editor(id).unwrap().popup.kind_open(),
            "Outside click dismisses both nested popups"
        );
    });
}

#[gpui_kit::test]
fn eq_ui_popup_follows_handle_drag_beyond_plot_edges(cx: &mut TestAppContext) {
    use gpui_kit::{Modifiers, MouseButton, point, px, size};
    let (view, cx, _) = setup(cx);
    let (_dir, id) = add(&view, cx);
    cx.simulate_resize(size(px(820.0), px(460.0)));
    cx.update(|w, cx| view.update(cx, |v, cx| v.add_eq_band(id, BandKind::Bell, w, cx)));
    cx.run_until_parked();
    let (handle, before) = cx.update(|w, cx| {
        w.render_frame(cx);
        let popup = w.find("eq-band-popup").bounds();
        let plot = w.find("eq-plot").bounds();
        assert!(
            popup.top() < plot.top() || popup.bottom() > plot.bottom(),
            "Short graph must allow popup outside: {plot:?}, {popup:?}"
        );
        assert!(popup.left() >= px(0.0) && popup.right() <= px(820.0));
        assert!(popup.top() >= px(0.0) && popup.bottom() <= px(460.0));
        assert!(!popup.intersects(&w.find("eq-routing").bounds()));
        (w.find("eq-handle-3").bounds().center(), popup)
    });
    cx.simulate_mouse_down(handle, MouseButton::Left, Modifiers::default());
    let delta = point(px(35.0), px(-8.0));
    cx.simulate_mouse_move(handle + delta, MouseButton::Left, Modifiers::default());
    cx.run_until_parked();
    cx.update(|w, cx| {
        w.render_frame(cx);
        let popup = w.find("eq-band-popup").bounds();
        assert!(
            (popup.left() - before.left() - delta.x).abs() < px(1.0),
            "Popup follows horizontal movement"
        );
        assert!(
            (popup.top() - before.top() - delta.y).abs() < px(1.0),
            "Popup follows vertical movement"
        );
    });
    cx.simulate_mouse_up(handle + delta, MouseButton::Left, Modifiers::default());
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        assert!(!v.filter_editor(id).unwrap().graph_dragging())
    });
}

#[gpui_kit::test]
fn eq_ui_inspector_changes_keep_row_geometry_and_scroll_reaches_bottom(cx: &mut TestAppContext) {
    use gpui_kit::{px, size};
    let (view, cx, _) = setup(cx);
    let (_dir, eq) = add(&view, cx);
    cx.simulate_resize(size(px(900.0), px(650.0)));
    let (timeline, audio) = cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            v.select_layer(LayerId::Audio, w, cx);
            v.layer_offset = 0.0;
            v.reveal_layer = None;
        });
        w.render_frame(cx);
        (
            view.read(cx).timeline_bounds,
            w.find("layer-audio").bounds(),
        )
    });
    for id in [
        LayerId::Energy,
        LayerId::Sections,
        eq,
        LayerId::Annotations,
        LayerId::Audio,
    ] {
        cx.update(|w, cx| {
            view.update(cx, |v, cx| {
                v.select_layer(id, w, cx);
                v.layer_offset = 0.0;
                v.reveal_layer = None;
            });
            w.render_frame(cx);
        });
        cx.run_until_parked();
        cx.update(|w, cx| {
            w.render_frame(cx);
            assert_eq!(
                view.read(cx).timeline_bounds,
                timeline,
                "Inspector cannot resize timeline"
            );
            assert_eq!(
                w.find("layer-audio").bounds().size,
                audio.size,
                "Inspector cannot resize rows"
            );
        });
    }
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            v.select_layer(eq, w, cx);
            v.reveal_layer = None;
        });
        w.render_frame(cx);
    });
    cx.run_until_parked();
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            v.layer_offset = v.layer_scroll_max();
            cx.notify();
        });
        w.render_frame(cx);
        let inspector = w.find("layer-inspector").bounds();
        assert!(
            view.read(cx).timeline_bounds.bottom() > inspector.top(),
            "Inspector overlays the timeline"
        );
        let last = view.read(cx).layer_rows().last().unwrap().layer.id;
        let row = w.find(format!("layer-{}", last.key())).bounds();
        assert!(
            row.bottom() <= inspector.top() + px(1.0),
            "Last row must scroll above inspector: {row:?}, {inspector:?}"
        );
    });
}

#[gpui_kit::test]
fn eq_ui_taller_inspector_reveals_lower_selected_row(cx: &mut TestAppContext) {
    use gpui_kit::{px, size};
    let (view, cx, _) = setup(cx);
    let (_dir, eq) = add(&view, cx);
    cx.simulate_resize(size(px(900.0), px(650.0)));
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            v.select_layer(LayerId::Audio, w, cx);
            v.layer_offset = 0.0;
        });
        w.render_frame(cx);
    });
    cx.run_until_parked();
    cx.update(|w, cx| view.update(cx, |v, cx| v.select_layer(eq, w, cx)));
    cx.run_until_parked();
    cx.update(|w, cx| {
        // Deliver the platform frames requested by measurement and row reveal.
        for _ in 0..2 {
            w.simulate_next_frame(cx);
            w.render_frame(cx);
        }
        let row = w.find(format!("layer-{}", eq.key())).bounds();
        let inspector = w.find("layer-inspector").bounds();
        assert!(
            row.bottom() <= inspector.top() + px(1.0),
            "Newly selected row must be revealed above its inspector: {row:?}, {inspector:?}"
        );
    });
}

#[gpui_kit::test]
fn eq_ui_popup_uses_content_height_during_manual_entry(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    let (_dir, id) = add(&view, cx);
    cx.update(|w, cx| view.update(cx, |v, cx| v.add_eq_band(id, BandKind::Bell, w, cx)));
    cx.run_until_parked();
    let height = cx.update(|w, cx| {
        w.render_frame(cx);
        let height = w.find("eq-band-popup").bounds().size.height;
        w.double_click("eq-q-value", cx);
        height
    });
    cx.run_until_parked();
    cx.update(|w, cx| {
        w.render_frame(cx);
        let popup = w.find("eq-band-popup").bounds();
        assert!(
            popup.size.height > height,
            "Editing must grow to fit the native input instead of overflowing"
        );
        assert!(popup.contains(&w.find("eq-q-input").bounds().bottom_right()));
    });
}

#[gpui_kit::test]
fn eq_ui_cut_handle_q_drag_moves_handle_and_retains_popup_attachment(cx: &mut TestAppContext) {
    use gpui_kit::{Modifiers, MouseButton, point, px, size};
    let (view, cx, _) = setup(cx);
    let (_dir, id) = add(&view, cx);
    cx.simulate_resize(size(px(1400.0), px(900.0)));
    for kind in [BandKind::LowPass, BandKind::HighPass] {
        cx.update(|w, cx| view.update(cx, |v, cx| v.add_eq_band(id, kind, w, cx)));
        cx.run_until_parked();
        let band = view.read_with(cx, |v, _| *v.layers.eq(id).unwrap().bands.last().unwrap());
        let (origin, popup) = cx.update(|w, cx| {
            w.render_frame(cx);
            (
                w.find(format!("eq-handle-{}", band.id.0)).bounds().center(),
                w.find("eq-band-popup").bounds(),
            )
        });
        let end = origin + point(px(0.0), px(-15.0));
        cx.simulate_mouse_down(origin, MouseButton::Left, Modifiers::default());
        cx.simulate_mouse_move(end, MouseButton::Left, Modifiers::default());
        cx.run_until_parked();
        let during = cx.update(|w, cx| {
            w.render_frame(cx);
            let handle = w.find(format!("eq-handle-{}", band.id.0)).bounds().center();
            assert!(
                (handle.y - end.y).abs() < px(1.0),
                "Cut handle must follow vertical drag: {origin:?} -> {handle:?}, expected {end:?}"
            );
            assert!((handle.x - origin.x).abs() < px(1.0));
            let moved = w.find("eq-band-popup").bounds();
            assert!((moved.top() - popup.top() + px(15.0)).abs() < px(1.0));
            assert!((moved.left() - popup.left()).abs() < px(1.0));
            moved
        });
        cx.simulate_mouse_up(end, MouseButton::Left, Modifiers::default());
        cx.run_until_parked();
        cx.update(|w, cx| {
            w.render_frame(cx);
            assert_eq!(
                w.find("eq-band-popup").bounds(),
                during,
                "Ending the drag must not choose another popup side"
            );
        });
    }
}

#[gpui_kit::test]
fn eq_ui_bell_popup_leaves_response_visible_on_selection(cx: &mut TestAppContext) {
    use gpui_kit::{px, size};
    let (view, cx, _) = setup(cx);
    let (_dir, id) = add(&view, cx);
    cx.update(|w, cx| view.update(cx, |v, cx| v.add_eq_band(id, BandKind::Bell, w, cx)));
    cx.run_until_parked();
    for (width, height, gain) in [
        (820.0, 460.0, -6000),
        (820.0, 460.0, 6000),
        (1200.0, 820.0, -12000),
        (1200.0, 820.0, 12000),
    ] {
        cx.simulate_resize(size(px(width), px(height)));
        cx.update(|w, cx| {
            view.update(cx, |v, cx| {
                let mut settings = (*v.layers.eq(id).unwrap()).clone();
                let mut band = *settings.bands.last().unwrap();
                band.gain_millidb = gain;
                *settings.bands.last_mut().unwrap() = band;
                v.filter_editor_mut(id).unwrap().popup.hide();
                v.request_frequency_filter(id, settings, true, cx).unwrap();
                v.select_eq_band(id, band.id, w, cx);
            });
        });
        cx.run_until_parked();
        cx.update(|w, cx| {
            w.render_frame(cx);
            let popup = w.find("eq-band-popup").bounds();
            let plot = w.find("eq-plot").bounds();
            let hidden = hidden_response_points(view.read(cx), id, plot, popup);
            assert_eq!(
                hidden, 0,
                "{width}x{height}, gain={gain}: {popup:?}, {plot:?}"
            );
        });
    }
}

#[gpui_kit::test]
fn eq_ui_bell_popup_leaves_response_visible_while_dragging_down(cx: &mut TestAppContext) {
    use gpui_kit::{Modifiers, MouseButton, point, px, size};
    let (view, cx, _) = setup(cx);
    let (_dir, id) = add(&view, cx);
    cx.simulate_resize(size(px(1200.0), px(820.0)));
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            v.add_eq_band(id, BandKind::Bell, w, cx);
        });
    });
    cx.run_until_parked();
    let from = cx.update(|w, cx| {
        w.render_frame(cx);
        w.find("eq-handle-3").bounds().center()
    });
    let to = from + point(px(0.0), px(30.0));
    cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_move(to, MouseButton::Left, Modifiers::default());
    cx.run_until_parked();
    let during = cx.update(|w, cx| {
        w.render_frame(cx);
        let popup = w.find("eq-band-popup").bounds();
        let plot = w.find("eq-plot").bounds();
        assert_eq!(
            hidden_response_points(view.read(cx), id, plot, popup),
            0,
            "{popup:?}, {plot:?}"
        );
        popup
    });
    cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::default());
    cx.run_until_parked();
    cx.update(|w, cx| {
        w.render_frame(cx);
        assert_eq!(
            w.find("eq-band-popup").bounds(),
            during,
            "Release must keep the attachment"
        );
    });
}

#[gpui_kit::test]
fn eq_ui_popup_keeps_position_across_q_edits(cx: &mut TestAppContext) {
    use gpui_kit::{Modifiers, MouseButton};
    let (view, cx, _) = setup(cx);
    let (_dir, id) = add(&view, cx);
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            v.add_eq_band(id, BandKind::Bell, w, cx);
            let mut settings = (*v.layers.eq(id).unwrap()).clone();
            let mut band = *settings.bands.last().unwrap();
            band.gain_millidb = 6000;
            settings.bands = vec![band];
            v.request_frequency_filter(id, settings, true, cx).unwrap();
            v.select_eq_band(id, band.id, w, cx);
        });
    });
    cx.run_until_parked();
    let before = cx.update(|w, cx| {
        w.render_frame(cx);
        w.find("eq-band-popup").bounds()
    });
    for q in [0.1, 0.2, 0.5, 1.0, 2.0, 5.0, 10.0, 20.0] {
        cx.update(|w, cx| {
            view.update(cx, |v, cx| {
                v.filter_editor(id)
                    .unwrap()
                    .q
                    .state
                    .update(cx, |s, cx| s.set_value(q, w, cx));
            });
        });
        cx.run_until_parked();
        cx.update(|w, cx| {
            w.render_frame(cx);
            assert_eq!(
                w.find("eq-band-popup").bounds(),
                before,
                "Q={q}: response changes must not re-select popup placement"
            );
        });
    }
    let handle = cx.update(|w, cx| {
        w.render_frame(cx);
        w.find("eq-handle-3").bounds().center()
    });
    cx.simulate_mouse_down(handle, MouseButton::Left, Modifiers::default());
    cx.run_until_parked();
    cx.simulate_mouse_up(handle, MouseButton::Left, Modifiers::default());
    cx.run_until_parked();
    cx.update(|w, cx| {
        w.render_frame(cx);
        assert_eq!(
            w.find("eq-band-popup").bounds(),
            before,
            "Starting another handle gesture must retain the attachment after Q edits"
        );
    });
}
