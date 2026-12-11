use crate::{
    app::workspace::Workspace,
    layers::{LayerId, LayerKind, Placement},
    processing::event_detection::{
        BeatGroup, DetectedEvents, DetectorKind, DetectorSettings, EventAnalysis, EventKind,
        EventSource,
    },
    tests::support::{Gate, Wait, setup},
};
use autolight_analysis::{beat_grid::BeatGrid, signal_curve::SignalCurve};
use gpui_kit::{
    Entity, Modifiers, MouseButton, TestAppContext, VisualTestContext, point, px,
    test::TestWindowExt,
};
use std::{sync::Arc, time::Duration};

#[gpui_kit::test]
fn grid_visibility_preserves_inflight_beat_filter_and_nested_results(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    let (_dir, _, first, last) = fixture(&view, cx, false);
    cx.run_until_parked();
    let gate = Arc::new(Gate::default());
    let (token, run) = cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            v.select_layer(first, w, cx);
            v.jobs.gate = Some(Box::pin(Wait(gate.clone())));
            v.analyze_selected_events(cx);

            (
                v.jobs.get(&first).unwrap().token().cloned().unwrap(),
                v.layers.events_result(&first).unwrap().run,
            )
        })
    });
    cx.run_until_parked();
    cx.update(|w, cx| w.click("grid-toggle", cx));
    assert!(!token.load(std::sync::atomic::Ordering::Relaxed));
    gate.release();
    cx.run_until_parked();
    let outputs = view.read_with(cx, |v, _| {
        assert!(!v.grid_visible);
        assert_eq!(v.layers.events_result(&first).unwrap().run, run + 1);
        [first, last].map(|id| {
            assert!(v.input_queries().event_output_is_current(
                id,
                &v.layers.events_result(&id).unwrap().output.clone().unwrap()
            ));
            v.layers.events_result(&id).unwrap().output.clone().unwrap()
        })
    });
    cx.update(|w, cx| w.click("grid-toggle", cx));
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        for (id, output) in [first, last].into_iter().zip(outputs) {
            assert!(Arc::ptr_eq(
                &output,
                v.layers
                    .events_result(&id)
                    .unwrap()
                    .output
                    .as_ref()
                    .unwrap()
            ));
        }
    });
}

