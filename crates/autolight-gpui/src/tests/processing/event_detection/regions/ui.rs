use crate::layers::LayerLayout;
use crate::{
    app::workspace::Workspace,
    layers::{LayerId, LayerKind},
    processing::event_detection::{DetectorSettings, RegionMode, RegionSettings},
    tests::support::{install_region_steps as publish, setup},
};
use gpui_kit::{
    Entity, Modifiers, TestAppContext, VisualTestContext, point, px, test::TestWindowExt,
};
use std::sync::Arc;
pub(crate) fn add_regions(view: &Entity<Workspace>, cx: &mut VisualTestContext) -> LayerId {
    let id = cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            publish(v);
            v.add_child_layer(LayerKind::Regions, LayerId::Energy, w, cx)
                .unwrap()
        })
    });
    cx.run_until_parked();
    id
}

#[gpui_kit::test]
fn audit_collapsed_regions_ignore_hidden_event_hits(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    let id = add_regions(&view, cx);
    for collapsed in [true, false] {
        view.update(cx, |v, cx| {
            v.layers
                .test_records_mut()
                .iter_mut()
                .find(|l| l.id == id)
                .unwrap()
                .header
                .collapsed = collapsed;
            cx.notify();
        });
        let position = cx.update(|w, cx| {
            w.render_frame(cx);
            let lane = w.find(format!("lane-{}", id.key())).bounds();
            let viewport = view.read(cx).viewport;
            let x = (3.0 - viewport.start_seconds) * viewport.pixels_per_second;
            point(lane.left() + px(x as f32), lane.center().y)
        });
        cx.simulate_mouse_down(position, gpui_kit::MouseButton::Left, Modifiers::default());
        view.read_with(cx, |v, _| {
            assert_eq!(v.event_selection().is_some(), !collapsed);
            assert_eq!(v.event_drag.is_some(), !collapsed);
        });
        cx.simulate_mouse_up(position, gpui_kit::MouseButton::Left, Modifiers::default());
    }
}
#[gpui_kit::test]
fn regions_ui_attached_menus_and_mode_constraints(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    cx.update(|w, cx| w.click("add-layer", cx));
    cx.update(|w, _| assert!(w.try_find("add-layer-regions").is_none()));
    cx.simulate_keystrokes("escape");
    for parent in ["audio", "onset-strength", "energy"] {
        cx.update(|w, cx| w.click(format!("add-child-layer-{parent}"), cx));
        cx.update(|w, _| assert_eq!(w.try_find("add-child-regions").is_some(), parent != "audio"));
        cx.simulate_keystrokes("escape");
    }
    let id = add_regions(&view, cx);
    cx.update(|w, cx| {
        w.render_frame(cx);
        assert!(w.try_find("layer-analyze").is_none());
        w.click("regions-mode-button", cx);
    });
    cx.update(|w, cx| w.click("regions-mode-1", cx));
    cx.run_until_parked();
    cx.update(|_w, cx| {
        view.update(cx, |v, cx| {
            let _e = v.numeric_controls_for(id).unwrap();
            let DetectorSettings::Regions(s) = v.layers.detector_settings(id).unwrap() else {
                panic!()
            };
            assert_eq!((s.mode, s.entry, s.exit), (RegionMode::Below, 50.0, 55.0));
            v.set_numeric_value(id, "entry", 70.0, cx);
            v.queue_live_update(id, true, cx).unwrap();
            let DetectorSettings::Regions(s) = v.layers.detector_settings(id).unwrap() else {
                panic!()
            };
            assert_eq!(s.exit, 70.0);
        })
    });
    cx.update(|w, cx| w.click("regions-mode-button", cx));
    cx.update(|w, cx| {
        for _ in 0..48 {
            w.focus_next(cx);
            w.render_frame(cx);
            if w.find("regions-mode-0").focused() == Some(true) {
                break;
            }
        }
        assert_eq!(w.find("regions-mode-0").focused(), Some(true));
        w.draw(cx).clear(cx);
    });
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    view.read_with(cx, |v, _cx| {
        let DetectorSettings::Regions(s) = v.layers.detector_settings(id).unwrap() else {
            panic!()
        };
        assert_eq!((s.mode, s.entry, s.exit), (RegionMode::Above, 70.0, 70.0));
    });
}
#[gpui_kit::test]
fn regions_ui_interior_gap_and_overlap_selection(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    let id = add_regions(&view, cx);
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            assert_eq!(v.layers.event_range(id, 0), Some((2.0, 5.0)));
            for (time, want) in [(3.0, Some(0)), (7.0, None), (5.0, None), (10.0, Some(1))] {
                v.select_event_at(id, time * v.viewport.pixels_per_second, w, cx);
                assert_eq!(v.event_selection().map(|s| s.anchor), want);
            }
            let left = v.timeline_bounds.left();
            let y = v.timeline_bounds.center().y;
            let pps = v.viewport.pixels_per_second;
            v.begin_event_drag(
                id,
                point(left + px((4.0 * pps) as f32), y),
                Modifiers::default(),
                w,
                cx,
            );
            v.preview_event_drag(point(left + px((10.0 * pps) as f32), y), cx);
            v.finish_event_drag();
            assert_eq!(
                v.event_selection().unwrap().indices().collect::<Vec<_>>(),
                vec![0, 1]
            );
            v.record_history(cx);
            v.accept_event(w, cx);
            assert_eq!(v.layers.active_cues().unwrap().items().len(), 2);
            for (cue, (start, end)) in v
                .layers
                .active_cues()
                .unwrap()
                .items()
                .iter()
                .zip([(2.0, 5.0), (9.0, 12.0)])
            {
                let p = cue.provenance.as_ref().unwrap();
                assert_eq!(p.detected_seconds, start);
                assert_eq!(p.detected_end_seconds, Some(end));
                assert_eq!(cue.start_frame as f64 / 8000.0, start);
                assert_eq!(cue.end_frame as f64 / 8000.0, end);
            }
            v.undo_cue(&crate::app::workspace::UndoCue, w, cx);
            assert!(v.layers.active_cues().unwrap().items().is_empty());
            v.redo_cue(&crate::app::workspace::RedoCue, w, cx);
            assert_eq!(v.layers.active_cues().unwrap().items().len(), 2);
            let cue = v.layers.active_cues().unwrap().items()[0].clone();
            v.layers.active_cues_mut().unwrap().begin_with_snap(
                Some((cue.id, crate::annotations::cues::CuePart::End)),
                5.0,
                None,
            );
            v.layers
                .active_cues_mut()
                .unwrap()
                .drag_to_with_snap(6.0, None);
            v.layers.active_cues_mut().unwrap().commit();
            assert_eq!(
                v.layers
                    .active_cues()
                    .unwrap()
                    .selected()
                    .unwrap()
                    .end_frame,
                6 * 8000
            );
            assert_eq!(
                v.layers
                    .active_cues()
                    .unwrap()
                    .selected()
                    .unwrap()
                    .provenance,
                cue.provenance
            );
            v.undo_cue(&crate::app::workspace::UndoCue, w, cx);
            assert_eq!(v.layers.active_cues().unwrap().items()[0], cue);
        })
    });
}
#[gpui_kit::test]
fn regions_ui_acceptance_tracks_end_and_applied_provenance(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    let id = add_regions(&view, cx);
    let original = cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            v.select_event_at(id, 3.0 * v.viewport.pixels_per_second, w, cx);
            v.accept_event(w, cx);
            let p = v.layers.active_cues().unwrap().items()[0]
                .provenance
                .as_ref()
                .unwrap();
            assert_eq!(
                p.curve_event.as_ref().unwrap().settings,
                v.layers
                    .events_result(&id)
                    .unwrap()
                    .output
                    .clone()
                    .unwrap()
                    .settings
            );
            assert_eq!(
                p.curve_event.as_ref().unwrap().input,
                v.layers
                    .events_result(&id)
                    .unwrap()
                    .output
                    .clone()
                    .unwrap()
                    .root_curve()
                    .0
                    .clone()
            );
            v.layers.events_result(&id).unwrap().output.clone().unwrap()
        })
    });
    view.update(cx, |v, cx| {
        let mut output = (*original).clone();
        let mut ends = output.events.ends().unwrap().to_vec();
        ends[0] = 6.0;
        output.events = crate::processing::event_detection::DetectedEvents::from_columns(
            output.events.times().to_vec(),
            output.events.kinds().to_vec(),
            Some(ends),
            None,
        )
        .unwrap();

        let token = v.begin_job(id).unwrap();
        v.publish_result(id, &token, Ok(output), |v, id| v.events_result_mut(&id));
        cx.notify();
    });
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            v.select_event_at(id, 3.0 * v.viewport.pixels_per_second, w, cx);
            assert_eq!(v.accepted_selected_count(), 0);
            v.accept_event(w, cx);
            assert_eq!(v.layers.active_cues().unwrap().items().len(), 2);
            assert_eq!(
                v.layers.active_cues().unwrap().items()[0]
                    .provenance
                    .as_ref()
                    .unwrap()
                    .detected_end_seconds,
                Some(5.0)
            );
            assert_eq!(
                v.layers.active_cues().unwrap().items()[1]
                    .provenance
                    .as_ref()
                    .unwrap()
                    .detected_end_seconds,
                Some(6.0)
            );
            let old = v.layers.active_cues().unwrap().items()[0].clone();
            v.select_layer(id, w, cx);
            v.select_event_at(id, 10.0 * v.viewport.pixels_per_second, w, cx);
            v.jobs.gate = Some(Box::pin(std::future::pending()));
            v.layers.energy_mut(LayerId::Energy).unwrap().method =
                crate::processing::energy_detection::methods::Method::Envelope;
            v.queue_live_update(LayerId::Energy, false, cx).unwrap();
            assert!(v.event_selection().is_none());
            v.accept_event(w, cx);
            assert_eq!(v.layers.active_cues().unwrap().items()[0], old);
            assert!(Arc::ptr_eq(
                original.root_curve().1,
                &v.layers
                    .energy_result(&LayerId::Energy)
                    .unwrap()
                    .output
                    .as_ref()
                    .unwrap()
                    .curve
            ));
        })
    });
}

