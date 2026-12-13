use crate::{
    annotations::cues::CueEditor,
    layers::{LayerId, LayerKind},
    tests::support::setup,
};
use gpui_kit::{Modifiers, MouseButton, TestAppContext, point, px, test::TestWindowExt};

#[gpui_kit::test]
fn duplicated_annotation_inspector_does_not_apply_another_rows_uncommitted_draft(
    cx: &mut TestAppContext,
) {
    let (view, cx, _) = setup(cx);
    let second = cx.update(|window, cx| {
        view.update(cx, |v, cx| {
            v.layers.active_cues_mut().unwrap().add(20.0);
            let second = v.duplicate_layer(LayerId::Annotations, window, cx).unwrap();
            v.layers.cue_mut(second).unwrap().select(1);
            second
        })
    });
    cx.update(|window, cx| {
        view.update(cx, |v, cx| v.select_layer(LayerId::Annotations, window, cx));
    });
    cx.run_until_parked();
    cx.update(|window, cx| window.click("cue-name", cx));
    cx.simulate_keystrokes("cmd-a");
    cx.simulate_input("Unapplied draft");
    cx.update(|window, cx| {
        view.update(cx, |v, cx| v.select_layer(second, window, cx));
    });
    cx.run_until_parked();
    view.read_with(cx, |v, cx| {
        assert_eq!(v.inspector.name.read(cx).value().as_ref(), "Cue 1");
        assert_eq!(v.inspector.start.read(cx).value().as_ref(), "00:20.000");
        assert_eq!(v.inspector.end.read(cx).value().as_ref(), "00:22.000");
    });
    cx.update(|window, cx| window.click("apply-cue", cx));
    view.read_with(cx, |v, _| {
        assert_eq!(
            v.layers.cue(second).unwrap().selected().unwrap().name,
            "Cue 1"
        );
        assert_eq!(
            v.layers
                .cue(LayerId::Annotations)
                .unwrap()
                .selected()
                .unwrap()
                .name,
            "Cue 1"
        );
    });
}

