use super::*;
use crate::{
    processing::event_detection::AdaptivePeakSettings as Settings,
    tests::support::{OnsetFixture as OnsetAnalysis, setup},
};
use gpui_kit::{TestAppContext, point, test::TestWindowExt};

#[gpui_kit::test]
fn layer_drag_root_order_uses_neighbor_midpoint(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    cx.update(|w, cx| {
        w.render_frame(cx);
        let from = w.find("drag-layer-energy").bounds().center();
        let destination = point(from.x, w.find("layer-beats").bounds().center().y + px(10.0));
        view.update(cx, |v, cx| {
            v.begin_layer_edit(LayerId::Energy, false, from, w, cx);
            v.preview_layer_edit(destination, cx);
            v.finish_layer_edit(w, cx);
            assert_eq!(v.layers.records()[1].id, LayerId::Beats);
            assert_eq!(
                v.layers.records()[2].id,
                LayerId::Energy,
                "a pointer below a neighbor's midpoint should place the picked layer after it"
            );
        });
    });
}

#[gpui_kit::test]
fn layer_drag_boundary_jitter_keeps_placement_until_deliberate_crossing(cx: &mut TestAppContext) {
    use gpui_kit::{Modifiers, MouseButton};
    let (view, cx, _) = setup(cx);
    let (from, boundary) = cx.update(|w, cx| {
        w.render_frame(cx);
        let from = w.find("drag-layer-energy").bounds().center();
        let boundary = w.find("layer-beats").bounds().center().y;
        (from, point(from.x, boundary))
    });
    cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_move(
        boundary - point(px(0.0), px(2.0)),
        MouseButton::Left,
        Modifiers::default(),
    );
    for delta in [2.0, -1.0, 3.0, -2.0, 1.0] {
        cx.executor()
            .advance_clock(std::time::Duration::from_millis(30));
        cx.simulate_mouse_move(
            boundary + point(px(0.0), px(delta)),
            MouseButton::Left,
            Modifiers::default(),
        );
        cx.update(|w, cx| w.render_frame(cx));
        view.read_with(cx, |v, _| {
            assert_eq!(
                v.current_drop().filter(|d| d.valid).map(|d| d.at),
                Some(Placement {
                    parent: Some(LayerId::Audio),
                    before: Some(LayerId::Beats)
                }),
                "small pointer corrections must keep the selected gap"
            );
            let EditKind::Reorder { motion, .. } = &v.layer_edit.as_ref().unwrap().kind else {
                panic!()
            };
            assert_eq!(motion.builds, 1, "jitter must reuse the projected rows");
        });
    }
    cx.simulate_mouse_move(
        boundary + point(px(0.0), px(12.0)),
        MouseButton::Left,
        Modifiers::default(),
    );
    view.read_with(cx, |v, _| {
        let EditKind::Reorder { motion, .. } = &v.layer_edit.as_ref().unwrap().kind else {
            panic!()
        };
        assert_eq!(
            motion.builds, 2,
            "crossing the boundary must rebuild the rows"
        );
        assert_eq!(
            v.current_drop().filter(|d| d.valid).map(|d| d.at),
            Some(Placement {
                parent: Some(LayerId::Audio),
                before: Some(LayerId::Downbeats)
            })
        )
    });
    cx.simulate_mouse_move(
        boundary - point(px(0.0), px(2.0)),
        MouseButton::Left,
        Modifiers::default(),
    );
    view.read_with(cx, |v, _| {
        assert_eq!(
            v.current_drop().filter(|d| d.valid).map(|d| d.at),
            Some(Placement {
                parent: Some(LayerId::Audio),
                before: Some(LayerId::Downbeats)
            })
        )
    });
    let final_position = boundary - point(px(0.0), px(12.0));
    cx.simulate_mouse_move(final_position, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_up(final_position, MouseButton::Left, Modifiers::default());
    view.read_with(cx, |v, _| {
        assert_eq!(v.layers.records()[1].id, LayerId::Energy);
        assert_eq!(v.layers.records()[2].id, LayerId::Changes);
        assert_eq!(v.layers.records()[3].id, LayerId::Beats);
        assert!(v.layer_edit.is_none());
    });
}

#[gpui_kit::test]
fn layer_drag_invalid_hover_keeps_gap_but_rejects_drop(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    let (from, before, invalid, original) = cx.update(|w, cx| {
        w.render_frame(cx);
        let beat = w.find("layer-beats").bounds();
        let x = view.read(cx).timeline_bounds.origin.x - px(60.0);
        (
            w.find("drag-layer-energy").bounds().center(),
            point(x, beat.top() + px(2.0)),
            point(x, beat.center().y),
            view.read(cx).layers.records().to_vec(),
        )
    });
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            v.begin_layer_edit(LayerId::Energy, false, from, w, cx);
            v.preview_layer_edit(before, cx);
        })
    });
    cx.executor()
        .advance_clock(std::time::Duration::from_millis(250));
    let preview = view.update(cx, |v, cx| {
        v.advance_layer_animation(cx.background_executor().now());
        v.layer_rows()
            .iter()
            .map(|r| (r.layer.id, r.top, r.height))
            .collect::<Vec<_>>()
    });
    view.update(cx, |v, cx| v.preview_layer_edit(invalid, cx));
    cx.executor()
        .advance_clock(std::time::Duration::from_millis(250));
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            v.advance_layer_animation(cx.background_executor().now());
            assert!(v.layer_drop_target().is_some_and(|(_, valid)| !valid));
            assert_eq!(
                v.layer_rows()
                    .iter()
                    .map(|r| (r.layer.id, r.top, r.height))
                    .collect::<Vec<_>>(),
                preview,
                "invalid hover must not close the last preview gap"
            );
            v.finish_layer_edit(w, cx);
            assert_eq!(
                v.layers.records(),
                original,
                "an invalid hover must still reject the drop"
            );
        })
    });
}