#[gpui_kit::test]
fn regions_ui_nested_input_clipboard_and_reparent_guard(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    let (_dir, source) = crate::tests::support::pcm_fixture(1, 48001);
    let (percussive, _harmonic) = crate::tests::support::pair(&view, cx, Arc::new(source));
    let (energy, id) = cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            assert_eq!(percussive.kind(), LayerKind::Percussive);
            let energy = v
                .add_child_layer(LayerKind::Energy, percussive, w, cx)
                .unwrap();
            crate::tests::support::install_energy_scene(v, energy, Default::default(), None);
            Arc::get_mut(
                v.layers
                    .energy_result_mut(&energy)
                    .unwrap()
                    .output
                    .as_mut()
                    .unwrap(),
            )
            .unwrap()
            .curve = Arc::new(
                autolight_analysis::signal_curve::SignalCurve::new(vec![0.2, 0.8, 0.2], 0.2, 0.6)
                    .unwrap(),
            );
            let id = v
                .add_child_layer(LayerKind::Regions, energy, w, cx)
                .unwrap();
            v.set_numeric_value(id, "minimum_duration", 0.1, cx);
            v.queue_live_update(id, true, cx).unwrap();
            (energy, id)
        })
    });
    cx.run_until_parked();
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            let input = v
                .layers
                .events_result(&id)
                .unwrap()
                .output
                .as_ref()
                .unwrap()
                .root_curve()
                .0
                .clone()
                .clone();
            assert_eq!(input.parent, energy);
            assert_eq!(input.parent_binding.parent, Some(percussive));
            assert!(
                v.reparent_layer(
                    id,
                    crate::layers::Placement {
                        parent: Some(LayerId::Energy),
                        before: None
                    },
                    cx
                )
                .is_err()
            );
            v.select_event_at(id, 0.3 * v.viewport.pixels_per_second, w, cx);
            v.accept_event(w, cx);
            let original = v
                .layers
                .active_cues()
                .unwrap()
                .selected()
                .unwrap()
                .provenance
                .clone()
                .unwrap();
            crate::tests::support::assert_cue_clipboard(v, &original, 0.7, w, cx);
        })
    });
}

