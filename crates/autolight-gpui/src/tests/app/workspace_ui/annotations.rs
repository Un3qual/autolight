use super::*;
use crate::layers::LayerId;

#[gpui_kit::test]
fn cue_organization_actions_preserve_audio_and_undo_insertions(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    view.update(cx, |v, cx| {
        v.playback =
            autolight_playback::Playback::offline(v.sources.original_source().cloned().unwrap());
        v.playback.seek(7.0);
        v.playback.set_playing(true);
        v.layers.active_cues_mut().unwrap().add(20.0);
        v.preview_seconds = 40.0;
        v.history_changed(cx);
    });
    let before = view.read_with(cx, |v, _| (v.playback.desired().clone(), v.viewport));
    cx.run_until_parked();
    cx.update(|window, cx| window.click("cue-color-Amber", cx));
    cx.simulate_keystrokes("cmd-c cmd-d");
    view.read_with(cx, |v, _| {
        assert_eq!(v.layers.active_cues().unwrap().items().len(), 2);
        assert_eq!(
            v.layers.active_cues().unwrap().selected().unwrap().color,
            crate::annotations::cues::CueColor::Amber
        );
        assert_eq!(
            v.layers
                .active_cues()
                .unwrap()
                .selected()
                .unwrap()
                .start_frame,
            2200
        );
        assert_eq!(v.preview_seconds, 40.0);
    });
    cx.simulate_keystrokes("cmd-v");
    view.read_with(cx, |v, _| {
        assert_eq!(v.layers.active_cues().unwrap().items().len(), 3);
        assert_eq!(
            v.layers
                .active_cues()
                .unwrap()
                .selected()
                .unwrap()
                .start_frame,
            4000
        );
    });
    cx.simulate_keystrokes("cmd-z cmd-z");
    view.read_with(cx, |v, _| {
        assert_eq!(v.layers.active_cues().unwrap().items().len(), 1);
        assert_eq!(
            v.layers.active_cues().unwrap().items()[0].color,
            crate::annotations::cues::CueColor::Amber
        );
        assert!(v.layers.active_cues().unwrap().selected().is_none());
        assert_eq!(v.playback.desired().revision, before.0.revision);
        assert!(v.playback.desired().playing);
        assert!(std::sync::Arc::ptr_eq(
            v.playback.desired().source.as_ref().unwrap(),
            before.0.source.as_ref().unwrap()
        ));
        assert_eq!(v.viewport.start_seconds, before.1.start_seconds);
        assert_eq!(v.viewport.pixels_per_second, before.1.pixels_per_second);
    });
}

#[gpui_kit::test]
fn inline_rename_commits_and_cancels_while_text_keys_stay_local(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    view.update(cx, |v, cx| {
        v.layers.active_cues_mut().unwrap().add(20.0);
        v.history_changed(cx);
    });
    cx.simulate_keystrokes("f2");
    cx.simulate_input("Chorus");
    cx.simulate_keystrokes("cmd-a cmd-c right cmd-v space");
    view.read_with(cx, |v, _| {
        assert_eq!(v.layers.active_cues().unwrap().items().len(), 1);
        assert!(!v.playback.desired().playing);
    });
    cx.simulate_keystrokes("enter");
    view.read_with(cx, |v, _| {
        assert_eq!(
            v.layers.active_cues().unwrap().selected().unwrap().name,
            "ChorusChorus"
        );
    });
    cx.simulate_keystrokes("f2 cmd-a");
    cx.simulate_input("Discarded");
    cx.simulate_keystrokes("escape");
    view.read_with(cx, |v, _| {
        assert_eq!(
            v.layers.active_cues().unwrap().selected().unwrap().name,
            "ChorusChorus"
        );
    });
    cx.simulate_keystrokes("cmd-z");
    view.read_with(cx, |v, _| {
        assert_eq!(
            v.layers.active_cues().unwrap().selected().unwrap().name,
            "Cue 1"
        );
    });
}