fn fixture(
    view: &Entity<Workspace>,
    cx: &mut VisualTestContext,
    dense: bool,
) -> (tempfile::TempDir, LayerId, LayerId, LayerId) {
    let (dir, mut source) = crate::tests::support::pcm_fixture(1, 96000);
    if dense {
        source.frames = 1_200_000_000;
    }
    let (root, first, last) = cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            let source = Arc::new(source);

            v.sources.set_original(0, source);
            v.grid_visible = true;
            v.grid = BeatGrid {
                bpm: 120.0,
                first_beat: 0.0,
            };
            let root = v
                .add_child_layer(LayerKind::Events, LayerId::OnsetStrength, w, cx)
                .unwrap();
            // This fixture publishes Peaks output; new Events under strength default to Adaptive Peaks.
            let _editor = v.numeric_controls_mut(root).unwrap();
            v.layers.detector_mut(root).unwrap().detector = DetectorKind::Peaks;
            v.layers.test_record_mut(root).unwrap().settings.constrain();
            v.set_numeric_value(root, "spacing", 500.0, cx);
            let curve = Arc::new(
                SignalCurve::new(
                    vec![
                        0.0, 0.25, 0.0, 0.75, 0.75, 0.0, 0.0, 0.5, 0.5, 0.0, 0.0, 0.0, 0.0, 0.0,
                        1.0, 0.0,
                    ],
                    0.125,
                    if dense { 25000.0 } else { 2.0 },
                )
                .unwrap(),
            );
            crate::tests::support::install_strength_scene(v, LayerId::OnsetStrength, curve.clone());
            let input = v.curve_input(root).unwrap().input;
            let events = if dense {
                DetectedEvents::from_columns(
                    (0..100000).map(|i| i as f32 * 0.25).collect(),
                    vec![EventKind::Peak; 100000],
                    None,
                    Some(vec![1.0; 100000]),
                )
                .unwrap()
            } else {
                DetectedEvents::from_columns(
                    vec![0.125, 0.375, 0.5, 0.5, 0.875, 1.0, 1.75],
                    vec![EventKind::Peak; 7],
                    None,
                    Some(vec![0.25, 0.75, 0.75, 0.75, 0.5, 0.5, 1.0]),
                )
                .unwrap()
            };
            let settings = v.detector_settings(root).unwrap();
            v.capture_analysis_intent(root);

            let token = v.begin_job(root).unwrap();
            v.publish_result(
                root,
                &token,
                Ok(EventAnalysis {
                    parent_indices: Vec::new(),
                    source: EventSource::Curve { input, curve },
                    settings,
                    events,
                }),
                |v, id| v.events_result_mut(&id),
            );
            v.numeric_controls_mut(root).unwrap().error = None;
            let first = v
                .add_child_layer(LayerKind::BeatFilter, root, w, cx)
                .unwrap();
            if dense {
                v.set_beat_filter_group(first, BeatGroup::HalfBeat, cx);
            }
            let last = v
                .add_child_layer(LayerKind::BeatFilter, first, w, cx)
                .unwrap();
            v.set_beat_filter_group(last, BeatGroup::HalfBeat, cx);
            *v.layers.cue_mut(LayerId::Annotations).unwrap() =
                crate::annotations::cues::CueEditor::new(
                    if dense { 1_200_000_000 } else { 96000 },
                    48000,
                );
            (root, first, last)
        })
    });
    cx.run_until_parked();
    (dir, root, first, last)
}
#[gpui_kit::test]
fn beat_filter_ui_attached_menu_live_controls_and_captured_ids(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    cx.update(|w, cx| w.click("add-layer", cx));
    cx.update(|w, _| assert!(w.try_find("add-layer-beat-filter").is_none()));
    cx.simulate_keystrokes("escape");
    let (_dir, root, first, last) = fixture(&view, cx, false);
    cx.update(|w, cx| w.click(format!("add-child-layer-{}", root.key()), cx));
    cx.update(|w, _| assert!(w.try_find("add-child-beat-filter").is_some()));
    cx.simulate_keystrokes("escape");
    let before = view.read_with(cx, |v, _| {
        (
            v.layers.events_result(&root).unwrap().run,
            v.layers.events_result(&first).unwrap().run,
            v.playback.desired().revision,
        )
    });
    let bounds = cx.update(|w, cx| {
        w.render_frame(cx);
        w.find("beat-filter-strength").bounds()
    });
    let pos = |f| point(bounds.left() + bounds.size.width * f, bounds.center().y);
    cx.simulate_mouse_down(pos(0.1), MouseButton::Left, Modifiers::default());
    for f in [0.3, 0.6, 0.9] {
        cx.simulate_mouse_move(pos(f), MouseButton::Left, Modifiers::default());
        cx.run_until_parked();
        cx.executor().advance_clock(Duration::from_millis(90));
        cx.run_until_parked();
    }
    view.read_with(cx, |v, cx| {
        assert!(v.numeric_value(last, "minimum_strength", cx) >= 80.0);
        assert_eq!(
            v.layers
                .events_result(&last)
                .unwrap()
                .output
                .as_ref()
                .unwrap()
                .events
                .times(),
            vec![1.75]
        );
        assert_eq!(v.layers.events_result(&root).unwrap().run, before.0);
        assert_eq!(v.layers.events_result(&first).unwrap().run, before.1);
        assert_eq!(v.playback.desired().revision, before.2);
    });
    cx.simulate_mouse_up(pos(0.9), MouseButton::Left, Modifiers::default());
    cx.run_until_parked();
    let run = view.read_with(cx, |v, _| v.layers.events_result(&last).unwrap().run);
    cx.update(|w, cx| w.click("beat-filter-group-button", cx));
    cx.update(|w, cx| w.click("beat-filter-group-2", cx));
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        assert_eq!(v.layers.events_result(&last).unwrap().run, run + 1)
    });
    cx.update(|w, cx| w.click("beat-filter-group-button", cx));
    cx.update(|w, cx| {
        for _ in 0..48 {
            w.focus_next(cx);
            w.render_frame(cx);
            if w.find("beat-filter-group-1").focused() == Some(true) {
                break;
            }
        }
        assert_eq!(w.find("beat-filter-group-1").focused(), Some(true));
        w.draw(cx).clear(cx);
    });
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        assert_eq!(v.layers.events_result(&last).unwrap().run, run + 2)
    });
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            v.set_event_detector(root, DetectorKind::Crossings, cx);
            assert!(v.can_add_child(LayerKind::BeatFilter, root));
            assert!(
                v.reparent_layer(
                    first,
                    Placement {
                        parent: Some(root),
                        before: None
                    },
                    cx
                )
                .is_ok()
            );
            let other = v
                .add_child_layer(LayerKind::Events, LayerId::Energy, w, cx)
                .unwrap();
            v.set_event_detector(other, DetectorKind::Crossings, cx);
            assert!(
                v.add_child_layer(LayerKind::BeatFilter, other, w, cx)
                    .is_ok()
            );
        })
    });
}
#[gpui_kit::test]
fn beat_filter_ui_frozen_chain_and_duplicate_history(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    let (_dir, root, first, last) = fixture(&view, cx, false);
    let origin = cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            let pps = v.viewport.pixels_per_second;
            v.select_event_at(last, 1.75 * pps, w, cx);
            v.record_history(cx);
            v.accept_event(w, cx);
            assert_eq!(v.layers.active_cues().unwrap().items().len(), 1);
            let cue = v.layers.active_cues().unwrap().items()[0].clone();
            let origin = cue.provenance.clone().unwrap();
            let p = origin.event_filter.as_ref().unwrap();
            assert_eq!(p.strength, 1.0);
            let stages: Vec<_> = p
                .stages
                .iter()
                .map(|s| {
                    let crate::annotations::cues::EventFilterStage::BeatFilter {
                        layer,
                        parent_index,
                        settings,
                        grid,
                        ..
                    } = s
                    else {
                        panic!("Expected beat stage")
                    };
                    (*layer, *parent_index, *settings, *grid)
                })
                .collect();
            assert_eq!(stages.iter().map(|s| s.1).collect::<Vec<_>>(), vec![6, 3]);
            assert_eq!(
                stages.iter().map(|s| s.2.group).collect::<Vec<_>>(),
                vec![BeatGroup::Beat, BeatGroup::HalfBeat]
            );
            assert!(stages.iter().all(|s| s.3
                == BeatGrid {
                    bpm: 120.0,
                    first_beat: 0.0
                }));
            assert_eq!(
                stages.iter().map(|s| s.0).collect::<Vec<_>>(),
                vec![first, last]
            );
            assert_eq!(
                origin.curve_event.as_ref().unwrap().input,
                v.layers
                    .events_result(&root)
                    .unwrap()
                    .output
                    .as_ref()
                    .unwrap()
                    .root_curve()
                    .0
                    .clone()
            );
            v.undo_cue(&crate::app::workspace::UndoCue, w, cx);
            assert!(v.layers.active_cues().unwrap().items().is_empty());
            v.redo_cue(&crate::app::workspace::RedoCue, w, cx);
            v.layers.active_cues_mut().unwrap().select(cue.id);
            v.layers
                .active_cues_mut()
                .unwrap()
                .rename(cue.id, "Reviewed peak")
                .unwrap();
            v.layers
                .active_cues_mut()
                .unwrap()
                .set_color(crate::annotations::cues::CueColor::ALL[2]);
            let copy = v.layers.active_cues().unwrap().copy_selected().unwrap();
            let encoded = serde_json::to_string(&copy).unwrap();
            let copy = serde_json::from_str(&encoded).unwrap();
            v.layers
                .active_cues_mut()
                .unwrap()
                .paste_at(&copy, 0.0, None)
                .unwrap();
            assert_eq!(
                v.layers.active_cues().unwrap().items()[1].provenance,
                Some(origin.clone())
            );
            let mut legacy = serde_json::to_value(&origin).unwrap();
            legacy.as_object_mut().unwrap().remove("event_filter");
            assert!(
                serde_json::from_value::<crate::annotations::cues::CueProvenance>(legacy)
                    .unwrap()
                    .event_filter
                    .is_none()
            );
            v.set_grid(121.0, 0.01, w, cx).unwrap();
            origin
        })
    });
    cx.run_until_parked();
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            assert_eq!(
                v.layers.active_cues().unwrap().items()[0].provenance,
                Some(origin)
            );
            assert!(v.event_accepted(last, 1.75));
            v.select_event_at(last, 1.75 * v.viewport.pixels_per_second, w, cx);
            v.record_history(cx);
            v.accept_event(w, cx);
            assert_eq!(v.layers.active_cues().unwrap().items().len(), 2);
        })
    });
}

