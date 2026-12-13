use crate::{
    layers::{LayerId, LayerKind},
    processing::inputs::audio::AudioInput,
    tests::support::setup,
};
use gpui_kit::{Modifiers, MouseButton, TestAppContext, point, px, size, test::TestWindowExt};
use std::{sync::Arc, sync::atomic::Ordering};

#[gpui_kit::test]
fn nested_review_duplicate_hpss_inspector_marks_retained_output_stale(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    let (_dir, source) = crate::tests::support::pcm_fixture(1, 8193);
    let (p, _) = crate::tests::support::pair(&view, cx, Arc::new(source));
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            let clone = v.duplicate_layer(p, w, cx).unwrap();
            let copied = v.layers.subtree_ids(clone)[1];
            let retained = v
                .layers
                .hpss_result(&copied)
                .unwrap()
                .completed
                .output
                .as_ref()
                .unwrap();
            assert!(
                v.source_is_current(retained),
                "the original provider still owns this retained waveform"
            );
            assert!(v.analysis_source(copied).is_ok());
            assert!(v.input_stale(copied));
            assert!(v.resolve_source(AudioInput::Layer(copied)).is_err());
            v.select_layer(copied, w, cx);
        })
    });
    cx.run_until_parked();
    cx.update(|w, _| {
        let status = w.find("hpss-status").label().unwrap().to_owned();
        assert!(
            status.contains("Input changed — separate again"),
            "{status}"
        );
    });
    cx.update(|w, cx| view.update(cx, |v, cx| v.separate_audio(w, cx)));
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        assert!(!v.input_stale(v.layers.selected));
        assert!(
            v.resolve_source(AudioInput::Layer(v.layers.selected))
                .is_ok()
        );
    });
    cx.update(|w, _| {
        assert!(
            !w.find("hpss-status")
                .label()
                .unwrap()
                .contains("Input changed")
        )
    });
}

