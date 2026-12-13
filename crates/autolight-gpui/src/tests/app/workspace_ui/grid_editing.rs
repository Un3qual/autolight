use super::*;
use crate::app::workspace::Menu;
use crate::layers::LayerId;
use crate::layers::LayerLayout;

#[gpui_kit::test]
#[ignore = "alternating frozen release comparison"]
fn grid_offset_comparison(cx: &mut TestAppContext) {
    use crate::tests::support::measure::measure;
    let (view, cx, _) = setup(cx);
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            v.set_grid(120.0, 2.0, w, cx).unwrap();
            v.grid_visible = true;
            v.grid_edit_mode = true;
            v.viewport.zoom(10.0, 0.0, v.width());
            v.open_grid_settings(w, cx);
        });
    });
    cx.run_until_parked();
    cx.update(|w, cx| {
        measure("grid-controls-frame", 32, || w.render_frame(cx));
        let panel = w.find("beat-grid-panel").bounds();
        eprintln!("GRID_SCENE panel={panel:?}");
        view.update(cx, |v, _| v.menus.set(Menu::Grid, false));
    });
    cx.run_until_parked();
    let from = grid_point(&view, cx, 6.0);
    let to = grid_point(&view, cx, 6.25);
    let original = view.read_with(cx, |v, _| v.grid);
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            v.timeline_mouse_down(from, Modifiers::default(), w, cx);
            assert!(v.grid_drag.is_some());
            measure("grid-drag-preview", 256, || {
                v.preview_grid_drag(to, false, cx)
            });
            assert!((v.grid.first_beat - 2.25).abs() < 1e-6);
        });
        let mut flip = false;
        measure("grid-drag-frame", 32, || {
            flip = !flip;
            view.update(cx, |v, cx| {
                v.preview_grid_drag(if flip { from } else { to }, false, cx)
            });
            w.render_frame(cx);
        });
        view.update(cx, |v, cx| {
            v.cancel_grid_drag(cx);
            assert_eq!(v.grid, original);
            let token = v.begin_job(LayerId::Beats).unwrap();
            v.finish_beat_analysis(LayerId::Beats, &token, Ok(event_output()), w, cx);
            let mut flip = false;
            measure("beat-offset-apply", 128, || {
                flip = !flip;
                v.apply_beat_offset_for(LayerId::Beats, if flip { 100.0 } else { -100.0 }, cx);
            });
            v.apply_beat_offset_for(LayerId::Beats, -100.0, cx);
            let state = v.layers.analysis_result(&LayerId::Beats).unwrap();
            assert!(v.job(LayerId::Beats).unwrap().token().is_none());
            assert_eq!(state.offset_seconds, -0.1);
            assert_eq!(state.output.as_ref().unwrap().beats, [1.15, 1.65, 2.15]);
        });
    });
}

#[gpui_kit::test]
fn compact_grid_controls_fit_the_minimum_window(cx: &mut TestAppContext) {
    let (_, cx, _) = setup(cx);
    cx.simulate_resize(gpui_kit::size(px(820.0), px(460.0)));
    cx.update(|w, cx| w.click("beat-grid", cx));
    cx.update(|w, _| {
        let panel = w.find("beat-grid-panel").bounds();
        assert!(panel.size.width < px(260.0));
        for id in [
            "grid-analyze",
            "grid-bpm",
            "grid-first",
            "grid-apply",
            "grid-tap",
            "grid-align",
            "grid-half-tempo",
            "grid-double-tempo",
            "grid-bar-earlier",
            "grid-bar-later",
            "grid-nudge-earlier",
            "grid-nudge-later",
        ] {
            let b = w.find(id).bounds();
            assert!(
                b.left() >= panel.left() && b.right() <= panel.right(),
                "{id}: {b:?}"
            );
            assert!(
                b.top() >= panel.top() && b.bottom() <= panel.bottom(),
                "{id}: {b:?}"
            );
        }
        assert!(panel.bottom() <= px(460.0));
    });
}

