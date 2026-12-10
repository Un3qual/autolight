use crate::{app::workspace::Workspace, layers::LayerId, tests::support::setup};
use gpui_kit::{
    Entity, Modifiers, MouseButton, Pixels, Point, TestAppContext, VisualTestContext, point, px,
    test::TestWindowExt,
};

fn prepare(view: &Entity<Workspace>, cx: &mut VisualTestContext) {
    view.update(cx, |v, cx| {
        v.viewport.zoom(10.0, 0.0, v.width());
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
        let mut values = vec![0.0; 2000];
        values[25] = 1.0;
        values[35] = 0.2;
        values[45] = 0.8;
        crate::tests::support::install_event_scene(
            v,
            LayerId::Events,
            crate::tests::support::OnsetFixture {
                curve: std::sync::Arc::new(
                    crate::processing::onset_detection::dsp::Strength::new(values, 0.05, 100.0)
                        .unwrap(),
                ),
                events: vec![1.25, 1.75, 2.25],
                settings: crate::processing::event_detection::AdaptivePeakSettings::default(),
            },
        );
        cx.notify();
    });
    cx.run_until_parked();
}
fn location(
    view: &Entity<Workspace>,
    cx: &mut VisualTestContext,
    layer: LayerId,
    time: f64,
) -> Point<Pixels> {
    cx.update(|window, cx| {
        window.render_frame(cx);
        let row = window.find(format!("lane-{}", layer.key())).bounds();
        let viewport = view.read(cx).viewport;
        point(
            row.left() + px(((time - viewport.start_seconds) * viewport.pixels_per_second) as f32),
            if row.size.height < px(16.0) {
                row.top() + px(2.0)
            } else {
                row.center().y
            },
        )
    })
}
fn click(
    view: &Entity<Workspace>,
    cx: &mut VisualTestContext,
    layer: LayerId,
    time: f64,
    modifiers: Modifiers,
) {
    let p = location(view, cx, layer, time);
    cx.simulate_mouse_down(p, MouseButton::Left, modifiers);
    cx.simulate_mouse_up(p, MouseButton::Left, modifiers);
}

#[gpui_kit::test]
fn event_shift_click_toggle_and_additive_reverse_range_preserve_song_state(
    cx: &mut TestAppContext,
) {
    let (view, cx, _) = setup(cx);
    prepare(&view, cx);
    let before = view.read_with(cx, |v, _| {
        (
            v.preview_seconds,
            v.viewport,
            v.playback.desired().revision,
            v.grid,
        )
    });
    click(&view, cx, LayerId::Beats, 2.25, Modifiers::default());
    click(
        &view,
        cx,
        LayerId::Beats,
        1.25,
        Modifiers {
            shift: true,
            ..Modifiers::default()
        },
    );
    assert_eq!(
        view.read_with(cx, |v, _| v
            .event_selection()
            .unwrap()
            .indices()
            .collect::<Vec<_>>()),
        vec![0, 1, 2]
    );
    let command = Modifiers {
        platform: true,
        ..Modifiers::default()
    };
    click(&view, cx, LayerId::Beats, 1.75, command);
    assert_eq!(
        view.read_with(cx, |v, _| v
            .event_selection()
            .unwrap()
            .indices()
            .collect::<Vec<_>>()),
        vec![0, 2]
    );
    let from = location(&view, cx, LayerId::Beats, 1.9);
    let to = location(&view, cx, LayerId::Beats, 1.6);
    cx.simulate_mouse_down(from, MouseButton::Left, command);
    cx.simulate_mouse_move(to, MouseButton::Left, command);
    cx.simulate_mouse_up(to, MouseButton::Left, command);
    view.read_with(cx, |v, _| {
        assert_eq!(v.event_selection().unwrap().count(), 3);
        assert!(v.event_drag.is_none());
        assert_eq!(v.preview_seconds, before.0);
        assert_eq!(v.viewport.start_seconds, before.1.start_seconds);
        assert_eq!(v.viewport.pixels_per_second, before.1.pixels_per_second);
        assert_eq!(v.playback.desired().revision, before.2);
        assert_eq!(
            (v.grid.bpm, v.grid.first_beat),
            (before.3.bpm, before.3.first_beat)
        );
        assert!(!v.history.can_undo());
    });
}

#[gpui_kit::test]
fn event_region_escape_blur_and_outside_release_are_owned_by_selection(cx: &mut TestAppContext) {
    let (view, cx, bounds) = setup(cx);
    prepare(&view, cx);
    click(&view, cx, LayerId::Downbeats, 1.25, Modifiers::default());
    let before = view.read_with(cx, |v, _| v.layers.event.clone());
    let from = location(&view, cx, LayerId::Beats, 1.1);
    let to = location(&view, cx, LayerId::Beats, 2.4);
    for blur in [false, true] {
        cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::default());
        cx.simulate_mouse_move(to, MouseButton::Left, Modifiers::default());
        assert_eq!(
            view.read_with(cx, |v, _| v.event_selection().unwrap().count()),
            3
        );
        if blur {
            cx.update(|window, cx| {
                window.blur(cx);
                window.render_frame(cx);
            });
            cx.run_until_parked();
        } else {
            cx.simulate_keystrokes("escape");
        }
        cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::default());
        view.read_with(cx, |v, _| {
            assert_eq!(v.layers.event, before);
            assert_eq!(v.layers.selected, LayerId::Downbeats);
            assert!(v.event_drag.is_none());
        });
    }
    cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::default());
    let outside = point(bounds.right() + px(50.0), bounds.bottom() + px(30.0));
    cx.simulate_mouse_move(outside, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_up(outside, MouseButton::Left, Modifiers::default());
    view.read_with(cx, |v, _| {
        assert_eq!(v.event_selection().unwrap().count(), 3);
        assert!(v.event_drag.is_none());
        assert!(!v.cue_gesture_active() && !v.scrubbing && v.grid_drag.is_none());
    });
}