#[gpui_kit::test]
fn nested_ui_tree_drag_and_geometry(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    cx.simulate_resize(size(px(820.0), px(460.0)));
    let (p, h, energy) = cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            for id in v.layers.records().iter().map(|l| l.id).collect::<Vec<_>>() {
                if id != LayerId::Audio {
                    v.remove_layer(id, w, cx);
                }
            }
            let p = v
                .add_child_layer(LayerKind::Percussive, LayerId::Audio, w, cx)
                .unwrap();
            let h = v.add_child_layer(LayerKind::Harmonic, p, w, cx).unwrap();
            let energy = v.add_child_layer(LayerKind::Energy, h, w, cx).unwrap();
            assert!(
                v.add_child_layer(LayerKind::Harmonic, energy, w, cx)
                    .is_err()
            );
            for id in [LayerId::Audio, p, h, energy] {
                v.layers.resize(id, 42.0);
            }
            v.layer_offset = 0.0;
            cx.notify();
            (p, h, energy)
        })
    });
    cx.run_until_parked();
    cx.update(|w, cx| {
        for id in [LayerId::Audio, p, h, energy] {
            let rail = w.find(format!("layer-{}", id.key())).bounds();
            let lane = w.find(format!("lane-{}", id.key())).bounds();
            assert_eq!(
                (rail.top(), rail.size.height),
                (lane.top(), lane.size.height)
            );
        }
        view.update(cx, |v, cx| v.change_layer(p, true, w, cx));
    });
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        assert_eq!(v.layers.selected, p);
        assert!(!v.layer_rows().iter().any(|r| r.layer.id == h));
        assert_eq!(v.layers.binding(energy).unwrap().parent, Some(h));
    });
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            v.layers.reveal(energy);
            v.select_layer(energy, w, cx);
        })
    });
    cx.run_until_parked();
    // The minimum-size geometry is checked above; make both drag endpoints visible.
    cx.simulate_resize(size(px(820.0), px(740.0)));
    view.update(cx, |v, cx| {
        v.layer_offset = 0.0;
        v.reveal_layer = None;
        cx.notify();
    });
    cx.run_until_parked();
    let (from, inside) = cx.update(|w, _| {
        (
            w.find(format!("drag-layer-{}", energy.key()))
                .bounds()
                .center(),
            w.find(format!("layer-{}", p.key())).bounds().center(),
        )
    });
    cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_move(inside, MouseButton::Left, Modifiers::default());
    assert_eq!(
        view.read_with(cx, |v, _| v.layers.binding(energy).unwrap().parent),
        Some(h)
    );
    cx.simulate_keystrokes("escape");
    cx.simulate_mouse_up(inside, MouseButton::Left, Modifiers::default());
    assert_eq!(
        view.read_with(cx, |v, _| v.layers.binding(energy).unwrap().parent),
        Some(h)
    );
    let (from, inside) = cx.update(|w, cx| {
        w.render_frame(cx);
        (
            w.find(format!("drag-layer-{}", energy.key()))
                .bounds()
                .center(),
            w.find(format!("layer-{}", p.key())).bounds().center(),
        )
    });
    cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::default());
    view.read_with(cx, |v, _| {
        assert!(
            v.layer_edit.is_some(),
            "from={from:?} inside={inside:?} timeline={:?}",
            v.timeline_bounds
        )
    });
    cx.simulate_mouse_move(inside, MouseButton::Left, Modifiers::default());
    view.read_with(cx, |v, _| {
        assert_eq!(
            v.layer_drop_feedback(),
            Some(format!("Inside {}", v.layers.name(p)).as_str())
        )
    });
    cx.update(|w, cx| {
        w.render_frame(cx);
        let ghost = w.find("layer-drag-ghost").bounds();
        assert_eq!(ghost.right(), view.read(cx).timeline_bounds.right());
        assert!(w.try_find(format!("layer-{}", energy.key())).is_none());
    });
    cx.simulate_mouse_up(inside, MouseButton::Left, Modifiers::default());
    assert_eq!(
        view.read_with(cx, |v, _| v.layers.binding(energy).unwrap().parent),
        Some(p)
    );
    // Collapsed target's after-drop must skip its entire hidden subtree.
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            v.change_layer(p, true, w, cx);
            let row = v
                .layer_rows()
                .into_iter()
                .find(|r| r.layer.id == p)
                .unwrap();
            let to = point(
                v.timeline_bounds.origin.x - px(80.0),
                v.timeline_bounds.origin.y + px(row.top + row.height - 1.0),
            );
            let from = point(to.x, v.timeline_bounds.origin.y + px(40.0));
            // Root Original cannot nest; sibling after P at Audio depth is rejected.
            v.begin_layer_edit(LayerId::Audio, false, from, w, cx);
            v.preview_layer_edit(to, cx);
            assert!(v.layer_drop_feedback().unwrap().contains("descendants"));
            v.finish_layer_edit(w, cx);
            assert_eq!(v.layers.binding(LayerId::Audio).unwrap().parent, None);
            // A processor cannot move to the root gutter, even when collapsed.
            v.begin_layer_edit(p, false, to, w, cx);
            v.preview_layer_edit(
                point(
                    v.timeline_bounds.origin.x - px(175.0),
                    v.timeline_bounds.origin.y + px(39.0),
                ),
                cx,
            );
            v.finish_layer_edit(w, cx);
            assert_eq!(v.layers.records()[0].id, LayerId::Audio);
            assert_eq!(v.layers.binding(p).unwrap().parent, Some(LayerId::Audio));
            v.layers.reveal(p);
            v.select_layer(p, w, cx);
        })
    });
    cx.run_until_parked();
    // Child menu is filtered and keyboard-operable.
    cx.update(|w, cx| w.click(format!("add-child-layer-{}", p.key()), cx));
    cx.update(|w, cx| {
        assert!(w.try_find("add-child-audio").is_none());
        for _ in 0..48 {
            w.focus_next(cx);
            w.render_frame(cx);
            if w.find("add-child-onset-strength").focused() == Some(true) {
                break;
            }
        }
        assert_eq!(w.find("add-child-onset-strength").focused(), Some(true));
    });
    cx.simulate_keystrokes("enter");
    view.read_with(cx, |v, _| {
        assert_eq!(v.layers.selected.kind(), LayerKind::OnsetStrength);
        assert_eq!(v.layers.binding(v.layers.selected).unwrap().parent, Some(p));
    });
}