#[gpui_kit::test]
fn regions_ui_heard_clock_activity(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    let id = add_regions(&view, cx);
    let merged = cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            let merged = v.duplicate_layer(id, w, cx).unwrap();
            v.set_numeric_value(merged, "join_gaps", 4.0, cx);
            v.queue_live_update(merged, true, cx).unwrap();
            merged
        })
    });
    cx.run_until_parked();
    view.update(cx, |v, cx| {
        assert_eq!(v.layers.event_range(merged, 0), Some((2.0, 12.0)));
        v.playback =
            autolight_playback::Playback::offline(v.sources.original_source().cloned().unwrap());
        v.playback.set_playing(true);
        let desired = v.playback.desired();
        let snapshot = |seconds, playing| autolight_playback::Snapshot {
            revision: desired.revision,
            source_revision: desired.source_revision,
            seek_revision: desired.seek_revision,
            seconds,
            playing,
            error: None,
        };
        for (time, want) in [(3.0, 1.0), (5.0, 0.0), (7.0, 0.0), (10.0, 1.0)] {
            v.accept_audio(snapshot(time, true));
            assert_eq!(v.layer_brightness(id, cx), want);
            assert_eq!(v.layer_brightness(merged, cx), 1.0);
        }
        v.accept_audio(snapshot(3.0, false));
        assert_eq!(v.layer_brightness(id, cx), 0.0);
        v.accept_audio(snapshot(3.0, true));
        v.playback.seek(10.0);
        assert_eq!(v.layer_brightness(id, cx), 0.0);
        let desired = v.playback.desired();
        v.accept_audio(autolight_playback::Snapshot {
            revision: desired.revision,
            source_revision: desired.source_revision,
            seek_revision: desired.seek_revision,
            seconds: 3.0,
            playing: true,
            error: None,
        });
        v.jobs.gate = Some(Box::pin(std::future::pending()));
        v.layers.energy_mut(LayerId::Energy).unwrap().method =
            crate::processing::energy_detection::methods::Method::Envelope;
        v.queue_live_update(LayerId::Energy, false, cx).unwrap();
        assert_eq!(v.layer_brightness(id, cx), 0.0);
    });
}
#[gpui_kit::test]
fn regions_ui_dense_selection_retains_all_ranges(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    let id = add_regions(&view, cx);
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            let output = Arc::make_mut(
                v.layers
                    .events_result_mut(&id)
                    .unwrap()
                    .output
                    .as_mut()
                    .unwrap(),
            );
            output.events = crate::processing::event_detection::DetectedEvents::from_columns(
                (0..1000).map(|i| i as f32 * 0.02).collect(),
                vec![crate::processing::event_detection::EventKind::AboveThresholdRegion; 1000],
                Some((0..1000).map(|i| i as f32 * 0.02 + 0.01).collect()),
                None,
            )
            .unwrap();
            let left = v.timeline_bounds.left();
            let y = v.timeline_bounds.center().y;
            v.begin_event_drag(id, point(left, y), Modifiers::default(), w, cx);
            v.preview_event_drag(
                point(left + px((20.0 * v.viewport.pixels_per_second) as f32), y),
                cx,
            );
            v.finish_event_drag();
            assert_eq!(v.event_selection().unwrap().count(), 1000);
            v.record_history(cx);
            v.accept_event(w, cx);
            assert_eq!(v.layers.active_cues().unwrap().items().len(), 1000);
            v.undo_cue(&crate::app::workspace::UndoCue, w, cx);
            assert!(v.layers.active_cues().unwrap().items().is_empty());
        })
    });
}
#[gpui_kit::test]
fn regions_ui_live_motion_and_captured_id(cx: &mut TestAppContext) {
    use gpui_kit::MouseButton;
    use std::time::Duration;
    let (view, cx, _) = setup(cx);
    let id = add_regions(&view, cx);
    cx.simulate_resize(gpui_kit::size(px(820.0), px(460.0)));
    for key in [
        "regions-entry",
        "regions-exit",
        "regions-minimum-duration",
        "regions-join-gaps",
    ] {
        let before = view.read_with(cx, |v, _| v.layers.events_result(&id).unwrap().run);
        let bounds = cx.update(|w, cx| {
            w.render_frame(cx);
            let outer = w.find("layer-inspector").bounds();
            let b = w.find(key).bounds();
            assert!(
                b.left() >= outer.left()
                    && b.right() <= outer.right()
                    && b.bottom() <= outer.bottom()
            );
            b
        });
        let position = |f| point(bounds.left() + bounds.size.width * f, bounds.center().y);
        cx.simulate_mouse_down(position(0.1), MouseButton::Left, Modifiers::default());
        for f in [0.3, 0.6, 0.8] {
            cx.simulate_mouse_move(position(f), MouseButton::Left, Modifiers::default());
            cx.run_until_parked();
            cx.executor().advance_clock(Duration::from_millis(90));
            cx.run_until_parked();
        }
        view.read_with(cx, |v, _cx| {
            assert!(v.layers.events_result(&id).unwrap().run > before);
            assert_eq!(
                v.layers
                    .events_result(&id)
                    .unwrap()
                    .output
                    .as_ref()
                    .unwrap()
                    .settings,
                v.layers.detector_settings(id).unwrap()
            );
            assert_eq!(v.layers.energy_result(&LayerId::Energy).unwrap().run, 1);
        });
        cx.simulate_mouse_up(position(0.8), MouseButton::Left, Modifiers::default());
    }
    let (copy, desired) = crate::tests::support::duplicate_then_edit_original(
        &view,
        cx,
        id,
        |editor| &editor["entry"],
        25.0,
    );
    view.read_with(cx, |v, cx| {
        assert_eq!(v.layers.selected, copy);
        assert_eq!(v.layers.detector_settings(copy).unwrap(), desired);
        assert_eq!(v.numeric_value(id, "entry", cx), 25.0);
    });
}