#[gpui_kit::test]
fn grid_correction_buttons_preserve_cues_audio_snap_and_view(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    cx.update(|window, cx| {
        view.update(cx, |v, cx| {
            v.set_grid(120.0, 2.0, window, cx).unwrap();
            v.grid_visible = true;
            v.snap_enabled = true;
            v.layers.active_cues_mut().unwrap().add(14.0);
            v.playback = autolight_playback::Playback::offline(
                v.sources.original_source().cloned().unwrap(),
            );
            v.playback.set_playing(true);
            cx.notify();
        })
    });
    let before = view.read_with(cx, |v, _| {
        (
            v.layers.active_cues().unwrap().selected().cloned(),
            v.playback.desired().revision,
            v.viewport,
        )
    });
    let trigger = cx.update(|window, _| window.find("beat-grid").bounds().center());
    cx.simulate_click(trigger, Modifiers::default());
    cx.run_until_parked();
    for (id, bpm, first) in [
        ("grid-half-tempo", 60.0, 2.0),
        ("grid-double-tempo", 120.0, 2.0),
        ("grid-bar-earlier", 120.0, 1.5),
        ("grid-bar-later", 120.0, 2.0),
        ("grid-nudge-earlier", 120.0, 1.995),
        ("grid-nudge-later", 120.0, 2.0),
    ] {
        let button = cx.update(|window, cx| {
            window.render_frame(cx);
            window.find(id).bounds().center()
        });
        cx.simulate_click(button, Modifiers::default());
        cx.run_until_parked();
        view.read_with(cx, |v, _| {
            assert_eq!(v.grid.bpm, bpm);
            assert!((v.grid.first_beat - first).abs() < 1e-9);
            assert_eq!(
                v.layers.active_cues().unwrap().selected(),
                before.0.as_ref()
            );
            assert_eq!(v.playback.desired().revision, before.1);
            assert!(v.snap_enabled);
            assert_eq!(v.viewport.start_seconds, before.2.start_seconds);
            assert_eq!(v.viewport.pixels_per_second, before.2.pixels_per_second);
        });
    }
}

#[gpui_kit::test]
fn short_clip_tempo_controls_wrap_the_phase_at_the_new_bpm(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    cx.update(|window, cx| {
        view.update(cx, |v, cx| {
            let mut short = metadata_source("short.wav");
            std::sync::Arc::get_mut(&mut short).unwrap().frames = 36000;
            v.sources.set_original(v.import.revision, short);
            v.viewport = Viewport::new(0.75, v.width());
            v.set_grid(80.0, 2.5, window, cx).unwrap();
            cx.notify();
        });
    });
    let trigger = cx.update(|window, cx| {
        window.render_frame(cx);
        window.find("beat-grid").bounds().center()
    });
    cx.simulate_click(trigger, Modifiers::default());
    cx.run_until_parked();
    let double = cx.update(|window, _| window.find("grid-double-tempo").bounds().center());
    cx.simulate_click(double, Modifiers::default());
    view.read_with(cx, |v, _| {
        assert_eq!(v.grid.bpm, 160.0);
        assert_eq!(v.grid.first_beat, 1.0);
        assert!(v.grid_editor.error.is_none());
    });
    cx.update(|window, cx| {
        view.update(cx, |v, cx| {
            v.set_grid(80.0, 2.5, window, cx).unwrap();
            v.tap_grid_at(10.0, window, cx);
            v.tap_grid_at(10.375, window, cx);
            assert_eq!(v.grid.bpm, 160.0);
            assert_eq!(v.grid.first_beat, 1.0);
        });
    });
}