#[gpui_kit::test]
fn cue_organization_controls_and_inline_editor_fit_minimum_window(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    cx.simulate_resize(gpui_kit::size(px(820.0), px(460.0)));
    view.update(cx, |v, cx| {
        v.layers.active_cues_mut().unwrap().add(99.0);
        v.history_changed(cx);
    });
    cx.simulate_keystrokes("f2");
    cx.run_until_parked();
    cx.update(|window, _| {
        let controls = window.find("cue-controls").bounds();
        let inspector = window.find("cue-inspector").bounds();
        for id in [
            "duplicate-cue",
            "rename-cue",
            "copy-cue",
            "paste-cue",
            "cue-palette",
        ] {
            let bounds = window.find(id).bounds();
            assert!(
                bounds.left() >= controls.left() && bounds.right() <= controls.right(),
                "{id}: {bounds:?}"
            );
            assert!(
                bounds.top() >= controls.top() && bounds.bottom() <= controls.bottom(),
                "{id}: {bounds:?}"
            );
        }
        assert!(controls.top() >= inspector.top() && controls.bottom() <= inspector.bottom());
        let tools = window.find("timeline-tools").bounds();
        for id in ["undo-cue", "redo-cue", "add-point", "add-cue"] {
            let bounds = window.find(id).bounds();
            assert!(bounds.top() >= tools.top() && bounds.bottom() <= tools.bottom());
            assert!(bounds.left() >= px(0.0) && bounds.right() <= px(820.0));
        }
        let lane = window.find("cue-lane").bounds();
        let input = window.find("cue-inline-editor").bounds();
        assert!(input.size.width >= px(140.0));
        assert!(input.left() >= lane.left() && input.right() <= lane.right());
        assert!(input.top() >= lane.top() && input.bottom() <= lane.bottom());
    });
}

#[gpui_kit::test]
fn undo_button_commits_then_undoes_pending_inline_rename(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    view.update(cx, |v, cx| {
        v.layers.active_cues_mut().unwrap().add(20.0);
        v.history_changed(cx);
    });
    cx.simulate_keystrokes("f2 cmd-a");
    cx.simulate_input("Chorus");
    cx.update(|window, cx| window.click("undo-cue", cx));
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        assert_eq!(v.layers.active_cues().unwrap().items().len(), 1);
        assert_eq!(
            v.layers.active_cues().unwrap().selected().unwrap().name,
            "Cue 1"
        );
        assert!(v.renaming_cue.is_none());
    });
    cx.simulate_keystrokes("cmd-shift-z");
    view.read_with(cx, |v, _| {
        assert_eq!(
            v.layers.active_cues().unwrap().selected().unwrap().name,
            "Chorus"
        );
    });
}

#[gpui_kit::test]
fn f2_brings_offscreen_cue_into_view_and_opens_inline_editor(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    view.update(cx, |v, cx| {
        v.layers.active_cues_mut().unwrap().add(20.0);
        v.viewport.zoom(20.0, 0.0, v.width());
        v.viewport.start_seconds = 60.0;
        v.history_changed(cx);
    });
    cx.simulate_keystrokes("f2");
    cx.run_until_parked();
    cx.update(|window, _| {
        assert!(window.find("cue-inline-editor").bounds().size.width >= px(140.0));
    });
}

#[gpui_kit::test]
fn double_click_rename_validates_and_commits_on_blur_without_seeking(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    cx.update(|window, cx| {
        window.activate_window();
        window.render_frame(cx);
    });
    let id = view.update(cx, |v, cx| {
        v.layers.active_cues_mut().unwrap().add(20.0);
        v.history_changed(cx);
        v.layers.active_cues().unwrap().selected().unwrap().id
    });
    cx.run_until_parked();
    let revision = view.read_with(cx, |v, _| v.playback.desired().revision);
    cx.update(|window, cx| window.double_click(("cue", id), cx));
    cx.simulate_keystrokes("cmd-a backspace enter");
    view.read_with(cx, |v, _| {
        assert_eq!(v.renaming_cue, Some(id));
        assert!(v.rename_error.is_some());
        assert_eq!(
            v.layers.active_cues().unwrap().selected().unwrap().name,
            "Cue 1"
        );
    });
    cx.simulate_input("Verse");
    cx.update(|window, cx| window.click("cue-start", cx));
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        assert!(v.renaming_cue.is_none());
        assert_eq!(
            v.layers.active_cues().unwrap().selected().unwrap().name,
            "Verse"
        );
        assert_eq!(v.playback.desired().revision, revision);
        assert_eq!(
            v.layers
                .active_cues()
                .unwrap()
                .selected()
                .unwrap()
                .start_frame,
            2000
        );
    });
}