#[gpui_kit::test]
fn beat_filter_ui_energy_threshold_crossings_publish_and_accept_cues(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    let (parent, child, nested) = cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            crate::tests::support::import_tone(v);
            crate::tests::support::install_energy_scene(
                v,
                LayerId::Energy,
                Default::default(),
                None,
            );
            Arc::get_mut(
                v.layers
                    .energy_result_mut(&LayerId::Energy)
                    .unwrap()
                    .output
                    .as_mut()
                    .unwrap(),
            )
            .unwrap()
            .curve = Arc::new(SignalCurve::new(vec![0.0, 1.0, 0.0, 1.0, 0.0], 0.25, 1.25).unwrap());
            v.grid_visible = true;
            v.grid = BeatGrid {
                bpm: 120.0,
                first_beat: 0.0,
            };
            let parent = v
                .add_child_layer(LayerKind::Events, LayerId::Energy, w, cx)
                .unwrap();
            let child = v
                .add_child_layer(LayerKind::BeatFilter, parent, w, cx)
                .unwrap();
            let nested = v
                .add_child_layer(LayerKind::BeatFilter, child, w, cx)
                .unwrap();
            v.select_layer(parent, w, cx);
            (parent, child, nested)
        })
    });
    cx.run_until_parked();
    cx.update(|w, cx| w.click("events-detector-button", cx));
    cx.update(|w, cx| w.click("events-detector-1", cx));
    cx.run_until_parked();
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            for id in [child, nested] {
                let output = v
                    .layers
                    .events_result(&id)
                    .unwrap()
                    .output
                    .as_ref()
                    .expect("crossings should refresh existing filters");
                assert_eq!(output.events.times(), vec![0.125, 0.625]);
                assert_eq!(output.events.kinds(), vec![EventKind::RisingCrossing; 2]);
                assert!(!v.input_stale(id));
            }
            v.select_event_at(nested, 0.125 * v.viewport.pixels_per_second, w, cx);
            v.accept_event(w, cx);
            let cue = v
                .layers
                .active_cues()
                .unwrap()
                .items()
                .first()
                .expect("filtered crossing should be accepted");
            let origin = cue.provenance.as_ref().unwrap();
            let crossing = origin.curve_event.as_ref().unwrap();
            assert_eq!(crossing.kind, EventKind::RisingCrossing);
            assert_eq!(
                crossing.settings,
                DetectorSettings::Crossings(Default::default())
            );
            assert_eq!(origin.event_filter.as_ref().unwrap().stages.len(), 2);
            v.select_layer(parent, w, cx);
        })
    });
    cx.update(|w, cx| w.click(format!("add-child-layer-{}", parent.key()), cx));
    cx.update(|w, _| assert!(w.try_find("add-child-beat-filter").is_some()));
    cx.simulate_keystrokes("escape");
    cx.update(|w, cx| w.click("events-direction-button", cx));
    cx.update(|w, cx| w.click("events-direction-1", cx));
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        let output = v
            .layers
            .events_result(&nested)
            .unwrap()
            .output
            .as_ref()
            .unwrap();
        assert_eq!(output.events.times(), vec![0.375, 0.875]);
        assert_eq!(output.events.kinds(), vec![EventKind::FallingCrossing; 2]);
        assert_eq!(v.layers.active_cues().unwrap().items().len(), 1);
        assert!(!v.input_stale(nested));
    });
}
#[gpui_kit::test]
fn beat_filter_ui_point_selection_pending_and_heard_activity(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    let (_dir, _, _, last) = fixture(&view, cx, false);
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            let pps = v.viewport.pixels_per_second;
            v.select_event_at(last, 0.375 * pps, w, cx);
            assert_eq!(v.selected_event().unwrap().1, 0.375);
            v.playback = autolight_playback::Playback::offline(
                v.sources.original_source().cloned().unwrap(),
            );
            v.playback.set_playing(true);
            let desired = v.playback.desired();
            for (seconds, brightness) in [(0.125, 0.0), (0.375, 1.0), (1.6, 0.0), (1.75, 1.0)] {
                v.accept_audio(autolight_playback::Snapshot {
                    revision: desired.revision,
                    source_revision: desired.source_revision,
                    seek_revision: desired.seek_revision,
                    seconds,
                    playing: true,
                    error: None,
                });
                assert_eq!(v.layer_brightness(last, cx), brightness);
            }
        })
    });
    let gate = Arc::new(Gate::default());
    view.update(cx, |v, cx| {
        v.jobs.gate = Some(Box::pin(Wait(gate.clone())));
        v.analyze_selected_events(cx);
        assert!(v.event_selection().is_none());
    });
    cx.run_until_parked();
    cx.executor().advance_clock(Duration::from_millis(150));
    cx.run_until_parked();
    cx.update(|w, cx| {
        w.render_frame(cx);
        let rail = w.find(format!("layer-{}", last.key())).bounds();
        let lane = w.find(format!("lane-{}", last.key())).bounds();
        let overlay = w.find(format!("processing-row-{}", last.key())).bounds();
        assert_eq!(overlay.left(), rail.left());
        assert_eq!(overlay.right(), lane.right());
        assert_eq!(
            w.find("layer-analyze").label(),
            Some(format!("{} progress: 0.0%", last.label()).as_str())
        );
        view.update(cx, |v, cx| {
            v.select_event_at(last, 1.75 * v.viewport.pixels_per_second, w, cx);
            assert!(v.event_selection().is_none());
            v.begin_event_drag(
                last,
                v.timeline_bounds.center(),
                Modifiers::default(),
                w,
                cx,
            );
            assert!(v.event_drag.is_none());
            assert_eq!(v.layer_brightness(last, cx), 0.0);
            v.accept_event(w, cx);
            assert!(v.layers.active_cues().unwrap().items().is_empty());
        });
    });
    gate.release();
    cx.run_until_parked();
}
#[gpui_kit::test]
fn bulk_acceptance_reuses_index_and_counts_unique_suggestions(cx: &mut TestAppContext) {
    use crate::{
        annotations::events::EventSelection,
        app::workspace::{RedoCue, UndoCue},
    };
    let (view, cx, _) = setup(cx);
    let (_dir, root, _, _) = fixture(&view, cx, false);
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            v.select_layer(root, w, cx);
            let run = v.layers.events_result(&root).unwrap().run;
            let mut selection = EventSelection::single(root, run, 0);
            selection.ranges = Arc::new(std::iter::once(0..7).collect());
            v.layers.event = Some(selection.clone());
            v.record_history(cx);
            v.accept_event(w, cx);
            // The two equal-time Peak suggestions have the same acceptance identity.
            assert_eq!(v.layers.active_cues().unwrap().items().len(), 6);
            let origins: Vec<_> = v
                .layers
                .active_cues()
                .unwrap()
                .items()
                .iter()
                .map(|c| c.provenance.as_ref().unwrap())
                .collect();
            for origin in &origins[1..] {
                assert!(Arc::ptr_eq(&origin.processor, &origins[0].processor));
                assert!(Arc::ptr_eq(&origin.source, &origins[0].source));
                assert!(Arc::ptr_eq(
                    origin.audio_input.as_ref().unwrap(),
                    origins[0].audio_input.as_ref().unwrap()
                ));
                assert!(Arc::ptr_eq(
                    &origins[0].curve_event.as_ref().unwrap().input,
                    &origin.curve_event.as_ref().unwrap().input
                ));
            }
            v.select_layer(root, w, cx);
            v.layers.event = Some(selection.clone());
            assert!(v.event_accepted(root, 0.5));
            let scans = v.layers.active_cues().unwrap().acceptance_scans.get();
            for _ in 0..3 {
                assert_eq!(v.accepted_selected_count(), 6);
                assert_eq!(v.pending_selected_count(), 0);
                assert_eq!(
                    v.layers.active_cues().unwrap().acceptance_scans.get(),
                    scans
                );
            }
            v.accept_event(w, cx);
            assert_eq!(v.layers.active_cues().unwrap().items().len(), 6);
            v.undo_cue(&UndoCue, w, cx);
            assert!(v.layers.active_cues().unwrap().items().is_empty());
            v.redo_cue(&RedoCue, w, cx);
            v.select_layer(root, w, cx);
            v.layers.event = Some(selection);
            assert_eq!(v.accepted_selected_count(), 6);
        })
    });
}