#[gpui_kit::test]
fn layer_drag_shared_geometry(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    cx.update(|w, cx| {
        w.render_frame(cx);
        let from = w.find("drag-layer-energy").bounds().center();
        let to = w.find("layer-beats").bounds().origin + point(px(28.0), px(2.0));
        view.update(cx, |v, cx| {
            v.begin_layer_edit(LayerId::Energy, false, from, w, cx);
            v.preview_layer_edit(to, cx);
        });
        w.render_frame(cx);
        let ghost = w.find("layer-drag-ghost").bounds();
        assert_eq!(ghost.right(), view.read(cx).timeline_bounds.right());
        assert!(w.try_find("layer-energy").is_none());
        for id in ["audio", "beats", "downbeats"] {
            let rail = w.find(format!("layer-{id}")).bounds();
            let lane = w.find(format!("lane-{id}")).bounds();
            assert_eq!(
                (rail.top(), rail.size.height),
                (lane.top(), lane.size.height)
            );
        }
    });
}

#[gpui_kit::test]
fn layer_drag_invalid_or_cancelled(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    let before = view.read_with(cx, |v, _| v.layers.records().to_vec());
    cx.update(|w, cx| {
        w.render_frame(cx);
        let from = w.find("drag-layer-energy").bounds().center();
        view.update(cx, |v, cx| {
            v.begin_layer_edit(LayerId::Energy, false, from, w, cx);
            v.preview_layer_edit(point(px(-50.0), px(-50.0)), cx);
            v.finish_layer_edit(w, cx);
        });
    });
    view.read_with(cx, |v, _| assert_eq!(v.layers.records(), before));
}