#[gpui_kit::test]
fn ordinary_and_malformed_clipboard_leave_cues_and_history_unchanged(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    view.update(cx, |v, cx| {
        v.layers.active_cues_mut().unwrap().add(20.0);
        v.history_changed(cx);
    });
    for clipboard in [
        gpui_kit::ClipboardItem::new_string("Plain text".into()),
        gpui_kit::ClipboardItem::new_string_with_metadata(
            "Cue".into(),
            "autolight-cue-v1:{broken".into(),
        ),
    ] {
        cx.update(|_, cx| cx.write_to_clipboard(clipboard));
        cx.simulate_keystrokes("cmd-v");
        view.read_with(cx, |v, _| {
            assert_eq!(v.layers.active_cues().unwrap().items().len(), 1);
            assert_eq!(
                v.layers.active_cues().unwrap().selected().unwrap().name,
                "Cue 1"
            );
            assert!(v.inspector.error.is_some());
        });
    }
    cx.simulate_keystrokes("cmd-z");
    view.read_with(cx, |v, _| {
        assert!(v.layers.active_cues().unwrap().items().is_empty());
    });
}

#[gpui_kit::test]
fn panning_inline_rename_offscreen_commits_and_restores_workspace_keys(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    cx.update(|window, cx| {
        window.activate_window();
        window.render_frame(cx);
    });
    view.update(cx, |v, cx| {
        v.playback =
            autolight_playback::Playback::offline(v.sources.original_source().cloned().unwrap());
        v.layers.active_cues_mut().unwrap().add(20.0);
        v.viewport.zoom(20.0, 0.0, v.width());
        v.history_changed(cx);
    });
    cx.simulate_keystrokes("f2");
    cx.simulate_input("Verse");
    cx.update(|window, cx| {
        window.scroll(
            "cue-lane",
            ScrollDelta::Pixels(point(px(-10000.0), px(0.0))),
            cx,
        )
    });
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        assert_eq!(
            v.layers.active_cues().unwrap().selected().unwrap().name,
            "Verse"
        );
        assert!(v.renaming_cue.is_none());
    });
    cx.simulate_keystrokes("c space");
    view.read_with(cx, |v, _| {
        assert_eq!(v.layers.active_cues().unwrap().items().len(), 2);
        assert!(v.playback.desired().playing);
    });
}

#[gpui_kit::test]
fn rename_button_keeps_inline_input_focused_after_mouse_release(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    cx.update(|window, cx| {
        window.activate_window();
        window.render_frame(cx);
    });
    view.update(cx, |v, cx| {
        v.layers.active_cues_mut().unwrap().add(20.0);
        v.history_changed(cx);
    });
    cx.run_until_parked();
    cx.update(|window, cx| window.click("rename-cue", cx));
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        assert!(v.renaming_cue.is_some());
    });
    cx.simulate_input("Chorus");
    cx.simulate_keystrokes("enter");
    view.read_with(cx, |v, _| {
        assert_eq!(
            v.layers.active_cues().unwrap().selected().unwrap().name,
            "Chorus"
        );
    });
}