#[gpui_kit::test]
fn nested_ui_duplicate_remove_and_pending_prompt(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    let (_dir, source) = crate::tests::support::pcm_fixture(1, 8193);
    let (p, h) = crate::tests::support::pair(&view, cx, Arc::new(source));
    let (annotation, clone, cloned_h, cloned_annotation) = cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            let annotation = v.add_child_layer(LayerKind::Annotations, h, w, cx).unwrap();
            v.layers.active_cues_mut().unwrap().add_point(0.1, None);
            let cue_id = v.layers.active_cues().unwrap().items()[0].id;
            v.layers
                .active_cues_mut()
                .unwrap()
                .rename(cue_id, "Authored")
                .unwrap();
            let clone = v.duplicate_layer(p, w, cx).unwrap();
            let ids = v.layers.subtree_ids(clone);
            assert_eq!(ids.len(), 3);
            let cloned_h = ids[1];
            let cloned_annotation = ids[2];
            assert_eq!(v.layers.binding(cloned_h).unwrap().parent, Some(clone));
            assert!(v.resolve_source(AudioInput::Layer(clone)).is_ok());
            assert!(v.resolve_source(AudioInput::Layer(cloned_h)).is_err());
            assert!(
                v.layers
                    .hpss_result(&cloned_h)
                    .unwrap()
                    .completed
                    .output
                    .is_some(),
                "stale waveform stays visible"
            );
            assert!(v.input_stale(cloned_h));
            assert_eq!(
                v.layers.cue(cloned_annotation).unwrap().items()[0].name,
                "Authored"
            );
            v.layers.activate_annotation_layer(cloned_annotation);
            v.layers.active_cues_mut().unwrap().add_point(0.15, None);
            assert_eq!(v.layers.cue(annotation).unwrap().items().len(), 1);
            v.request_remove_layer(clone, w, cx);
            (annotation, clone, cloned_h, cloned_annotation)
        })
    });
    cx.simulate_prompt_answer("Cancel");
    cx.run_until_parked();
    assert_eq!(
        view.read_with(cx, |v, _| v.layers.subtree_ids(clone).len()),
        3
    );
    let clears = view.read_with(cx, |v, _| v.spectrogram.borrow().clear_calls);
    cx.update(|w, cx| view.update(cx, |v, cx| v.request_remove_layer(clone, w, cx)));
    cx.simulate_prompt_answer("Remove layers");
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        assert_eq!(v.spectrogram.borrow().clear_calls - clears, 1);
        for id in [clone, cloned_h, cloned_annotation] {
            assert!(v.layers.binding(id).is_none());
            assert!(v.layers.hpss_result(&id).is_none());
            assert!(v.layers.cue(id).is_none());
            assert!(v.label_editor(id).is_none());
            assert_eq!(v.layer_activity.intensity(id, 0.0), 0.0);
        }
        assert_eq!(v.layers.cue(annotation).unwrap().items().len(), 1);
    });
    // A pending answer from another track must not delete current layers.
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            v.request_remove_layer(p, w, cx);
            let revision = v.import.begin();
            let source = v.sources.original_source().cloned().unwrap();
            v.finish_import(revision, Ok(source), std::time::Duration::ZERO, cx);
        })
    });
    let after = view.read_with(cx, |v, _| v.layers.records().to_vec());
    cx.simulate_prompt_answer("Remove layers");
    cx.run_until_parked();
    view.read_with(cx, |v, _| assert_eq!(v.layers.records(), after));
}