#[gpui_kit::test]
fn layer_drag_subtree_gap_and_animation(cx: &mut TestAppContext) {
    use crate::processing::onset_detection::dsp::Strength;
    use std::sync::Arc;
    let (view, cx, _) = setup(cx);
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            v.layers.resize(LayerId::Audio, 90.0);
            v.layers.resize(LayerId::OnsetStrength, 100.0);
            v.layers.resize(LayerId::Events, 40.0);
            crate::tests::support::install_event_scene(
                v,
                LayerId::Events,
                OnsetAnalysis {
                    events: vec![1.25],
                    curve: Arc::new(Strength::new(vec![0.0; 2000], 0.05, 100.0).unwrap()),
                    settings: Settings::default(),
                },
            );
            v.begin_job(LayerId::Energy).unwrap();
            cx.notify();
            let _ = w;
        })
    });
    let (from, to, beat_top, before, binding, output) = cx.update(|w, cx| {
        w.render_frame(cx);
        let from = w.find("drag-layer-onset-strength").bounds().center();
        let to = w.find("layer-beats").bounds().origin + point(px(28.0), px(2.0));
        view.read_with(cx, |v, _| {
            (
                from,
                to,
                v.committed_layer_rows()
                    .into_iter()
                    .find(|r| r.layer.id == LayerId::Beats)
                    .unwrap()
                    .top,
                v.layers.records().to_vec(),
                v.layers.binding(LayerId::Events),
                v.layers
                    .events_result(&LayerId::Events)
                    .unwrap()
                    .output
                    .clone()
                    .unwrap(),
            )
        })
    });
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            v.begin_layer_edit(LayerId::OnsetStrength, false, from, w, cx);
            v.preview_layer_edit(to, cx);
            let p = v.layer_drag_preview().unwrap();
            assert_eq!(p.gap_height, 140.0);
            assert_eq!(p.picked_up.len(), 2);
            assert_eq!(p.picked_up[1].top, 100.0);
            assert_eq!(
                p.top,
                v.committed_layer_rows()
                    .into_iter()
                    .find(|r| r.layer.id == LayerId::OnsetStrength)
                    .unwrap()
                    .top
                    + f32::from(to.y - from.y)
            );
            assert_eq!(v.layers.records(), before);
            assert_eq!(v.layers.binding(LayerId::Events), binding);
        })
    });
    cx.run_until_parked();
    cx.executor()
        .advance_clock(std::time::Duration::from_millis(70));
    view.update(cx, |v, cx| {
        v.advance_layer_animation(cx.background_executor().now());
    });
    view.read_with(cx, |v, _| {
        let top = v
            .layer_rows()
            .into_iter()
            .find(|r| r.layer.id == LayerId::Beats)
            .unwrap()
            .top;
        assert!(
            top > beat_top && top < beat_top + 70.0,
            "neighbors should ease into the move instead of covering most of it immediately"
        );
    });
    cx.executor()
        .advance_clock(std::time::Duration::from_millis(150));
    cx.run_until_parked();
    view.update(cx, |v, cx| {
        v.advance_layer_animation(cx.background_executor().now());
    });
    cx.update(|w, cx| {
        w.render_frame(cx);
        for id in ["onset-strength", "events"] {
            let rail = w.find(format!("ghost-layer-{id}")).bounds();
            let lane = w.find(format!("ghost-lane-{id}")).bounds();
            assert_eq!(
                (rail.top(), rail.size.height),
                (lane.top(), lane.size.height)
            );
            assert!(w.try_find(format!("layer-{id}")).is_none());
        }
        let rail = w.find("layer-energy").bounds();
        let lane = w.find("lane-energy").bounds();
        let sheen = w.find("processing-row-energy").bounds();
        assert_eq!(
            (rail.top(), rail.size.height),
            (lane.top(), lane.size.height)
        );
        assert_eq!(sheen.top(), rail.top());
        view.read_with(cx, |v, _| {
            assert_eq!(
                v.layer_rows()
                    .into_iter()
                    .find(|r| r.layer.id == LayerId::Beats)
                    .unwrap()
                    .top,
                beat_top + 140.0
            );
            assert_eq!(v.layers.records(), before);
            assert!(Arc::ptr_eq(
                v.layers
                    .events_result(&LayerId::Events)
                    .unwrap()
                    .output
                    .as_ref()
                    .unwrap(),
                &output
            ));
        });
    });
    cx.simulate_keystrokes("escape");
    cx.update(|w, cx| {
        w.render_frame(cx);
        assert!(w.try_find("layer-drag-ghost").is_none());
    });
    view.read_with(cx, |v, _| {
        assert_eq!(v.layers.records(), before);
        assert_eq!(v.layers.binding(LayerId::Events), binding);
    });
}

#[gpui_kit::test]
fn layer_drag_finishes_once_and_hidden_descendants_follow(cx: &mut TestAppContext) {
    use crate::layers::LayerKind;
    let (view, cx, _) = setup(cx);
    let hidden = cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            let hidden = v
                .add_child_layer(LayerKind::Annotations, LayerId::OnsetStrength, w, cx)
                .unwrap();
            v.change_layer(hidden, false, w, cx);
            v.select_layer(LayerId::OnsetStrength, w, cx);
            hidden
        })
    });
    let before = view.read_with(cx, |v, _| v.layers.binding(hidden));
    cx.update(|w, cx| {
        w.render_frame(cx);
        let from = w.find("drag-layer-onset-strength").bounds().center();
        let to = w.find("layer-beats").bounds().origin + point(px(28.0), px(2.0));
        view.update(cx, |v, cx| {
            v.begin_layer_edit(LayerId::OnsetStrength, false, from, w, cx);
            v.preview_layer_edit(to, cx);
            assert_eq!(v.layer_drag_preview().unwrap().picked_up.len(), 2);
            v.finish_layer_edit(w, cx);
        });
        let committed = view.read(cx).layers.records().to_vec();
        view.update(cx, |v, cx| v.finish_layer_edit(w, cx));
        assert_eq!(view.read(cx).layers.records(), committed);
        assert_eq!(committed[1].id, LayerId::OnsetStrength);
        assert_eq!(committed[2].id, LayerId::Events);
        assert_eq!(committed[3].id, hidden);
        assert_eq!(view.read(cx).layers.binding(hidden), before);
        w.render_frame(cx);
        assert!(w.try_find("layer-drag-ghost").is_none());
    });
}