#[gpui_kit::test]
fn edit_grid_drag_shifts_then_stretches_about_previous_bar_without_seeking(
    cx: &mut TestAppContext,
) {
    let (view, cx, _) = setup(cx);
    cx.update(|window, cx| {
        view.update(cx, |v, cx| {
            v.set_grid(120.0, 2.0, window, cx).unwrap();
            v.grid_visible = true;
            v.viewport.zoom(10.0, 0.0, v.width());
            v.layers.active_cues_mut().unwrap().add(14.0);
            v.playback = autolight_playback::Playback::offline(
                v.sources.original_source().cloned().unwrap(),
            );
            v.playback.set_playing(true);
            cx.notify();
        })
    });
    let revision = view.read_with(cx, |v, _| v.playback.desired().revision);
    let cue = view.read_with(cx, |v, _| {
        v.layers.active_cues().unwrap().selected().cloned()
    });
    let toggle = cx.update(|window, cx| {
        window.render_frame(cx);
        window.find("grid-edit-toggle").bounds().center()
    });
    cx.simulate_click(toggle, Modifiers::default());
    cx.run_until_parked();
    let from = grid_point(&view, cx, 6.0);
    let to = grid_point(&view, cx, 6.25);
    cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_move(to, MouseButton::Left, Modifiers::default());
    view.read_with(cx, |v, _| {
        assert!((v.grid.first_beat - 2.25).abs() < 1e-6);
        assert_eq!(v.grid.bpm, 120.0);
    });
    cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::default());
    cx.run_until_parked();
    view.update(cx, |v, cx| {
        v.viewport.start_seconds = 4.0;
        cx.notify();
    });
    cx.run_until_parked();
    let from = grid_point(&view, cx, 6.25);
    let to = grid_point(&view, cx, 7.25);
    let shift = Modifiers {
        shift: true,
        ..Modifiers::default()
    };
    cx.simulate_mouse_down(from, MouseButton::Left, shift);
    cx.run_until_parked();
    let anchor_x = cx.update(|window, _| window.find("grid-stretch-anchor").bounds().origin.x);
    cx.simulate_mouse_move(to, MouseButton::Left, shift);
    cx.run_until_parked();
    cx.update(|window, _| {
        assert_eq!(
            window.find("grid-stretch-anchor").bounds().origin.x,
            anchor_x
        )
    });
    cx.simulate_mouse_up(to, MouseButton::Left, shift);
    view.read_with(cx, |v, _| {
        assert!((v.grid.bpm - 80.0).abs() < 0.0001);
        assert!((v.grid.first_beat - 1.25).abs() < 1e-6);
        assert_eq!(v.playback.desired().revision, revision);
        assert_eq!(v.layers.active_cues().unwrap().selected(), cue.as_ref());
        assert!(!v.scrubbing);
    });
}

#[gpui_kit::test]
fn grid_drag_accepts_shift_before_or_after_mouse_down(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    let shift = Modifiers {
        shift: true,
        ..Modifiers::default()
    };
    for shift_first in [true, false] {
        cx.update(|window, cx| {
            view.update(cx, |v, cx| {
                v.set_grid(120.0, 2.0, window, cx).unwrap();
                v.grid_visible = true;
                v.grid_edit_mode = true;
                v.viewport = Viewport::new(100.0, v.width());
                v.viewport.zoom(10.0, 0.0, v.width());
                cx.notify();
            })
        });
        cx.run_until_parked();
        let from = grid_point(&view, cx, 6.0);
        let to = grid_point(&view, cx, 7.0);
        cx.simulate_modifiers_change(if shift_first {
            shift
        } else {
            Modifiers::default()
        });
        cx.simulate_mouse_down(
            from,
            MouseButton::Left,
            if shift_first {
                shift
            } else {
                Modifiers::default()
            },
        );
        cx.simulate_modifiers_change(shift);
        cx.simulate_mouse_move(to, MouseButton::Left, shift);
        cx.simulate_mouse_up(to, MouseButton::Left, shift);
        view.read_with(cx, |v, _| {
            assert!(
                (v.grid.bpm - 80.0).abs() < 0.0001,
                "Shift first: {shift_first}, BPM: {}",
                v.grid.bpm
            );
            assert!((v.grid.first_beat - 1.0).abs() < 1e-6);
            assert!(!v.scrubbing);
        });
    }
}

#[gpui_kit::test]
fn grid_drag_shift_first_on_phase_reference_can_resume_alignment(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    cx.update(|window, cx| {
        view.update(cx, |v, cx| {
            v.set_grid(120.0, 2.0, window, cx).unwrap();
            v.grid_visible = true;
            v.grid_edit_mode = true;
            v.viewport.zoom(10.0, 0.0, v.width());
            cx.notify();
        })
    });
    cx.run_until_parked();
    let from = grid_point(&view, cx, 2.0);
    let to = grid_point(&view, cx, 2.25);
    cx.simulate_mouse_down(
        from,
        MouseButton::Left,
        Modifiers {
            shift: true,
            ..Modifiers::default()
        },
    );
    cx.simulate_modifiers_change(Modifiers::default());
    cx.simulate_mouse_move(to, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::default());
    view.read_with(cx, |v, _| {
        assert!((v.grid.first_beat - 2.25).abs() < 1e-6);
        assert_eq!(v.grid.bpm, 120.0);
        assert!(!v.scrubbing);
    });
}