#[gpui_kit::test]
fn beat_filter_ui_dense_selection_keeps_all_originals(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    let (_dir, _, _, last) = fixture(&view, cx, true);
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            let output = v
                .layers
                .events_result(&last)
                .unwrap()
                .output
                .as_ref()
                .unwrap();
            assert_eq!(output.events.times().len(), 100000);
            assert!(
                crate::layers::visible_events(output.events.times(), 0.0, 0.04, 1000.0).count()
                    <= 251
            );
            v.viewport = autolight_audio::viewport::Viewport::new(25000.0, 1000.0);
            let left = v.timeline_bounds.left();
            let y = v.timeline_bounds.center().y;
            v.begin_event_drag(last, point(left, y), Modifiers::default(), w, cx);
            v.preview_event_drag(point(left + px(1000.0), y), cx);
            v.finish_event_drag();
            assert_eq!(v.event_selection().unwrap().count(), 100000);
            v.record_history(cx);
            v.accept_event(w, cx);
            assert_eq!(v.layers.active_cues().unwrap().items().len(), 100000);
            let cues = v.layers.active_cues().unwrap().items();
            let first = cues[0]
                .provenance
                .as_ref()
                .unwrap()
                .event_filter
                .as_ref()
                .unwrap();
            let last_filter = cues
                .last()
                .unwrap()
                .provenance
                .as_ref()
                .unwrap()
                .event_filter
                .as_ref()
                .unwrap();
            for (first, last) in first.stages.iter().zip(&last_filter.stages) {
                let (
                    crate::annotations::cues::EventFilterStage::BeatFilter {
                        input: a,
                        parent_index: ai,
                        ..
                    },
                    crate::annotations::cues::EventFilterStage::BeatFilter {
                        input: b,
                        parent_index: bi,
                        ..
                    },
                ) = (first, last)
                else {
                    panic!("expected beat stages");
                };
                assert!(Arc::ptr_eq(a, b));
                assert_ne!(ai, bi, "per-event ancestry must remain distinct");
            }
            let scans = v.layers.active_cues().unwrap().acceptance_scans.get();
            assert!(v.event_accepted(last, 0.0));
            assert!(v.event_accepted(last, 24999.75));
            assert_eq!(
                v.layers.active_cues().unwrap().acceptance_scans.get(),
                scans + 100000
            );
            assert!(v.event_accepted(last, 100.0));
            assert_eq!(
                v.layers.active_cues().unwrap().acceptance_scans.get(),
                scans + 100000
            );
            v.undo_cue(&crate::app::workspace::UndoCue, w, cx);
            assert!(v.layers.active_cues().unwrap().items().is_empty());
            v.redo_cue(&crate::app::workspace::RedoCue, w, cx);
            assert_eq!(v.layers.active_cues().unwrap().items().len(), 100000);
        })
    });
}