#[gpui_kit::test]
fn regions_ui_pending_and_row_geometry(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    let id = add_regions(&view, cx);
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            v.layers.resize(id, 110.0);
            let copy = v.duplicate_layer(id, w, cx).unwrap();
            v.layers.move_before(copy, Some(id));
            v.select_layer(id, w, cx);
            v.jobs.gate = Some(Box::pin(std::future::pending()));
            v.set_and_submit_events(id, DetectorSettings::Regions(RegionSettings::default()), cx)
                .unwrap();
        })
    });
    cx.run_until_parked();
    cx.executor()
        .advance_clock(std::time::Duration::from_millis(150));
    cx.run_until_parked();
    for collapsed in [false, true, false] {
        view.update(cx, |v, cx| {
            v.layers
                .test_records_mut()
                .iter_mut()
                .find(|l| l.id == id)
                .unwrap()
                .header
                .collapsed = collapsed;
            cx.notify();
        });
        cx.update(|w, cx| {
            w.render_frame(cx);
            let rail = w.find(format!("layer-{}", id.key())).bounds();
            let lane = w.find(format!("lane-{}", id.key())).bounds();
            let overlay = w.find(format!("processing-row-{}", id.key())).bounds();
            assert_eq!(
                (rail.top(), rail.size.height),
                (lane.top(), lane.size.height)
            );
            assert_eq!(overlay.left(), rail.left());
            assert_eq!(overlay.right(), lane.right());
            assert_eq!(
                w.find("layer-analyze").label(),
                Some(format!("{} progress: 0.0%", id.label()).as_str())
            );
        });
    }
    view.update(cx, |v, cx| {
        v.layers
            .test_records_mut()
            .iter_mut()
            .find(|l| l.id == id)
            .unwrap()
            .header
            .visible = false;
        cx.notify();
    });
    cx.update(|w, cx| {
        w.render_frame(cx);
        assert!(w.try_find(format!("lane-{}", id.key())).is_none());
    });
}