#[gpui_kit::test]
fn grid_drag_live_shift_preserves_alignment_and_whole_gesture_cancel(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    cx.update(|window, cx| {
        view.update(cx, |v, cx| {
            v.set_grid(120.0, 2.0, window, cx).unwrap();
            v.grid_visible = true;
            v.grid_edit_mode = true;
            v.viewport.zoom(10.0, 0.0, v.width());
            cx.notify();
        })
    });
    cx.run_until_parked();
    let shift = Modifiers {
        shift: true,
        ..Modifiers::default()
    };
    let start = grid_point(&view, cx, 6.0);
    let aligned = grid_point(&view, cx, 6.25);
    let stretched = grid_point(&view, cx, 7.25);
    let realigned = grid_point(&view, cx, 7.5);
    cx.simulate_mouse_down(start, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_move(aligned, MouseButton::Left, Modifiers::default());
    cx.run_until_parked();
    cx.simulate_modifiers_change(shift);
    cx.run_until_parked();
    cx.update(|window, _| assert!(window.try_find("grid-stretch-anchor").is_some()));
    view.read_with(cx, |v, _| {
        assert!((v.grid.first_beat - 2.25).abs() < 1e-6);
        assert_eq!(v.grid.bpm, 120.0);
    });
    cx.simulate_mouse_move(stretched, MouseButton::Left, shift);
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        assert!((v.grid.first_beat - 1.25).abs() < 1e-6);
        assert!((v.grid.bpm - 80.0).abs() < 0.0001);
    });
    cx.simulate_modifiers_change(Modifiers::default());
    cx.run_until_parked();
    cx.update(|window, _| assert!(window.try_find("grid-stretch-anchor").is_none()));
    cx.simulate_mouse_move(stretched, MouseButton::Left, Modifiers::default());
    view.read_with(cx, |v, _| {
        assert!((v.grid.first_beat - 1.25).abs() < 1e-6);
        assert!((v.grid.bpm - 80.0).abs() < 0.0001);
    });
    cx.simulate_mouse_move(realigned, MouseButton::Left, Modifiers::default());
    view.read_with(cx, |v, _| {
        assert!((v.grid.first_beat - 1.5).abs() < 1e-6);
        assert!((v.grid.bpm - 80.0).abs() < 0.0001);
    });
    cx.simulate_keystrokes("escape");
    cx.simulate_mouse_up(realigned, MouseButton::Left, Modifiers::default());
    view.read_with(cx, |v, _| {
        assert_eq!(v.grid.first_beat, 2.0);
        assert_eq!(v.grid.bpm, 120.0);
    });

    // The grabbed beat has a different index after phase wrapping.
    cx.update(|window, cx| {
        view.update(cx, |v, cx| {
            v.set_grid(120.0, 0.0, window, cx).unwrap();
        })
    });
    let start = grid_point(&view, cx, 4.0);
    let wrapped = grid_point(&view, cx, 3.75);
    let stretched = grid_point(&view, cx, 4.25);
    cx.simulate_mouse_down(start, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_move(wrapped, MouseButton::Left, Modifiers::default());
    cx.simulate_modifiers_change(shift);
    cx.simulate_mouse_move(stretched, MouseButton::Left, shift);
    // Releasing Shift before the mouse must preserve the tempo edit.
    cx.simulate_modifiers_change(Modifiers::default());
    cx.simulate_mouse_up(stretched, MouseButton::Left, Modifiers::default());
    view.read_with(cx, |v, _| {
        assert!((v.grid.first_beat - 1.75).abs() < 1e-6);
        assert!((v.grid.bpm - 96.0).abs() < 1e-5);
        assert!(v.grid_drag.is_none());
    });
}