#[gpui_kit::test]
fn event_inspector_metadata_text_keys_and_controls_fit_minimum_window(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    cx.simulate_resize(gpui_kit::size(px(820.0), px(460.0)));
    prepare(&view, cx);
    view.update(cx, |v, cx| {
        v.layers
            .move_before(LayerId::OnsetStrength, Some(LayerId::Beats));
        v.show_added_layer(LayerId::Events);
        cx.notify();
    });
    cx.run_until_parked();
    view.update(cx, |v, cx| {
        v.layers.active_cues_mut().unwrap().add(4.0);
        v.playback =
            autolight_playback::Playback::offline(v.sources.original_source().cloned().unwrap());
        v.history_changed(cx);
    });
    click(&view, cx, LayerId::Events, 1.25, Modifiers::default());
    click(
        &view,
        cx,
        LayerId::Events,
        2.25,
        Modifiers {
            shift: true,
            ..Modifiers::default()
        },
    );
    assert_eq!(
        view.read_with(cx, |v, _| v.event_selection().unwrap().count()),
        3
    );
    cx.update(|window, _| {
        let inspector = window.find("layer-inspector").bounds();
        for id in [
            "event-options",
            "event-name",
            "event-color-Violet",
            "accept-event",
        ] {
            let bounds = window.find(id).bounds();
            assert!(
                bounds.left() >= inspector.left() && bounds.right() <= inspector.right(),
                "{id}: {bounds:?}"
            );
            assert!(
                bounds.top() >= inspector.top() && bounds.bottom() <= inspector.bottom(),
                "{id}"
            );
        }
    });
    cx.update(|window, cx| {
        view.update(cx, |v, cx| {
            v.label_editor(v.layers.selected)
                .unwrap()
                .name
                .update(cx, |s, cx| s.focus(window, cx))
        })
    });
    cx.simulate_input("Attack");
    cx.simulate_keystrokes("space backspace cmd-z");
    view.read_with(cx, |v, _| {
        assert_eq!(v.layers.active_cues().unwrap().items().len(), 1);
        assert!(!v.playback.desired().playing);
    });
    cx.update(|window, cx| {
        view.update(cx, |v, cx| {
            v.layers.test_record_mut(v.layers.selected).unwrap().label = "a".repeat(81);
            v.label_editor(v.layers.selected)
                .unwrap()
                .name
                .update(cx, |s, cx| s.set_value("a".repeat(81), window, cx))
        })
    });
    cx.run_until_parked();
    cx.simulate_keystrokes("enter");
    view.read_with(cx, |v, _| {
        assert!(v.label_editor(v.layers.selected).unwrap().error.is_some());
        assert_eq!(v.layers.active_cues().unwrap().items().len(), 1);
    });
    cx.update(|window, cx| {
        view.update(cx, |v, _cx| {
            v.layers.test_record_mut(v.layers.selected).unwrap().label = "  Attacks  ".into()
        });
        window.click("event-color-Coral", cx);
        window.click("accept-event", cx);
    });
    view.read_with(cx, |v, _| {
        assert_eq!(v.layers.active_cues().unwrap().items().len(), 4);
        for cue in &v.layers.active_cues().unwrap().items()[1..] {
            assert_eq!(cue.name, "Attacks");
            assert_eq!(cue.color, crate::annotations::cues::CueColor::Coral);
            assert_eq!(
                cue.provenance.as_ref().unwrap().settings,
                Some(
                    crate::processing::event_detection::AdaptivePeakSettings::default()
                        .description()
                        .into()
                )
            );
        }
    });
    cx.simulate_keystrokes("cmd-z");
    assert_eq!(
        view.read_with(cx, |v, _| v.layers.active_cues().unwrap().items().len()),
        1
    );
}

#[gpui_kit::test]
fn event_drag_holds_viewport_still_while_playback_clock_advances(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    prepare(&view, cx);
    view.update(cx, |v, _| {
        v.playback =
            autolight_playback::Playback::offline(v.sources.original_source().cloned().unwrap());
        v.playback.set_playing(true);
    });
    let from = location(&view, cx, LayerId::Beats, 1.1);
    cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::default());
    let before = view.read_with(cx, |v, _| v.viewport.start_seconds);
    view.update(cx, |v, _| {
        let desired = v.playback.desired();
        v.accept_audio(autolight_playback::Snapshot {
            revision: desired.revision,
            source_revision: desired.source_revision,
            seek_revision: desired.seek_revision,
            seconds: 50.0,
            playing: true,
            error: None,
        });
        assert_eq!(v.viewport.start_seconds, before);
        assert_eq!(v.preview_seconds, 50.0);
    });
    cx.simulate_mouse_up(from, MouseButton::Left, Modifiers::default());
}