#[gpui_kit::test]
fn cue_lane_create_move_resize_and_shortcuts_do_not_seek(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    view.update(cx, |v, _| {
        v.playback =
            autolight_playback::Playback::offline(v.sources.original_source().cloned().unwrap());
        v.playback.set_playing(true);
    });
    let revision = view.read_with(cx, |v, _| v.playback.desired().revision);
    let start = cue_point(&view, cx, 20.0);
    let end = cue_point(&view, cx, 30.0);
    cx.simulate_mouse_down(start, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_move(end, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_up(end, MouseButton::Left, Modifiers::default());
    view.read_with(cx, |v, _| {
        let cue = v.layers.active_cues().unwrap().selected().unwrap();
        assert_eq!((cue.start_frame, cue.end_frame), (2000, 3000));
        assert!(!v.scrubbing);
        assert!(!v.follow_playback);
        assert_eq!(v.playback.desired().revision, revision);
    });
    let from = cue_point(&view, cx, 25.0);
    let to = cue_point(&view, cx, 45.0);
    cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_move(to, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::default());
    view.read_with(cx, |v, _| {
        assert_eq!(
            (
                v.layers
                    .active_cues()
                    .unwrap()
                    .selected()
                    .unwrap()
                    .start_frame,
                v.layers
                    .active_cues()
                    .unwrap()
                    .selected()
                    .unwrap()
                    .end_frame
            ),
            (4000, 5000)
        )
    });
    let edge = cue_point(&view, cx, 50.0);
    let to = cue_point(&view, cx, 60.0);
    cx.simulate_mouse_down(edge, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_move(to, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::default());
    assert_eq!(
        view.read_with(cx, |v, _| v
            .layers
            .active_cues()
            .unwrap()
            .selected()
            .unwrap()
            .end_frame),
        6000
    );
    assert_eq!(
        view.read_with(cx, |v, _| v.layers.active_cues().unwrap().items().len()),
        1
    );
    cx.simulate_keystrokes("cmd-z");
    assert_eq!(
        view.read_with(cx, |v, _| v
            .layers
            .active_cues()
            .unwrap()
            .selected()
            .unwrap()
            .end_frame),
        5000
    );
    cx.simulate_keystrokes("cmd-shift-z");
    cx.simulate_keystrokes("backspace");
    assert!(view.read_with(cx, |v, _| {
        v.layers.active_cues().unwrap().items().is_empty()
    }));
    cx.simulate_keystrokes("cmd-z");
    assert_eq!(
        view.read_with(cx, |v, _| v.layers.active_cues().unwrap().items()[0]
            .end_frame),
        6000
    );
    assert!(view.read_with(cx, |v, _| {
        v.layers.active_cues().unwrap().selected().is_none()
    }));
    assert_eq!(
        view.read_with(cx, |v, _| v.playback.desired().revision),
        revision
    );
}

#[gpui_kit::test]
fn cue_drag_cancel_focus_loss_and_outside_release(cx: &mut TestAppContext) {
    let (view, cx, bounds) = setup(cx);
    let start = cue_point(&view, cx, 20.0);
    let end = cue_point(&view, cx, 30.0);
    cx.simulate_mouse_down(start, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_move(end, MouseButton::Left, Modifiers::default());
    cx.simulate_keystrokes("escape");
    cx.simulate_mouse_up(end, MouseButton::Left, Modifiers::default());
    assert!(view.read_with(cx, |v, _| {
        v.layers.active_cues().unwrap().items().is_empty()
    }));
    assert!(!view.read_with(cx, |v, _| v.history.can_undo()));
    cx.simulate_mouse_down(start, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_move(end, MouseButton::Left, Modifiers::default());
    cx.update(|window, cx| {
        window.blur(cx);
        window.render_frame(cx);
    });
    cx.run_until_parked();
    assert!(view.read_with(cx, |v, _| {
        v.layers.active_cues().unwrap().items().is_empty()
    }));
    cx.simulate_mouse_down(start, MouseButton::Left, Modifiers::default());
    let outside = point(bounds.right() + px(100.0), bounds.bottom() + px(40.0));
    cx.simulate_mouse_move(outside, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_up(outside, MouseButton::Left, Modifiers::default());
    assert!(!view.read_with(cx, |v, _| v.cue_gesture_active()));
    assert_eq!(
        view.read_with(cx, |v, _| v
            .layers
            .active_cues()
            .unwrap()
            .selected()
            .unwrap()
            .end_frame),
        10000
    );
    cx.simulate_keystrokes("cmd-z");
    assert!(view.read_with(cx, |v, _| {
        v.layers.active_cues().unwrap().items().is_empty()
    }));
}

#[gpui_kit::test]
fn cue_time_edits_keep_untouched_frames_and_point_identity(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    view.update(cx, |v, cx| {
        let editor = v.layers.active_cues_mut().unwrap();
        *editor = crate::annotations::cues::CueEditor::new(4_410_000, 44_100);
        editor.add(1.0 + 1.0 / 44_100.0);
        v.history_changed(cx);
    });
    cx.update(|w, cx| {
        w.render_frame(cx);
        view.update(cx, |v, cx| {
            assert_eq!(v.inspector.start.read(cx).value().as_str(), "00:01.000");
            v.inspector
                .name
                .update(cx, |s, cx| s.set_value("Pickup", w, cx));
            v.apply_cue(w, cx);
            let editor = v.layers.active_cues_mut().unwrap();
            let cue = editor.selected().unwrap();
            assert_eq!((cue.start_frame, cue.end_frame), (44_101, 132_301));
            editor.add_point(5.0, None);
            v.history_changed(cx);
        });
        w.render_frame(cx);
        view.update(cx, |v, cx| {
            v.inspector
                .start
                .update(cx, |s, cx| s.set_value("01:60.00", w, cx));
            v.apply_cue(w, cx);
            assert!(v.inspector.error.is_some());
            v.inspector
                .start
                .update(cx, |s, cx| s.set_value("01:02.00002", w, cx));
            v.apply_cue(w, cx);
            let cue = v.layers.active_cues().unwrap().selected().unwrap();
            assert!(cue.is_point());
            assert_eq!(cue.start_frame, 62 * 44_100 + 1);
        });
    });
}

#[gpui_kit::test]
fn inspector_commits_atomically_and_text_focus_keeps_keys_local(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    view.update(cx, |v, cx| {
        v.layers.active_cues_mut().unwrap().add(20.0);
        v.playback =
            autolight_playback::Playback::offline(v.sources.original_source().cloned().unwrap());
        v.history_changed(cx);
    });
    cx.update(|window, cx| {
        window.render_frame(cx);
        view.update(cx, |v, cx| {
            v.inspector.name.update(cx, |input, cx| {
                input.focus(window, cx);
            });
        });
        window.render_frame(cx);
    });
    cx.simulate_keystrokes("cmd-a");
    cx.simulate_input("Quiet intro");
    cx.simulate_keystrokes("space");
    cx.simulate_input("cue");
    cx.simulate_keystrokes("backspace");
    cx.simulate_keystrokes("cmd-z");
    view.read_with(cx, |v, cx| {
        assert!(!v.playback.desired().playing);
        assert_eq!(v.layers.active_cues().unwrap().items().len(), 1);
        assert_eq!(
            v.layers.active_cues().unwrap().selected().unwrap().name,
            "Cue 1"
        );
        assert!(v.inspector.name.read(cx).value().contains("Quiet intro"));
    });
    cx.update(|window, cx| {
        view.update(cx, |v, cx| {
            v.inspector
                .name
                .update(cx, |s, cx| s.set_value("Intro", window, cx));
            v.inspector
                .start
                .update(cx, |s, cx| s.set_value("21.5", window, cx));
            v.inspector
                .end
                .update(cx, |s, cx| s.set_value("25", window, cx));
        });
        window.render_frame(cx);
        window.click("apply-cue", cx);
    });
    view.read_with(cx, |v, _| {
        let cue = v.layers.active_cues().unwrap().selected().unwrap();
        assert_eq!(cue.name, "Intro");
        assert_eq!((cue.start_frame, cue.end_frame), (2150, 2500));
    });
    cx.update(|window, cx| {
        view.update(cx, |v, cx| {
            v.inspector
                .start
                .update(cx, |s, cx| s.set_value("90", window, cx));
        });
        window.render_frame(cx);
        window.click("apply-cue", cx);
    });
    view.read_with(cx, |v, _| {
        assert!(v.inspector.error.is_some());
        assert_eq!(
            v.layers
                .active_cues()
                .unwrap()
                .selected()
                .unwrap()
                .start_frame,
            2150
        );
    });
    cx.update(|window, cx| {
        view.update(cx, |v, cx| v.focus.focus(window, cx));
    });
    cx.simulate_keystrokes("cmd-z"); // Timeline focus: undo the whole accepted edit.
    view.read_with(cx, |v, _| {
        let cue = v.layers.active_cues().unwrap().selected().unwrap();
        assert_eq!(cue.name, "Cue 1");
        assert_eq!((cue.start_frame, cue.end_frame), (2000, 2200));
    });
}

#[gpui_kit::test]
fn cues_remain_editable_after_zoom_minimum_resize_and_overlap(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    cx.simulate_resize(gpui_kit::size(px(820.0), px(460.0)));
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click("fit", cx);
        window.render_frame(cx);
        window.click("zoom-in", cx);
        window.render_frame(cx);
    });
    let source = view.read_with(cx, |v, _| v.sources.original_source().cloned().unwrap());
    let start = cue_point(&view, cx, 40.0);
    let end = cue_point(&view, cx, 60.0);
    cx.simulate_mouse_down(start, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_move(end, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_up(end, MouseButton::Left, Modifiers::default());
    view.update(cx, |v, cx| {
        assert_eq!(
            v.layers
                .active_cues()
                .unwrap()
                .selected()
                .unwrap()
                .start_frame,
            4000
        );
        v.layers.active_cues_mut().unwrap().add(40.0);
        v.history_changed(cx);
    });
    cx.update(|window, cx| {
        window.render_frame(cx);
    });
    let start = cue_point(&view, cx, 41.0);
    let end = cue_point(&view, cx, 45.0);
    cx.simulate_mouse_down(start, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_move(end, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_up(end, MouseButton::Left, Modifiers::default());
    view.read_with(cx, |v, _| {
        assert_eq!(v.layers.active_cues().unwrap().items().len(), 2);
        assert_eq!(
            (
                v.layers.active_cues().unwrap().items()[0].start_frame,
                v.layers.active_cues().unwrap().items()[0].end_frame
            ),
            (4000, 6000)
        );
        assert_eq!(
            (
                v.layers
                    .active_cues()
                    .unwrap()
                    .selected()
                    .unwrap()
                    .start_frame,
                v.layers
                    .active_cues()
                    .unwrap()
                    .selected()
                    .unwrap()
                    .end_frame
            ),
            (4400, 4600)
        );
        assert!(std::sync::Arc::ptr_eq(
            &source,
            v.sources.original_source().unwrap()
        ));
        assert!(!v.scrubbing);
    });
}

#[gpui_kit::test]
fn inspector_edits_suspend_follow_and_history_preserves_it_without_seeking(
    cx: &mut TestAppContext,
) {
    let (view, cx, _) = setup(cx);
    cx.update(|window, _| window.activate_window());
    cx.run_until_parked();
    view.update(cx, |v, cx| {
        v.layers.active_cues_mut().unwrap().add(20.0);
        v.playback =
            autolight_playback::Playback::offline(v.sources.original_source().cloned().unwrap());
        v.playback.set_playing(true);
        v.history_changed(cx);
    });
    cx.update(|window, cx| {
        window.render_frame(cx);
    });
    let revision = view.read_with(cx, |v, _| v.playback.desired().revision);
    for control in ["apply-cue", "undo-cue", "redo-cue", "delete-cue"] {
        cx.update(|window, cx| {
            view.update(cx, |v, cx| {
                v.follow_playback = true;
                if control == "apply-cue" {
                    v.inspector
                        .start
                        .update(cx, |s, cx| s.set_value("21", window, cx));
                    v.inspector
                        .end
                        .update(cx, |s, cx| s.set_value("23", window, cx));
                }
                cx.notify();
            });
            window.render_frame(cx);
            window.click(control, cx);
        });
        view.read_with(cx, |v, _| {
            assert_eq!(
                v.follow_playback,
                matches!(control, "undo-cue" | "redo-cue"),
                "{control}"
            );
            assert_eq!(v.playback.desired().revision, revision);
            assert!(v.playback.desired().playing);
        });
    }
    cx.update(|window, cx| {
        view.update(cx, |v, cx| {
            v.undo_cue(&crate::app::workspace::UndoCue, window, cx);
            let id = v.layers.active_cues().unwrap().items()[0].id;
            v.layers.active_cues_mut().unwrap().select(id);
            v.follow_playback = true;
            cx.notify();
        });
    });
    let at = cx.update(|window, cx| {
        window.render_frame(cx);
        window.find("cue-start").bounds().center()
    });
    cx.simulate_click(at, Modifiers::default());
    cx.run_until_parked();
    assert!(!view.read_with(cx, |v, _| v.follow_playback));
    view.update(cx, |v, _| {
        v.follow_playback = true;
    }); // Explicit Follow resume while typing.
    cx.simulate_input("1");
    assert!(!view.read_with(cx, |v, _| v.follow_playback));
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click("follow", cx);
        window.render_frame(cx);
    });
    assert!(view.read_with(cx, |v, _| v.follow_playback));
    cx.simulate_keystrokes("space");
    assert!(!view.read_with(cx, |v, _| v.playback.desired().playing));
}

#[gpui_kit::test]
fn invalid_enter_keeps_text_focus_for_correction(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    view.update(cx, |v, cx| {
        v.layers.active_cues_mut().unwrap().add(20.0);
        v.history_changed(cx);
    });
    cx.update(|window, cx| {
        window.render_frame(cx);
        view.update(cx, |v, cx| {
            v.inspector.start.update(cx, |s, cx| s.focus(window, cx));
        });
        window.render_frame(cx);
    });
    cx.simulate_keystrokes("cmd-a");
    cx.simulate_input("90");
    cx.simulate_keystrokes("enter");
    assert!(view.read_with(cx, |v, _| v.inspector.error.is_some()));
    cx.simulate_keystrokes("backspace");
    view.read_with(cx, |v, cx| {
        assert_eq!(v.inspector.start.read(cx).value().as_str(), "9");
        assert_eq!(v.layers.active_cues().unwrap().items().len(), 1);
        assert_eq!(
            v.layers
                .active_cues()
                .unwrap()
                .selected()
                .unwrap()
                .start_frame,
            2000
        );
    });
}

#[gpui_kit::test]
fn event_lane_review_acceptance_and_rerun_preserve_authored_cues_and_audio(
    cx: &mut TestAppContext,
) {
    let (view, cx, _) = setup(cx);
    view.update(cx, |v, cx| {
        v.playback =
            autolight_playback::Playback::offline(v.sources.original_source().cloned().unwrap());
        v.playback.seek(3.0);
        v.playback.set_playing(true);
        v.layers.active_cues_mut().unwrap().add(4.0);
        let token = v
            .begin_job(v.grid_analysis_layer.unwrap_or(LayerId::Beats))
            .unwrap();
        v.publish_test_beats(
            v.grid_analysis_layer.unwrap_or(LayerId::Beats),
            &token,
            Ok(event_output()),
        );
        v.layers
            .test_record_mut(LayerId::Downbeats)
            .unwrap()
            .computation = v
            .layers
            .record(v.grid_analysis_layer.unwrap())
            .unwrap()
            .computation
            .clone();
        v.history_changed(cx);
    });
    cx.run_until_parked();
    let before = view.read_with(cx, |v, _| {
        (v.playback.desired().revision, v.preview_seconds, v.viewport)
    });
    let pps = view.read_with(cx, |v, _| v.viewport.pixels_per_second);
    let p = cx.update(|window, _| {
        let row = window.find("lane-downbeats").bounds();
        point(row.left() + px((1.25 * pps) as f32), row.center().y)
    });
    cx.simulate_mouse_down(p, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_up(p, MouseButton::Left, Modifiers::default());
    view.read_with(cx, |v, _| {
        assert_eq!(v.selected_event(), Some((LayerId::Downbeats, 1.25)))
    });
    cx.update(|window, cx| window.click("accept-event", cx));
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        assert_eq!(v.layers.active_cues().unwrap().items().len(), 2);
        let cue = v.layers.active_cues().unwrap().selected().unwrap();
        assert!(cue.is_point());
        assert_eq!(cue.start_frame, 125);
        assert_eq!(cue.provenance.as_ref().unwrap().event, "Downbeat");
        assert_eq!(v.playback.desired().revision, before.0);
        assert_eq!(v.preview_seconds, before.1);
        assert_eq!(v.viewport.start_seconds, before.2.start_seconds);
        assert_eq!(v.viewport.pixels_per_second, before.2.pixels_per_second);
    });
    cx.simulate_keystrokes("f2 cmd-a");
    cx.simulate_input("Phrase start");
    cx.simulate_keystrokes("enter");
    cx.update(|window, cx| view.update(cx, |v, cx| v.set_grid(130.0, 0.2, window, cx).unwrap()));
    view.update(cx, |v, cx| {
        assert!(v.grid_analysis().unwrap().output.is_some());
        let token = v
            .begin_job(v.grid_analysis_layer.unwrap_or(LayerId::Beats))
            .unwrap();
        v.publish_test_beats(
            v.grid_analysis_layer.unwrap_or(LayerId::Beats),
            &token,
            Ok(event_output()),
        );
        assert_eq!(
            v.layers.active_cues().unwrap().selected().unwrap().name,
            "Phrase start"
        );
        assert!(v.event_accepted(LayerId::Downbeats, 1.25));
        v.history_changed(cx);
    });
    cx.simulate_keystrokes("cmd-z cmd-z cmd-z");
    view.read_with(cx, |v, _| {
        assert_eq!(v.layers.active_cues().unwrap().items().len(), 1)
    });
}

#[gpui_kit::test]
fn command_click_accepts_multiple_events_as_one_undo_action(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    view.update(cx, |v, cx| {
        v.viewport.zoom(10.0, 0.0, v.width());
        let token = v
            .begin_job(v.grid_analysis_layer.unwrap_or(LayerId::Beats))
            .unwrap();
        v.publish_test_beats(
            v.grid_analysis_layer.unwrap_or(LayerId::Beats),
            &token,
            Ok(event_output()),
        );
        v.layers.active_cues_mut().unwrap().add(4.0);
        v.history_changed(cx);
    });
    cx.run_until_parked();
    for (time, command) in [(1.25, false), (2.25, true)] {
        let p = cx.update(|window, cx| {
            let row = window.find("lane-beats").bounds();
            point(
                row.left() + px((time * view.read(cx).viewport.pixels_per_second) as f32),
                row.center().y,
            )
        });
        let modifiers = Modifiers {
            platform: command,
            ..Modifiers::default()
        };
        cx.simulate_mouse_down(p, MouseButton::Left, modifiers);
        cx.simulate_mouse_up(p, MouseButton::Left, modifiers);
    }
    cx.update(|window, cx| window.click("accept-event", cx));
    view.read_with(cx, |v, _| {
        assert_eq!(v.layers.active_cues().unwrap().items().len(), 3)
    });
    cx.simulate_keystrokes("cmd-z");
    view.read_with(cx, |v, _| {
        assert_eq!(v.layers.active_cues().unwrap().items().len(), 1)
    });
    cx.simulate_keystrokes("cmd-shift-z");
    view.read_with(cx, |v, _| {
        assert_eq!(v.layers.active_cues().unwrap().items().len(), 3)
    });
}