fn cancelled_settings(cx: &mut TestAppContext, running: bool) {
    use crate::tests::support::gate_pair;
    let (view, cx, _) = setup(cx);
    let id = add_regions(&view, cx);
    let (release, wait) = gate_pair();
    let old = cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            v.select_event_at(id, 3.0 * v.viewport.pixels_per_second, w, cx);
            v.accept_event(w, cx);
            let old = v.layers.active_cues().unwrap().items()[0].clone();
            v.select_layer(id, w, cx);
            v.jobs.gate = Some(wait);
            if running {
                v.set_region_mode(id, RegionMode::Below, w, cx);
            } else {
                v.set_numeric_value(id, "entry", 90.0, cx);
                v.queue_live_update(id, false, cx).unwrap();
            }
            v.cancel_curve_events(id, cx);
            old
        })
    });
    release();
    cx.run_until_parked();
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            assert!(!v.layer_processing(id));
            v.playback = autolight_playback::Playback::offline(
                v.sources.original_source().cloned().unwrap(),
            );
            v.playback.set_playing(true);
            let desired = v.playback.desired();
            v.accept_audio(autolight_playback::Snapshot {
                revision: desired.revision,
                source_revision: desired.source_revision,
                seek_revision: desired.seek_revision,
                seconds: 3.0,
                playing: true,
                error: None,
            });
            assert_eq!(
                v.layer_brightness(id, cx),
                0.0,
                "canceled settings must not flash old regions"
            );
            v.select_event_at(id, 3.0 * v.viewport.pixels_per_second, w, cx);
            assert!(v.event_selection().is_none());
            v.accept_event(w, cx);
            assert_eq!(v.layers.active_cues().unwrap().items(), &[old]);
            v.queue_live_update(id, true, cx).unwrap();
        })
    });
    cx.run_until_parked();
    view.read_with(cx, |v, _cx| {
        assert_eq!(
            v.layers
                .events_result(&id)
                .unwrap()
                .output
                .as_ref()
                .unwrap()
                .settings,
            v.layers.detector_settings(id).unwrap()
        );
        assert_eq!(v.layers.energy_result(&LayerId::Energy).unwrap().run, 1);
    });
}
#[gpui_kit::test]
fn regions_ui_cancelled_queued_settings_cannot_reuse_old_regions(cx: &mut TestAppContext) {
    cancelled_settings(cx, false);
}
#[gpui_kit::test]
fn regions_ui_cancelled_running_mode_cannot_reuse_old_regions(cx: &mut TestAppContext) {
    cancelled_settings(cx, true);
}