#[gpui_kit::test]
fn grid_drag_cancel_restores_and_outside_release_commits_once(cx: &mut TestAppContext) {
    let (view, cx, bounds) = setup(cx);
    cx.update(|window, cx| {
        view.update(cx, |v, cx| {
            v.set_grid(120.0, 2.0, window, cx).unwrap();
            v.grid_visible = true;
            v.grid_edit_mode = true;
            v.viewport.zoom(10.0, 0.0, v.width());
            let token = v
                .begin_job(v.grid_analysis_layer.unwrap_or(LayerId::Beats))
                .unwrap();
            v.publish_test_beats(
                v.grid_analysis_layer.unwrap_or(LayerId::Beats),
                &token,
                Ok(crate::processing::beat_detection::BeatAnalysis {
                    audio_input: None,
                    beats: vec![],
                    downbeats: vec![],
                    grid: Ok(autolight_analysis::beat_detection::grid_fit::Estimate {
                        grid: v.grid,
                        bar_aligned: true,
                        error_ms: 10.0,
                    }),
                }),
            );
            cx.notify();
        })
    });
    cx.run_until_parked();
    let start = grid_point(&view, cx, 6.0);
    let moved = grid_point(&view, cx, 6.25);
    for cancel in [0, 1] {
        cx.simulate_mouse_down(start, MouseButton::Left, Modifiers::default());
        cx.simulate_mouse_move(moved, MouseButton::Left, Modifiers::default());
        assert!(view.read_with(cx, |v, _| v.grid_drag.is_some()));
        if cancel == 0 {
            cx.simulate_keystrokes("escape");
        } else {
            cx.update(|window, cx| {
                window.blur(cx);
                window.render_frame(cx);
            });
            cx.run_until_parked();
        }
        cx.simulate_mouse_up(moved, MouseButton::Left, Modifiers::default());
        view.read_with(cx, |v, _| {
            assert_eq!(v.grid.first_beat, 2.0);
            assert_eq!(v.grid.bpm, 120.0);
            assert!(v.grid_drag.is_none());
            assert!(v.grid_analysis().unwrap().estimate.is_some());
        });
    }
    cx.simulate_mouse_down(start, MouseButton::Left, Modifiers::default());
    let outside = point(px(1_000_000.0), bounds.bottom() + px(40.0));
    cx.simulate_mouse_move(outside, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_up(outside, MouseButton::Left, Modifiers::default());
    view.read_with(cx, |v, _| {
        assert!(v.grid_drag.is_none());
        assert!((v.grid.first_beat - 96.0).abs() < 1e-6);
        assert!(v.grid_analysis().unwrap().estimate.is_none());
    });
    view.update(cx, |v, cx| {
        v.grid_edit_mode = false;
        cx.notify();
    });
    cx.run_until_parked();
    let seek = grid_point(&view, cx, 3.0);
    cx.simulate_mouse_down(seek, MouseButton::Left, Modifiers::default());
    assert!(view.read_with(cx, |v, _| v.scrubbing));
    cx.simulate_mouse_up(seek, MouseButton::Left, Modifiers::default());
    view.read_with(cx, |v, _| {
        assert!((v.grid.first_beat - 96.0).abs() < 1e-6);
        assert!((v.preview_seconds - 3.0).abs() < 1e-6);
    });
}

#[gpui_kit::test]
fn grid_edits_are_atomic_cancel_gestures_and_leave_audio_and_authored_cues(
    cx: &mut TestAppContext,
) {
    let (view, cx, _) = setup(cx);
    cx.update(|window, cx| {
        view.update(cx, |v, cx| {
            v.playback = autolight_playback::Playback::offline(
                v.sources.original_source().cloned().unwrap(),
            );
            v.playback.set_playing(true);
            v.layers.active_cues_mut().unwrap().add(1.13);
            let cue = v.layers.active_cues().unwrap().selected().cloned();
            let revision = v.playback.desired().revision;
            let source = v.sources.original_source().cloned().unwrap();
            v.layers.active_cues_mut().unwrap().begin(None, 10.0);
            v.layers.active_cues_mut().unwrap().drag_to(12.0);
            assert!(v.set_grid(123.45, 0.125, window, cx).is_ok());
            assert!(!v.cue_gesture_active());
            assert_eq!(v.layers.active_cues().unwrap().selected(), cue.as_ref());
            assert_eq!(v.playback.desired().revision, revision);
            assert!(std::sync::Arc::ptr_eq(
                v.sources.original_source().unwrap(),
                &source
            ));
            assert!(v.set_grid(0.0, 2.0, window, cx).is_err());
            assert_eq!(v.grid.bpm, 123.45);
            assert_eq!(v.grid.first_beat, 0.125);
            v.grid_editor
                .bpm
                .update(cx, |input, cx| input.set_value("180", window, cx));
            v.grid_editor
                .first
                .update(cx, |input, cx| input.set_value("NaN", window, cx));
            v.apply_grid(window, cx);
            assert!(v.grid_editor.error.is_some());
            assert_eq!(v.grid.bpm, 123.45);
            v.tap_grid_at(10.0, window, cx);
            v.tap_grid_at(10.5, window, cx);
            assert_eq!(v.grid.bpm, 120.0);
            assert_eq!(v.grid.first_beat, 0.125);
            assert_eq!(v.layers.active_cues().unwrap().selected(), cue.as_ref());
            assert_eq!(v.playback.desired().revision, revision);
        })
    });
}

#[gpui_kit::test]
fn grid_visibility_does_not_change_cue_snapping(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    cx.update(|window, cx| {
        view.update(cx, |v, cx| {
            v.set_grid(120.0, 0.125, window, cx).unwrap();
            v.grid_visible = true;
            v.snap_enabled = true;
            v.playback = autolight_playback::Playback::offline(
                v.sources.original_source().cloned().unwrap(),
            );
        })
    });
    let revision = view.read_with(cx, |v, _| v.playback.desired().revision);
    for (a, b, alt, want) in [
        (20.3, 22.4, false, (2013, 2263)),
        (30.3, 32.4, true, (3030, 3240)),
    ] {
        let start = cue_point(&view, cx, a);
        let end = cue_point(&view, cx, b);
        let modifiers = Modifiers {
            alt,
            ..Default::default()
        };
        cx.simulate_mouse_down(start, MouseButton::Left, modifiers);
        cx.simulate_mouse_move(end, MouseButton::Left, modifiers);
        cx.simulate_mouse_up(end, MouseButton::Left, modifiers);
        view.read_with(cx, |v, _| {
            let cue = v.layers.active_cues().unwrap().selected().unwrap();
            assert_eq!((cue.start_frame, cue.end_frame), want);
            assert_eq!(v.playback.desired().revision, revision);
        });
    }
    cx.update(|window, cx| view.update(cx, |v, cx| v.toggle_grid(window, cx)));
    view.read_with(cx, |v, _| {
        assert!(v.snap_enabled);
        assert!(!v.grid_visible);
        assert_eq!(v.snap_grid(false), Some(v.grid));
        assert!(v.snap_grid(true).is_none());
    });
    let start = cue_point(&view, cx, 40.3);
    let end = cue_point(&view, cx, 42.4);
    cx.simulate_mouse_down(start, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_move(end, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_up(end, MouseButton::Left, Modifiers::default());
    view.read_with(cx, |v, _| {
        let cue = v.layers.active_cues().unwrap().selected().unwrap();
        assert_eq!((cue.start_frame, cue.end_frame), (4013, 4263));
    });
}

#[gpui_kit::test]
fn grid_popover_validates_fields_and_keeps_keys_local(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    let trigger = cx.update(|window, _| window.find("beat-grid").bounds().center());
    cx.simulate_click(trigger, Modifiers::default());
    cx.run_until_parked();
    view.read_with(cx, |v, _| assert!(v.menus.root == Some(Menu::Grid)));
    let revision = view.read_with(cx, |v, _| v.playback.desired().revision);
    let bpm = cx.update(|window, _| window.find("grid-bpm").bounds().center());
    cx.simulate_click(bpm, Modifiers::default());
    cx.simulate_keystrokes("cmd-a 1 6 0 enter");
    view.read_with(cx, |v, _| {
        assert_eq!(v.grid.bpm, 160.0);
        assert_eq!(v.playback.desired().revision, revision);
        assert!(v.menus.root == Some(Menu::Grid));
    });
    cx.simulate_keystrokes("cmd-a c backspace space");
    view.read_with(cx, |v, _| {
        assert!(v.layers.active_cues().unwrap().items().is_empty());
        assert_eq!(v.playback.desired().revision, revision);
    });
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    view.read_with(cx, |v, _| assert!(v.menus.root != Some(Menu::Grid)));
}

#[gpui_kit::test]
fn grid_buttons_handle_keyboard_repeat_and_outside_dismissal(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    view.update(cx, |v, _| {
        v.playback =
            autolight_playback::Playback::offline(v.sources.original_source().cloned().unwrap())
    });
    let trigger = cx.update(|window, _| window.find("beat-grid").bounds().center());
    cx.simulate_click(trigger, Modifiers::default());
    cx.run_until_parked();
    cx.update(|window, cx| {
        for _ in 0..64 {
            window.focus_next(cx);
            window.render_frame(cx);
            if window.find("grid-half-tempo").focused() == Some(true) {
                break;
            }
        }
        assert_eq!(window.find("grid-half-tempo").focused(), Some(true));
    });
    let key = gpui_kit::Keystroke::parse("space").unwrap();
    cx.simulate_event(gpui_kit::KeyDownEvent {
        keystroke: key.clone(),
        is_held: false,
        prefer_character_input: false,
    });
    cx.simulate_event(gpui_kit::KeyUpEvent {
        keystroke: key.clone(),
    });
    view.read_with(cx, |v, _| {
        assert_eq!(v.grid.bpm, 60.0);
        assert!(v.menus.root == Some(Menu::Grid));
        assert!(!v.snap_enabled);
    });
    cx.simulate_event(gpui_kit::KeyDownEvent {
        keystroke: key,
        is_held: true,
        prefer_character_input: false,
    });
    view.read_with(cx, |v, _| assert_eq!(v.grid.bpm, 60.0));
    cx.simulate_click(point(px(20.0), px(20.0)), Modifiers::default());
    cx.run_until_parked();
    view.read_with(cx, |v, _| assert!(v.menus.root != Some(Menu::Grid)));
    cx.update(|w, cx| w.click("grid-toggle", cx));
    let snap = cx.update(|window, _| window.find("cue-snap").bounds().center());
    cx.simulate_click(snap, Modifiers::default());
    view.read_with(cx, |v, _| assert!(v.snap_enabled));
    cx.simulate_keystrokes("space");
    view.read_with(cx, |v, _| assert!(v.playback.desired().playing));
}

#[gpui_kit::test]
fn grid_editor_round_trips_fractional_bpm_and_phase(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    cx.update(|window, cx| {
        view.update(cx, |v, cx| {
            v.set_grid(20.00049, 0.12345678912345, window, cx).unwrap();
            v.apply_grid(window, cx);
            assert_eq!(v.grid.bpm, 20.00049);
            assert_eq!(v.grid.first_beat, 0.12345678912345);
        })
    });
}

#[gpui_kit::test]
fn grid_editor_reapplying_eof_phase_stays_valid(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    cx.update(|window, cx| {
        view.update(cx, |v, cx| {
            let mut source = metadata_source("fractional-eof.wav");
            let source_mut = std::sync::Arc::get_mut(&mut source).unwrap();
            source_mut.frames = 2646100;
            source_mut.sample_rate = 44100;
            let duration = source.duration_seconds();
            v.sources.set_original(v.import.revision, source);
            v.set_grid(123.45, duration, window, cx).unwrap();
            v.apply_grid(window, cx);
            assert!(v.grid_editor.error.is_none());
            assert_eq!(v.grid.first_beat, duration);
        })
    });
}

#[gpui_kit::test]
fn option_click_add_cue_bypasses_grid_snapping(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    view.update(cx, |v, cx| {
        v.grid_visible = true;
        v.snap_enabled = true;
        v.preview_seconds = 1.13;
        cx.notify();
    });
    let add = cx.update(|window, _| window.find("add-cue").bounds().center());
    cx.simulate_click(
        add,
        Modifiers {
            alt: true,
            ..Default::default()
        },
    );
    view.read_with(cx, |v, _| {
        let cue = v.layers.active_cues().unwrap().selected().unwrap();
        assert_eq!((cue.start_frame, cue.end_frame), (113, 313));
    });
    cx.simulate_click(add, Modifiers::default());
    view.read_with(cx, |v, _| {
        let cue = v.layers.active_cues().unwrap().selected().unwrap();
        assert_eq!((cue.start_frame, cue.end_frame), (100, 300));
    });
}

#[gpui_kit::test]
fn scrolled_audio_grid_does_not_capture_the_time_ruler(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    cx.update(|window, cx| {
        view.update(cx, |v, cx| {
            v.layers
                .freeze_heights(f32::from(v.timeline_bounds.size.height));
            v.layers.resize(LayerId::Audio, 600.0);
            v.layer_offset = 100.0;
            v.grid_visible = true;
            v.grid_edit_mode = true;
            let position = point(
                v.timeline_bounds.origin.x,
                v.timeline_bounds.origin.y + px(10.0),
            );
            v.timeline_mouse_down(position, Modifiers::default(), window, cx);
            assert!(v.grid_drag.is_none());
            let position = point(position.x, v.timeline_bounds.origin.y + px(25.0));
            v.timeline_mouse_down(position, Modifiers::default(), window, cx);
            assert!(v.grid_drag.is_some());
        })
    });
}