#[gpui_kit::test]
fn nested_ui_active_audio_removal(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    let (_dir, source) = crate::tests::support::pcm_fixture(1, 8193);
    let (p, h) = crate::tests::support::pair(&view, cx, Arc::new(source));
    let (path, reader, token, load) = cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            let output = v.audio_source(h).unwrap();
            let path = output.source.audio_path().to_path_buf();
            let reader = (output.source.clone(), output.source.open_audio().unwrap());
            v.detail.borrow_mut().set_sources(vec![output.clone()]);
            let mut zoom = v.viewport;
            zoom.pixels_per_second = 10000.0;
            v.detail.borrow_mut().request(&zoom, 100.0, 1.0);
            let load = v.detail.borrow_mut().next_batch().unwrap().pop().unwrap();
            v.playback = autolight_playback::Playback::offline(
                v.sources.original_source().cloned().unwrap(),
            );
            v.playback.seek(0.1);
            v.listen_to(AudioInput::Layer(h), cx);
            v.playback.set_playing(true);
            let child = crate::tests::support::add_under(v, LayerKind::Events, h, w, cx);

            let token = v
                .jobs
                .get(&child)
                .unwrap()
                .token()
                .cloned()
                .unwrap_or_else(|| v.begin_job(child).unwrap());
            let desired = v.playback.desired();
            let heard = autolight_playback::Snapshot {
                revision: desired.revision,
                source_revision: desired.source_revision,
                seek_revision: desired.seek_revision,
                seconds: 0.1,
                playing: true,
                error: None,
            };
            v.layer_activity
                .update(&desired, &heard, [(child, Some(0.1))]);
            assert_eq!(v.layer_activity.intensity(child, 0.1), 1.0);
            v.remove_layer(p, w, cx);
            assert!(token.load(Ordering::Relaxed));
            assert_eq!(v.audition, AudioInput::Original);
            assert!(v.playback.desired().playing);
            assert_eq!(v.playback.desired().seconds, 0.1);
            assert!(v.resolve_source(AudioInput::Layer(p)).is_err());
            assert!(v.resolve_source(AudioInput::Original).is_ok());
            assert!(v.layers.events_result(&child).is_none());
            assert_eq!(v.layer_activity.intensity(child, 0.1), 0.0);
            (path, reader, token, load)
        })
    });
    cx.run_until_parked();
    assert!(token.load(Ordering::Relaxed));
    assert!(path.exists(), "active reader owns temporary audio");
    let tile = autolight_audio::waveform::detail::read_tile(&load.source, load.index);
    view.update(cx, |v, _| {
        v.detail.borrow_mut().finish(&load, tile);
        assert!(v.detail.borrow().peak(load.key, 0, 1).is_none());
    });
    drop(reader);
    assert!(path.exists(), "pending load still owns its source");
    drop(load);
    assert!(path.exists(), "Undo retains the deleted branch's audio");
    view.update(cx, |v, _| v.history.clear());
    assert!(
        !path.exists(),
        "teardown must release all retained state and cache owners"
    );
}