#[gpui_kit::test]
fn event_output_replacement_during_drag_cannot_restore_stale_selection(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    view.update(cx, |v, _| {
        v.sources
            .set_original(0, crate::tests::support::readable_source());
    });
    prepare(&view, cx);
    click(&view, cx, LayerId::Events, 1.25, Modifiers::default());
    let from = location(&view, cx, LayerId::Events, 1.1);
    let to = location(&view, cx, LayerId::Events, 2.4);
    cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_move(to, MouseButton::Left, Modifiers::default());
    cx.update(|_, cx| view.update(cx, |v, cx| v.analyze_selected_events(cx)));
    cx.run_until_parked();
    cx.simulate_keystrokes("escape");
    cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::default());
    view.read_with(cx, |v, _| {
        assert_eq!(v.layers.events_result(&LayerId::Events).unwrap().run, 2);
        assert!(v.layers.event.is_none());
        assert!(v.event_drag.is_none());
        assert!(v.layers.active_cues().unwrap().items().is_empty());
    });
}

#[gpui_kit::test]
fn empty_additive_region_keeps_the_anchor_for_the_next_shift_click(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    prepare(&view, cx);
    let command = Modifiers {
        platform: true,
        ..Modifiers::default()
    };
    for (start, end) in [(3.0, 4.0), (0.1, 0.2)] {
        click(&view, cx, LayerId::Beats, 1.75, Modifiers::default());
        let from = location(&view, cx, LayerId::Beats, start);
        let to = location(&view, cx, LayerId::Beats, end);
        cx.simulate_mouse_down(from, MouseButton::Left, command);
        cx.simulate_mouse_move(to, MouseButton::Left, command);
        cx.simulate_mouse_up(to, MouseButton::Left, command);
        assert_eq!(
            view.read_with(cx, |v, _| v.selected_event()),
            Some((LayerId::Beats, 1.75))
        );
        click(
            &view,
            cx,
            LayerId::Beats,
            2.25,
            Modifiers {
                shift: true,
                ..Modifiers::default()
            },
        );
        assert_eq!(
            view.read_with(cx, |v, _| v
                .event_selection()
                .map(|s| s.indices().collect::<Vec<_>>())),
            Some(vec![1, 2])
        );
    }
}

#[gpui_kit::test]
fn bound_workspace_actions_cannot_interrupt_event_selection(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    prepare(&view, cx);
    cx.update(|window, cx| {
        view.update(cx, |v, cx| {
            v.record_history(cx);
            v.layers.active_cues_mut().unwrap().add(4.0);
            v.record_history(cx);
            v.layers.active_cues_mut().unwrap().add(8.0);
            v.undo_cue(&crate::app::workspace::UndoCue, window, cx);
            assert!(v.history.can_redo());
            v.playback = autolight_playback::Playback::offline(
                v.sources.original_source().cloned().unwrap(),
            );
        });
    });
    cx.update(|window, cx| {
        cx.bind_keys([
            gpui_kit::KeyBinding::new("cmd-0", super::FitWaveform, Some("Workspace")),
            gpui_kit::KeyBinding::new("c", super::AddCue, Some("Workspace && !Input")),
            gpui_kit::KeyBinding::new("cmd-z", super::UndoCue, Some("Workspace && !Input")),
            gpui_kit::KeyBinding::new("cmd-shift-z", super::RedoCue, Some("Workspace && !Input")),
            gpui_kit::KeyBinding::new("space", super::TogglePlayback, Some("Workspace && !Input")),
        ]);
        window.render_frame(cx);
    });
    for key in ["cmd-0", "c", "cmd-z", "cmd-shift-z", "space"] {
        let from = location(&view, cx, LayerId::Beats, 1.1);
        let to = location(&view, cx, LayerId::Beats, 2.0);
        cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::default());
        cx.simulate_mouse_move(to, MouseButton::Left, Modifiers::default());
        let before = view.read_with(cx, |v, _| {
            (
                v.viewport,
                v.layers.event.clone(),
                v.layers.active_cues().unwrap().items().to_vec(),
                v.playback.desired().revision,
            )
        });
        cx.simulate_keystrokes(key);
        view.read_with(cx, |v, _| {
            assert_eq!(
                v.viewport.pixels_per_second, before.0.pixels_per_second,
                "{key}"
            );
            assert_eq!(v.viewport.start_seconds, before.0.start_seconds, "{key}");
            assert_eq!(v.layers.event, before.1, "{key}");
            assert_eq!(v.layers.active_cues().unwrap().items(), before.2, "{key}");
            assert_eq!(v.playback.desired().revision, before.3, "{key}");
            assert!(v.event_drag.is_some(), "{key}");
        });
        cx.simulate_keystrokes("escape");
        cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::default());
    }
}