#[gpui_kit::test]
fn regions_ui_preparation_reuses_acceptance_index_and_skips_collapsed(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    let id = add_regions(&view, cx);
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            let output = Arc::make_mut(
                v.layers
                    .events_result_mut(&id)
                    .unwrap()
                    .output
                    .as_mut()
                    .unwrap(),
            );
            output.events = crate::processing::event_detection::DetectedEvents::from_columns(
                (0..1000).map(|i| i as f32 * 0.02).collect(),
                vec![crate::processing::event_detection::EventKind::AboveThresholdRegion; 1000],
                Some((0..1000).map(|i| i as f32 * 0.02 + 0.01).collect()),
                None,
            )
            .unwrap();
            let left = v.timeline_bounds.left();
            let y = v.timeline_bounds.center().y;
            v.begin_event_drag(id, point(left, y), Modifiers::default(), w, cx);
            v.preview_event_drag(
                point(left + px((20.0 * v.viewport.pixels_per_second) as f32), y),
                cx,
            );
            v.finish_event_drag();
            v.record_history(cx);
            v.accept_event(w, cx);
            assert_eq!(v.layers.active_cues().unwrap().items().len(), 1000);
            v.select_layer(id, w, cx);
            assert!(v.event_accepted(id, 0.0));
            v.undo_cue(&crate::app::workspace::UndoCue, w, cx);
            assert!(!v.event_accepted(id, 0.0));
            v.redo_cue(&crate::app::workspace::RedoCue, w, cx);
            assert!(v.event_accepted(id, 0.0));
            // A fresh editor ensures no earlier frame warmed the lookup.
            *v.layers.active_cues_mut().unwrap() = v.layers.active_cues().unwrap().fork();
            let row = v
                .layers
                .rows(1000.0)
                .into_iter()
                .find(|r| r.layer.id == id)
                .unwrap();
            for _ in 0..20 {
                let _ = crate::annotations::events::regions::lane_content(v, row, true, cx);
            }
            assert!(
                v.layers.active_cues().unwrap().acceptance_scans.get() <= 1000,
                "twenty preparations must scan annotations at most once, got {}",
                v.layers.active_cues().unwrap().acceptance_scans.get()
            );
            assert!(v.event_accepted(id, 0.0));
            let cue = v.layers.active_cues().unwrap().items()[0].id;
            v.record_history(cx);
            v.layers.active_cues_mut().unwrap().select(cue);
            v.layers.active_cues_mut().unwrap().delete_selected();
            assert!(!v.event_accepted(id, 0.0));
            v.undo_cue(&crate::app::workspace::UndoCue, w, cx);
            assert!(v.event_accepted(id, 0.0));
            v.redo_cue(&crate::app::workspace::RedoCue, w, cx);
            assert!(!v.event_accepted(id, 0.0));
            *v.layers.active_cues_mut().unwrap() = v.layers.active_cues().unwrap().fork();
            let mut collapsed = row;
            collapsed.layer.collapsed = true;
            let _ = crate::annotations::events::regions::lane_content(v, collapsed, true, cx);
            assert_eq!(v.layers.active_cues().unwrap().acceptance_scans.get(), 0);
        })
    });
}