#[gpui_kit::test]
fn layer_drag_audio_copy_keeps_source_detail_and_transport(cx: &mut TestAppContext) {
    use gpui_kit::{Modifiers, MouseButton};
    let (view, cx, _) = setup(cx);
    cx.update(|_, cx| {
        view.update(cx, |v, _| {
            v.playback = autolight_playback::Playback::offline(
                v.sources.original_source().cloned().unwrap(),
            );
            v.playback.set_playing(true);
        })
    });
    let (from, to, before, binding, revision, source) = cx.update(|w, cx| {
        w.render_frame(cx);
        let from = w.find("drag-layer-audio").bounds().center();
        let to = w.find("layer-beats").bounds().origin + point(px(28.0), px(2.0));
        view.read_with(cx, |v, _| {
            (
                from,
                to,
                v.layers.records().to_vec(),
                v.layers.binding(LayerId::Audio),
                v.playback.desired().revision,
                v.audio_source(LayerId::Audio).unwrap().source.clone(),
            )
        })
    });
    cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_move(to, MouseButton::Left, Modifiers::default());
    cx.update(|w, cx| {
        w.render_frame(cx);
        assert!(w.try_find("listen-layer-audio").is_none());
        assert!(w.try_find("waveform-theme-audio").is_none());
        let rail = w.find("ghost-layer-audio").bounds();
        let lane = w.find("ghost-lane-audio").bounds();
        assert_eq!(
            (rail.top(), rail.size.height),
            (lane.top(), lane.size.height)
        );
        view.read_with(cx, |v, _| {
            assert_eq!(v.layers.records(), before);
            assert_eq!(v.layers.binding(LayerId::Audio), binding);
            assert_eq!(v.playback.desired().revision, revision);
            assert!(std::sync::Arc::ptr_eq(
                &source,
                &v.audio_source(LayerId::Audio).unwrap().source
            ));
        });
    });
    cx.simulate_keystrokes("escape");
    cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::default());
    view.read_with(cx, |v, _| assert_eq!(v.layers.records(), before));
}

#[gpui_kit::test]
fn layer_drag_collapsed_source_stays_folded_and_target_opens_only_on_drop(cx: &mut TestAppContext) {
    use crate::layers::LayerKind;
    let (view, cx, _) = setup(cx);
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            let target = v.add_layer(LayerKind::Percussive, w, cx).unwrap();
            v.change_layer(target, true, w, cx);
            v.change_layer(LayerId::OnsetStrength, true, w, cx);
            v.show_added_layer(target);
            let row = v
                .committed_layer_rows()
                .into_iter()
                .find(|r| r.layer.id == target)
                .unwrap();
            let position = point(
                v.timeline_bounds.origin.x - px(60.0),
                v.timeline_bounds.origin.y + px(row.top + row.height / 2.0),
            );
            let from = position + point(px(0.0), px(-25.0));
            let before = v.layers.records().to_vec();
            v.begin_layer_edit(LayerId::OnsetStrength, false, from, w, cx);
            v.preview_layer_edit(position, cx);
            assert_eq!(v.layer_drag_preview().unwrap().picked_up.len(), 1);
            assert_eq!(v.layer_drag_preview().unwrap().gap_height, 22.0);
            assert_eq!(v.layers.records(), before);
            v.finish_layer_edit(w, cx);
            assert_eq!(
                v.layers.binding(LayerId::OnsetStrength).unwrap().parent,
                Some(target)
            );
            assert!(
                v.layers
                    .records()
                    .iter()
                    .find(|l| l.id == LayerId::OnsetStrength)
                    .unwrap()
                    .collapsed
            );
            assert!(
                !v.layers
                    .records()
                    .iter()
                    .find(|l| l.id == target)
                    .unwrap()
                    .collapsed
            );
            assert!(!v.layer_rows().iter().any(|r| r.layer.id == LayerId::Events));
        })
    });
}

#[gpui_kit::test]
fn layer_frame_builds_rows_once_for_all_renderers(cx: &mut TestAppContext) {
    use gpui_kit::{IntoElement, Render};
    let (view, cx, _) = setup(cx);
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            let before = v.layers.row_builds.get();
            let _ = v.render(w, cx).into_any_element();
            assert_eq!(
                v.layers.row_builds.get() - before,
                1,
                "composition rebuilt the visible row set"
            );
        });
    });
}

#[gpui_kit::test]
fn layer_frame_builds_one_preview_during_a_subtree_drag(cx: &mut TestAppContext) {
    use gpui_kit::{IntoElement, Render};
    let (view, cx, _) = setup(cx);
    cx.update(|w, cx| {
        let from = w.find("drag-layer-energy").bounds().center();
        let to = w.find("layer-beats").bounds().origin + point(px(28.0), px(2.0));
        view.update(cx, |v, cx| {
            v.begin_layer_edit(LayerId::Energy, false, from, w, cx);
            v.preview_layer_edit(to, cx);
            assert!(v.layer_drag_preview().is_some());
            let before = v.perf.borrow().layer_preview_builds;
            let _ = v.render(w, cx).into_any_element();
            assert_eq!(
                v.perf.borrow().layer_preview_builds - before,
                1,
                "rail, timeline, processing and ghost rebuilt the drag preview"
            );
        });
    });
}