// Both editors deliberately start at cue ID 1. Row ownership must disambiguate them.
#[gpui_kit::test]
fn annotation_rows_paint_their_own_cues_and_hit_the_clicked_editor(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    let second = cx.update(|window, cx| {
        view.update(cx, |v, cx| {
            v.layers.active_cues_mut().unwrap().add(20.0);
            let second = v.add_layer(LayerKind::Annotations, window, cx).unwrap();
            let editor = v.layers.cue_mut(second).unwrap();
            *editor = CueEditor::new(10000, 100);
            editor.add_point(40.0, None);
            editor.add(60.0);
            editor.edit_selected("Second range", 60.0, 70.0).unwrap();
            for layer in v.layers.test_records_mut() {
                layer.header.visible = layer.id.kind() == LayerKind::Annotations;
                layer.header.height = Some(90.0);
            }
            v.layers.activate_annotation_layer(LayerId::Annotations);
            v.layers.selected = LayerId::Annotations;
            cx.notify();
            second
        })
    });
    cx.run_until_parked();
    let pps = view.read_with(cx, |v, _| v.viewport.pixels_per_second);
    let second_cue = format!("cue-{}-1", second.key());
    let target = cx.update(|window, _| {
        let first_lane = window.find("cue-lane").bounds();
        let second_lane = window.find(format!("cue-lane-{}", second.key())).bounds();
        let first = window.find(("cue", 1_u64)).bounds();
        let point_cue = window.find(second_cue.clone()).bounds();
        assert!((f32::from(first.top() - first_lane.top()) - 20.0).abs() <= 1.0);
        assert!((f32::from(point_cue.top() - second_lane.top()) - 20.0).abs() <= 1.0);
        assert!((f64::from(first.left() - first_lane.left()) - 20.0 * pps).abs() < 1.0);
        assert!(
            (f64::from(point_cue.left() - second_lane.left()) - (40.0 * pps - 6.0)).abs() < 1.0
        );
        assert!(window.try_find(("cue", 2_u64)).is_none());
        window.find(format!("cue-{}-2", second.key()));
        point(point_cue.center().x, point_cue.center().y)
    });
    cx.simulate_mouse_down(target, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_up(target, MouseButton::Left, Modifiers::default());
    view.read_with(cx, |v, _| {
        assert_eq!(v.layers.selected, second);
        assert_eq!(
            v.layers
                .active_cues()
                .unwrap()
                .selected()
                .unwrap()
                .start_frame,
            4000
        );
        assert_eq!(v.layers.cue(LayerId::Annotations).unwrap().items().len(), 1);
        assert_eq!(
            v.layers.cue(LayerId::Annotations).unwrap().items()[0].start_frame,
            2000
        );
    });
}

#[gpui_kit::test]
fn second_annotation_row_keeps_point_range_gestures_and_inline_rename_local(
    cx: &mut TestAppContext,
) {
    let (view, cx, _) = setup(cx);
    let second = cx.update(|window, cx| {
        view.update(cx, |v, cx| {
            v.layers.active_cues_mut().unwrap().add(20.0);
            let second = v.add_layer(LayerKind::Annotations, window, cx).unwrap();
            let editor = v.layers.cue_mut(second).unwrap();
            *editor = CueEditor::new(10000, 100);
            editor.add_point(40.0, None);
            editor.add(60.0);
            editor.edit_selected("Second range", 60.0, 70.0).unwrap();
            for layer in v.layers.test_records_mut() {
                layer.header.visible = layer.id.kind() == LayerKind::Annotations;
                layer.header.height = Some(90.0);
            }
            v.layers.activate_annotation_layer(LayerId::Annotations);
            v.layers.selected = LayerId::Annotations;
            cx.notify();
            second
        })
    });
    cx.run_until_parked();
    let pps = view.read_with(cx, |v, _| v.viewport.pixels_per_second);
    let range_start = cx.update(|window, _| {
        let range = window.find(format!("cue-{}-2", second.key())).bounds();
        point(range.left(), range.center().y)
    });
    let new_start = range_start + point(px((3.0 * pps) as f32), px(0.0));
    cx.simulate_mouse_down(range_start, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_move(new_start, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_up(new_start, MouseButton::Left, Modifiers::default());
    view.read_with(cx, |v, _| {
        let range = v
            .layers
            .cue(second)
            .unwrap()
            .items()
            .iter()
            .find(|cue| cue.id == 2)
            .unwrap();
        assert!((range.start_frame as i64 - 6300).abs() <= 2);
        assert_eq!(range.end_frame, 7000);
    });
    let point_cue = cx.update(|window, _| {
        window
            .find(format!("cue-{}-1", second.key()))
            .bounds()
            .center()
    });
    let moved = point_cue + point(px((2.0 * pps) as f32), px(0.0));
    cx.simulate_mouse_down(point_cue, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_move(moved, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_up(moved, MouseButton::Left, Modifiers::default());
    view.read_with(cx, |v, _| {
        let point = v
            .layers
            .cue(second)
            .unwrap()
            .items()
            .iter()
            .find(|cue| cue.id == 1)
            .unwrap();
        assert_eq!(point.start_frame, 4200);
        assert_eq!(point.end_frame, 4200);
        assert_eq!(
            v.layers.cue(LayerId::Annotations).unwrap().items()[0].start_frame,
            2000
        );
    });
    cx.update(|window, cx| window.double_click(format!("cue-{}-1", second.key()), cx));
    cx.run_until_parked();
    cx.update(|window, _| {
        let lane = window.find(format!("cue-lane-{}", second.key())).bounds();
        let rename = window.find("cue-inline-editor").bounds();
        assert!(rename.top() > lane.top() && rename.bottom() < lane.bottom());
    });
    cx.simulate_keystrokes("cmd-a");
    cx.simulate_input("Second point");
    cx.simulate_keystrokes("enter");
    view.read_with(cx, |v, _| {
        assert_eq!(
            v.layers.cue(second).unwrap().selected().unwrap().name,
            "Second point"
        );
        assert_eq!(
            v.layers.cue(LayerId::Annotations).unwrap().items()[0].name,
            "Cue 1"
        );
    });
    cx.update(|window, cx| window.click("add-point", cx));
    view.read_with(cx, |v, _| {
        assert_eq!(v.layers.selected, second);
        assert_eq!(v.layers.cue(second).unwrap().items().len(), 3);
        assert_eq!(v.layers.cue(LayerId::Annotations).unwrap().items().len(), 1);
    });
}

#[gpui_kit::test]
fn audio_rows_paint_the_shared_song_with_each_rows_theme(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    let second = cx.update(|window, cx| {
        view.update(cx, |v, cx| {
            let mut source =
                std::sync::Arc::try_unwrap(crate::tests::support::metadata_source("peaks.wav"))
                    .unwrap();
            source.levels = vec![autolight_audio::waveform::PeakLevel {
                frames_per_peak: source.frames,
                peaks: vec![autolight_audio::waveform::Peak {
                    min: -1.0,
                    max: 1.0,
                }],
            }];
            v.sources.set_original(0, std::sync::Arc::new(source));
            let second = v.add_layer(LayerKind::Audio, window, cx).unwrap();
            v.layers.appearance_mut(LayerId::Audio).unwrap().theme =
                crate::timeline::waveform::theme::by_id("blue").unwrap().id;
            v.layers.appearance_mut(second).unwrap().theme =
                crate::timeline::waveform::theme::by_id("rgb").unwrap().id;
            for layer in v.layers.test_records_mut() {
                layer.header.visible = layer.id.kind() == LayerKind::Audio;
                layer.header.height = Some(90.0);
            }
            cx.notify();
            second
        })
    });
    cx.run_until_parked();
    cx.update(|window, _| {
        let first = window
            .find("lane-audio")
            .bounds()
            .scale(window.scale_factor());
        let second = window
            .find(format!("lane-{}", second.key()))
            .bounds()
            .scale(window.scale_factor());
        let quads = window.painted_quads();
        for (row, color) in [(first, 0x80b2e4), (second, 0x707078)] {
            assert!(
                quads.iter().any(|quad| {
                    quad.background == gpui_kit::rgb(color).into()
                        && quad.bounds.top() > row.top()
                        && quad.bounds.bottom() < row.bottom()
                        && quad.bounds.size.width > row.size.width / 2.0
                }),
                "waveform color {color:x} missing from {row:?}"
            );
        }
    });
}