#[gpui_kit::test]
fn nested_ui_drop_zones_deep_paths_and_failed_import(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    cx.simulate_resize(size(px(820.0), px(460.0)));
    let (p, h, annotation, energy) = cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            let p = v.add_layer(LayerKind::Percussive, w, cx).unwrap();
            let h = v.add_child_layer(LayerKind::Harmonic, p, w, cx).unwrap();
            let annotation = v.add_child_layer(LayerKind::Annotations, h, w, cx).unwrap();
            let energy = v.add_layer(LayerKind::Energy, w, cx).unwrap();
            let token = v.begin_job(energy).unwrap();
            v.layers.reveal(h);
            // Invalid hover and cancellation leave a running processor untouched.
            let anchor = point(
                v.timeline_bounds.origin.x - px(80.0),
                v.timeline_bounds.origin.y + px(39.0),
            );
            v.show_added_layer(annotation);
            let row = v
                .layer_rows()
                .into_iter()
                .find(|r| r.layer.id == annotation)
                .unwrap();
            let target = point(
                anchor.x,
                v.timeline_bounds.origin.y + px(row.top + row.height / 2.0),
            );
            v.begin_layer_edit(energy, false, anchor, w, cx);
            v.preview_layer_edit(target, cx);
            assert!(v.layer_drop_feedback().unwrap().contains("audio parent"));
            v.cancel_layer_edit();
            assert!(!token.load(Ordering::Relaxed));
            v.show_added_layer(h);
            v.begin_layer_edit(p, false, anchor, w, cx);
            let row = v
                .layer_rows()
                .into_iter()
                .find(|r| r.layer.id == h)
                .unwrap();
            v.preview_layer_edit(
                point(
                    anchor.x,
                    v.timeline_bounds.origin.y + px(row.top + row.height / 2.0),
                ),
                cx,
            );
            assert!(v.layer_drop_feedback().unwrap().contains("descendants"));
            v.finish_layer_edit(w, cx);
            assert_eq!(v.layers.binding(p).unwrap().parent, Some(LayerId::Audio));
            v.change_layer(p, true, w, cx);
            v.show_added_layer(p);
            let row = v
                .layer_rows()
                .into_iter()
                .find(|r| r.layer.id == p)
                .unwrap();
            v.begin_layer_edit(energy, false, anchor, w, cx);
            v.preview_layer_edit(
                point(
                    anchor.x,
                    v.timeline_bounds.origin.y + px(row.top + row.height - 0.5),
                ),
                cx,
            );
            v.finish_layer_edit(w, cx);
            let ids = v.layers.records().iter().map(|l| l.id).collect::<Vec<_>>();
            let i = ids.iter().position(|id| *id == p).unwrap();
            assert_eq!(&ids[i..i + 4], &[p, h, annotation, energy]);
            assert!(
                !token.load(Ordering::Relaxed),
                "sibling reorder preserves binding and jobs"
            );
            v.show_added_layer(p);
            v.begin_layer_edit(energy, false, anchor + point(px(0.0), px(20.0)), w, cx);
            let row = v
                .layer_rows()
                .into_iter()
                .find(|r| r.layer.id == p)
                .unwrap();
            v.preview_layer_edit(
                point(anchor.x, v.timeline_bounds.origin.y + px(row.top + 0.5)),
                cx,
            );
            v.finish_layer_edit(w, cx);
            let ids = v.layers.records().iter().map(|l| l.id).collect::<Vec<_>>();
            assert!(ids.iter().position(|id| *id == energy) < ids.iter().position(|id| *id == p));
            v.layers.reveal(annotation);
            v.layers.resize(h, 87.0);
            v.change_layer(p, false, w, cx);
            assert!(!v.layer_rows().iter().any(|r| r.layer.id == h));
            v.layers.activate_annotation_layer(annotation);
            v.reveal_annotation_layer(w, cx);
            assert!(v.layers.expanded(h));
            assert_eq!(
                v.layers
                    .records()
                    .iter()
                    .find(|l| l.id == h)
                    .unwrap()
                    .height,
                Some(87.0)
            );
            let tree = v.layers.records().to_vec();
            let revision = v.import.begin();
            v.finish_import(
                revision,
                Err("test replacement failed".into()),
                std::time::Duration::ZERO,
                cx,
            );
            assert_eq!(v.layers.records(), tree);
            (p, h, annotation, energy)
        })
    });
    // Deep indentation stays bounded; complete ancestry is accessible.
    let deep = cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            let mut parent = h;
            for _ in 0..10 {
                parent = v
                    .add_child_layer(LayerKind::Harmonic, parent, w, cx)
                    .unwrap();
            }
            v.select_layer(parent, w, cx);
            parent
        })
    });
    cx.run_until_parked();
    cx.update(|w, cx| {
        let label = w
            .find(format!("select-layer-{}", deep.key()))
            .label()
            .unwrap()
            .to_owned();
        assert!(
            label.contains(&view.read(cx).layers.name(p))
                && label.contains(&view.read(cx).layers.name(h))
                && label.contains(&view.read(cx).layers.name(deep))
        );
        let rail = w.find(format!("layer-{}", deep.key())).bounds();
        let grip = w.find(format!("drag-layer-{}", deep.key())).bounds();
        assert!(grip.left() - rail.left() <= px(66.0));
        assert!(
            w.find(format!("select-layer-{}", deep.key()))
                .bounds()
                .size
                .width
                > px(30.0)
        );
        view.update(cx, |v, cx| {
            // Global history restores the nested target and keeps surviving annotations.
            v.select_layer(LayerId::Annotations, w, cx);
            v.record_history(cx);
            v.layers.active_cues_mut().unwrap().add_point(1.0, None);
            let surviving = v.layers.active_cues().unwrap().items().to_vec();
            v.record_history(cx);
            v.remove_layer(annotation, w, cx);
            v.layers.activate_annotation_layer(LayerId::Annotations);
            v.undo_cue(&crate::app::workspace::UndoCue, w, cx);
            assert!(
                v.layers
                    .records()
                    .iter()
                    .any(|layer| layer.id == annotation)
            );
            v.redo_cue(&crate::app::workspace::RedoCue, w, cx);
            assert!(
                !v.layers
                    .records()
                    .iter()
                    .any(|layer| layer.id == annotation)
            );
            assert_eq!(v.layers.active_cues().unwrap().items(), surviving);
            v.remove_layer(LayerId::Annotations, w, cx);
            let target = v.ensure_annotation_target();
            v.reveal_annotation_layer(w, cx);
            assert_ne!(target, LayerId::Annotations);
            assert_eq!(v.layers.binding(target).unwrap().parent, None);
            assert!(v.layers.expanded(target));
            v.remove_layer(energy, w, cx);
        });
    });
}
