use crate::{
    app::workspace::Workspace,
    layers::{LayerId, LayerKind},
    processing::event_detection::{EventSource, RegionFilterMode, RegionMode},
    tests::support::{Gate, Wait, install_region_steps, install_strength_scene, setup},
};
use autolight_analysis::signal_curve::SignalCurve;
use gpui_kit::{Entity, TestAppContext, VisualTestContext};
use std::sync::Arc;

fn fixture(view: &Entity<Workspace>, cx: &mut VisualTestContext) -> (LayerId, LayerId, LayerId) {
    let ids = cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            install_region_steps(v);
            let mut values = vec![0.0; 200];
            for i in [5, 25, 55, 95, 125, 185] {
                values[i] = 0.8;
            }
            install_strength_scene(
                v,
                LayerId::OnsetStrength,
                Arc::new(SignalCurve::new(values, 0.1, 20.0).unwrap()),
            );
            let events = v
                .add_child_layer(LayerKind::Events, LayerId::OnsetStrength, w, cx)
                .unwrap();
            let regions = v
                .add_child_layer(LayerKind::Regions, LayerId::Energy, w, cx)
                .unwrap();
            let filter = v
                .add_child_layer(LayerKind::RegionFilter, events, w, cx)
                .unwrap();
            assert!(v.layers.events_result(&filter).unwrap().output.is_none());
            v.set_region_filter_source(filter, Some(regions), cx);
            (events, regions, filter)
        })
    });
    cx.run_until_parked();
    ids
}
fn times(v: &Workspace, id: LayerId) -> Vec<f32> {
    let output = v
        .layers
        .events_result(&id)
        .unwrap()
        .output
        .as_ref()
        .unwrap_or_else(|| {
            panic!(
                "{id:?}: {:?}, {:?}",
                v.numeric_controls_for(id).map(|e| &e.error),
                v.input_feedback(
                    id,
                    v.layer_processing(id),
                    v.input_queries().input_ready(id).err()
                )
            )
        });
    assert!(v.input_queries().event_output_is_current(id, output));
    output.events.times().to_vec()
}

#[gpui_kit::test]
fn region_filter_state_first_publication_and_both_input_updates(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    let (events, regions, filter) = fixture(&view, cx);
    let nested = cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            assert_eq!(times(v, filter), vec![2.5, 9.5]);
            let o = v
                .layers
                .events_result(&filter)
                .unwrap()
                .output
                .as_ref()
                .unwrap();
            let EventSource::RegionFiltered {
                snapshot,
                regions: selected,
            } = &o.source
            else {
                panic!()
            };
            assert_eq!(snapshot.input.parent, events);
            assert_eq!(selected.input.layer, regions);
            assert_eq!(o.parent_indices, vec![1, 3]);
            assert_eq!(o.events.strengths().unwrap(), &[0.8, 0.8]);
            let nested = v
                .add_child_layer(LayerKind::BeatFilter, filter, w, cx)
                .unwrap();
            v.set_region_filter_mode(filter, RegionFilterMode::Outside, cx);
            nested
        })
    });
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        assert_eq!(times(v, filter), vec![0.5, 5.5, 12.5, 18.5]);
        assert!(!v.input_stale(nested));
    });
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            v.set_region_mode(regions, RegionMode::Below, w, cx)
        })
    });
    cx.run_until_parked();
    view.read_with(cx, |v, _| assert_eq!(times(v, filter), vec![2.5, 9.5]));
    view.update(cx, |v, cx| {
        v.set_event_detector(
            events,
            crate::processing::event_detection::DetectorKind::Crossings,
            cx,
        )
    });
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        let parent = v
            .layers
            .events_result(&events)
            .unwrap()
            .output
            .as_ref()
            .unwrap();
        let got = times(v, filter);
        assert_eq!(got.len(), 2);
        assert!(got.iter().all(|t| parent.events.times().contains(t)));
        assert!(!v.input_stale(nested));
    });
}

#[gpui_kit::test]
fn region_filter_state_removed_source_blocks_outside_and_undo_restores(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    let (_, regions, filter) = fixture(&view, cx);
    view.update(cx, |v, cx| {
        v.set_region_filter_mode(filter, RegionFilterMode::Outside, cx)
    });
    cx.run_until_parked();
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            v.record_history(cx);
            v.remove_layer(regions, w, cx);
            assert!(v.layers.events_result(&filter).unwrap().output.is_none());
            assert!(v.region_snapshot(filter).is_err());
            assert_eq!(
                v.layers.detector(filter).unwrap().region_source,
                Some(regions)
            );
            v.undo_cue(&crate::app::workspace::UndoCue, w, cx);
        })
    });
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        assert_eq!(times(v, filter), vec![0.5, 5.5, 12.5, 18.5])
    });
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            v.redo_cue(&crate::app::workspace::RedoCue, w, cx)
        })
    });
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        assert!(v.layers.events_result(&filter).unwrap().output.is_none())
    });
}

#[gpui_kit::test]
fn region_filter_state_source_switch_rejects_pending_and_empty_ready_is_valid(
    cx: &mut TestAppContext,
) {
    let (view, cx, _) = setup(cx);
    let (_, _, filter) = fixture(&view, cx);
    let empty = cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            let empty = v
                .add_child_layer(LayerKind::Regions, LayerId::OnsetStrength, w, cx)
                .unwrap();
            v.set_numeric_value(empty, "entry", 100.0, cx);
            v.queue_live_update(empty, true, cx).unwrap();
            empty
        })
    });
    cx.run_until_parked();
    let gate = Arc::new(Gate::default());
    view.update(cx, |v, cx| {
        v.jobs.gate = Some(Box::pin(Wait(gate.clone())));
        v.set_region_filter_mode(filter, RegionFilterMode::Outside, cx);
    });
    cx.run_until_parked();
    view.update(cx, |v, cx| {
        v.set_region_filter_source(filter, Some(empty), cx);
        v.set_region_filter_mode(filter, RegionFilterMode::Inside, cx);
    });
    gate.release();
    cx.run_until_parked();
    view.read_with(cx, |v, _| assert!(times(v, filter).is_empty()));
    view.update(cx, |v, cx| {
        v.set_region_filter_mode(filter, RegionFilterMode::Outside, cx)
    });
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        assert_eq!(times(v, filter), vec![0.5, 2.5, 5.5, 9.5, 12.5, 18.5])
    });
    view.update(cx, |v, cx| v.set_region_filter_source(filter, None, cx));
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        assert!(v.layers.events_result(&filter).unwrap().output.is_none())
    });
}

#[gpui_kit::test]
fn region_filter_state_duplicate_remaps_internal_and_retains_external_sources(
    cx: &mut TestAppContext,
) {
    let (view, cx, _) = setup(cx);
    let (_, regions, filter) = fixture(&view, cx);
    let (solo, branch, copied_regions, copied_filter) = cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            let solo = v.duplicate_layer(filter, w, cx).unwrap();
            assert_eq!(
                v.layers.detector(solo).unwrap().region_source,
                Some(regions)
            );
            let original = v.layers.subtree_ids(LayerId::Audio);
            let branch = v.duplicate_layer(LayerId::Audio, w, cx).unwrap();
            let copy = v.layers.subtree_ids(branch);
            let copied_regions = copy[original.iter().position(|id| *id == regions).unwrap()];
            let copied_filter = copy[original.iter().position(|id| *id == filter).unwrap()];
            assert_eq!(
                v.layers.detector(copied_filter).unwrap().region_source,
                Some(copied_regions)
            );
            (solo, branch, copied_regions, copied_filter)
        })
    });
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        assert_eq!(times(v, solo), vec![2.5, 9.5]);
        assert_eq!(times(v, copied_filter), vec![2.5, 9.5]);
        let output = v
            .layers
            .events_result(&copied_filter)
            .unwrap()
            .output
            .as_ref()
            .unwrap();
        let EventSource::RegionFiltered { regions, .. } = &output.source else {
            panic!()
        };
        assert_eq!(regions.input.layer, copied_regions);
        assert!(
            v.layers
                .subtree_ids(branch)
                .contains(&regions.input.curve.parent)
        );
    });
    cx.update(|w, cx| view.update(cx, |v, cx| v.remove_layer(regions, w, cx)));
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        assert!(v.layers.events_result(&solo).unwrap().output.is_none());
        assert_eq!(times(v, copied_filter), vec![2.5, 9.5]);
    });
}

#[gpui_kit::test]
fn region_filter_state_region_ancestor_invalidation_clears_external_dependents(
    cx: &mut TestAppContext,
) {
    let (view, cx, _) = setup(cx);
    let (_, regions, filter) = fixture(&view, cx);
    let gate = Arc::new(Gate::default());
    view.update(cx, |v, cx| {
        v.jobs.gate = Some(Box::pin(Wait(gate.clone())));
        v.set_region_filter_mode(filter, RegionFilterMode::Outside, cx);
    });
    cx.run_until_parked();
    view.update(cx, |v, cx| {
        v.invalidate_branch(LayerId::Energy, true, cx);
        assert!(v.layers.events_result(&filter).unwrap().output.is_none());
        assert!(v.region_snapshot(filter).is_err());
    });
    gate.release();
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        assert!(v.layers.events_result(&filter).unwrap().output.is_none())
    });
    view.update(cx, |v, cx| {
        crate::tests::support::install_energy_scene(v, LayerId::Energy, Default::default(), None);
        v.reconcile_dependents(LayerId::Energy, cx);
    });
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        assert!(v.layers.events_result(&regions).unwrap().output.is_some());
        assert!(!v.input_stale(filter));
    });
}

#[gpui_kit::test]
fn region_filter_state_settings_history_and_frozen_mixed_provenance(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    let (_, regions, filter) = fixture(&view, cx);
    let beat = cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            v.add_child_layer(LayerKind::BeatFilter, filter, w, cx)
                .unwrap()
        })
    });
    cx.run_until_parked();
    let origin = cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            assert_eq!(times(v, beat), vec![2.5, 9.5]);
            v.select_event_at(beat, 2.5 * v.viewport.pixels_per_second, w, cx);
            v.record_history(cx);
            v.accept_event(w, cx);
            let origin = v.layers.active_cues().unwrap().items()[0]
                .provenance
                .clone()
                .unwrap();
            let stages = &origin.event_filter.as_ref().unwrap().stages;
            let crate::annotations::cues::EventFilterStage::RegionFilter {
                regions: source,
                mode,
                parent_index,
                ..
            } = &stages[0]
            else {
                panic!()
            };
            assert_eq!(source.layer, regions);
            assert_eq!(*mode, RegionFilterMode::Inside);
            assert_eq!(*parent_index, 1);
            assert!(matches!(
                &stages[1],
                crate::annotations::cues::EventFilterStage::BeatFilter { .. }
            ));
            let json = serde_json::to_string(&origin).unwrap();
            assert_eq!(
                serde_json::from_str::<crate::annotations::cues::CueProvenance>(&json).unwrap(),
                origin
            );
            // Old untagged Beat Filter stages retain their serialized clipboard shape.
            let old = serde_json::to_value(&stages[1]).unwrap();
            assert!(old.get("settings").is_some() && old.get("grid").is_some());
            assert_eq!(
                serde_json::from_value::<crate::annotations::cues::EventFilterStage>(old).unwrap(),
                stages[1]
            );
            v.select_layer(filter, w, cx);
            v.record_history(cx);
            v.set_region_filter_mode(filter, RegionFilterMode::Outside, cx);
            origin
        })
    });
    cx.run_until_parked();
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            assert_eq!(times(v, filter), vec![0.5, 5.5, 12.5, 18.5]);
            v.undo_cue(&crate::app::workspace::UndoCue, w, cx);
        })
    });
    cx.run_until_parked();
    view.read_with(cx, |v, _| assert_eq!(times(v, filter), vec![2.5, 9.5]));
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            v.redo_cue(&crate::app::workspace::RedoCue, w, cx);
            v.record_history(cx);
            v.set_region_filter_source(filter, None, cx);
            v.undo_cue(&crate::app::workspace::UndoCue, w, cx);
        })
    });
    cx.run_until_parked();
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            assert_eq!(
                v.layers.detector(filter).unwrap().region_source,
                Some(regions)
            );
            assert_eq!(
                v.layers.active_cues().unwrap().items()[0]
                    .provenance
                    .as_ref(),
                Some(&origin)
            );
            v.remove_layer(regions, w, cx);
            assert_eq!(
                v.layers.active_cues().unwrap().items()[0]
                    .provenance
                    .as_ref(),
                Some(&origin)
            );
        })
    });
}

#[gpui_kit::test]
fn region_filter_state_uses_regions_from_another_processed_audio_provider(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    let (_, _, filter) = fixture(&view, cx);
    let eq = cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            v.add_child_layer(LayerKind::FrequencyFilter, LayerId::Audio, w, cx)
                .unwrap()
        })
    });
    cx.run_until_parked();
    let alternate = cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            let strength = v
                .add_child_layer(LayerKind::OnsetStrength, eq, w, cx)
                .unwrap();
            let curve = v
                .layers
                .energy_result(&LayerId::Energy)
                .unwrap()
                .output
                .as_ref()
                .unwrap()
                .curve
                .clone();
            install_strength_scene(v, strength, curve);
            let regions = v
                .add_child_layer(LayerKind::Regions, strength, w, cx)
                .unwrap();
            v.set_region_filter_source(filter, Some(regions), cx);
            regions
        })
    });
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        assert_eq!(times(v, filter), vec![2.5, 9.5]);
        let snapshot = v.region_snapshot(filter).unwrap();
        assert_eq!(snapshot.input.layer, alternate);
        assert_eq!(
            snapshot.input.curve.audio_input.key.provider,
            crate::processing::inputs::audio::AudioInput::Layer(eq)
        );
        let parent = v
            .layers
            .events_result(&filter)
            .unwrap()
            .output
            .as_ref()
            .unwrap();
        assert_eq!(
            parent.audio_input().key.provider,
            crate::processing::inputs::audio::AudioInput::Original
        );
    });
}

#[gpui_kit::test]
fn region_filter_state_controls_select_named_regions_and_mode(cx: &mut TestAppContext) {
    use gpui_kit::test::TestWindowExt;
    let (view, cx, _) = setup(cx);
    let (_, regions, filter) = fixture(&view, cx);
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            v.layers.rename(regions, "Loud sections").unwrap();
            v.select_layer(filter, w, cx);
        });
        w.render_frame(cx);
        view.read_with(cx, |v, _| {
            assert_eq!(v.perf.borrow().region_choice_builds, 0)
        });
        let source = w.find("region-filter-source-button").bounds();
        let mode = w.find("region-filter-Outside").bounds();
        assert!(source.size.width > gpui_kit::px(40.0));
        assert!(mode.size.width > gpui_kit::px(40.0));
        w.click("region-filter-Outside", cx);
    });
    cx.run_until_parked();
    cx.update(|w, cx| {
        view.read_with(cx, |v, _| {
            assert_eq!(times(v, filter), vec![0.5, 5.5, 12.5, 18.5])
        });
        w.click("region-filter-source-button", cx);
        w.click("region-filter-source-none", cx);
        view.read_with(cx, |v, _| assert!(v.perf.borrow().region_choice_builds > 0));
    });
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        assert!(v.layers.events_result(&filter).unwrap().output.is_none());
        assert_eq!(v.layers.detector(filter).unwrap().region_source, None);
    });
    cx.update(|w, cx| {
        w.click("region-filter-source-button", cx);
        w.click(format!("region-filter-source-{}", regions.key()), cx);
    });
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        assert_eq!(times(v, filter), vec![0.5, 5.5, 12.5, 18.5])
    });
}

#[gpui_kit::test]
fn region_filter_state_redo_resumes_first_pending_filter_publication(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    let (_, regions, filter) = fixture(&view, cx);
    let gate = Arc::new(Gate::default());
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            v.set_region_filter_source(filter, None, cx);
            v.record_history(cx);
            v.jobs.gate = Some(Box::pin(Wait(gate.clone())));
            v.set_region_filter_source(filter, Some(regions), cx);
            assert!(v.layers.events_result(&filter).unwrap().output.is_none());
            v.record_history(cx);
            v.undo_cue(&crate::app::workspace::UndoCue, w, cx);
            assert_eq!(v.layers.detector(filter).unwrap().region_source, None);
        })
    });
    gate.release();
    cx.run_until_parked();
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            v.redo_cue(&crate::app::workspace::RedoCue, w, cx)
        })
    });
    cx.run_until_parked();
    view.read_with(cx, |v, _| assert_eq!(times(v, filter), vec![2.5, 9.5]));
}

#[gpui_kit::test]
fn region_filter_state_redo_resumes_pending_regions_input(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    let (_, _, filter) = fixture(&view, cx);
    let gate = Arc::new(Gate::default());
    let pending = cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            v.set_region_filter_source(filter, None, cx);
            v.record_history(cx);
            v.jobs.gate = Some(Box::pin(Wait(gate.clone())));
            let pending = v
                .add_child_layer(LayerKind::Regions, LayerId::Energy, w, cx)
                .unwrap();
            v.set_region_filter_source(filter, Some(pending), cx);
            assert!(v.layers.events_result(&pending).unwrap().output.is_none());
            v.record_history(cx);
            v.undo_cue(&crate::app::workspace::UndoCue, w, cx);
            pending
        })
    });
    gate.release();
    cx.run_until_parked();
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            v.redo_cue(&crate::app::workspace::RedoCue, w, cx)
        })
    });
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        assert!(
            v.input_queries().event_output_is_current(
                pending,
                v.layers
                    .events_result(&pending)
                    .unwrap()
                    .output
                    .as_ref()
                    .unwrap()
            )
        );
        assert_eq!(times(v, filter), vec![2.5, 9.5]);
    });
}

#[gpui_kit::test]
fn region_filter_state_duplicate_branch_with_pending_regions_uses_copied_inputs(
    cx: &mut TestAppContext,
) {
    let (view, cx, _) = setup(cx);
    let (_, regions, filter) = fixture(&view, cx);
    let gate = Arc::new(Gate::default());
    let (copied_regions, copied_filter) = cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            v.jobs.gate = Some(Box::pin(Wait(gate.clone())));
            v.set_region_mode(regions, RegionMode::Below, w, cx);
            assert!(v.layers.events_result(&filter).unwrap().output.is_none());
            let original = v.layers.subtree_ids(LayerId::Audio);
            let branch = v.duplicate_layer(LayerId::Audio, w, cx).unwrap();
            let copy = v.layers.subtree_ids(branch);
            (
                copy[original.iter().position(|id| *id == regions).unwrap()],
                copy[original.iter().position(|id| *id == filter).unwrap()],
            )
        })
    });
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        assert_eq!(times(v, copied_filter), vec![0.5, 5.5, 12.5, 18.5]);
        assert_eq!(
            v.region_snapshot(copied_filter).unwrap().input.layer,
            copied_regions
        );
    });
    gate.release();
    cx.run_until_parked();
}

#[gpui_kit::test]
fn region_filter_state_long_selected_name_stays_inside_inspector(cx: &mut TestAppContext) {
    use gpui_kit::{px, size, test::TestWindowExt};
    let (view, cx, _) = setup(cx);
    let (_, regions, filter) = fixture(&view, cx);
    cx.simulate_resize(size(px(820.0), px(800.0)));
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            v.layers.rename(regions, &"W".repeat(120)).unwrap();
            v.select_layer(filter, w, cx);
        });
        w.render_frame(cx);
        let outer = w.find("layer-inspector").bounds();
        for key in [
            "region-filter-source-button",
            "region-filter-Inside",
            "region-filter-Outside",
        ] {
            let b = w.find(key).bounds();
            assert!(
                b.left() >= outer.left()
                    && b.right() <= outer.right()
                    && b.bottom() <= outer.bottom(),
                "{key}: {b:?}, outer: {outer:?}"
            );
        }
    });
}

#[gpui_kit::test]
fn region_filter_state_deep_mixed_chain_refreshes_shared_secondary_source(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    let (_, regions, first) = fixture(&view, cx);
    let chain = cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            let second = v
                .add_child_layer(LayerKind::RegionFilter, first, w, cx)
                .unwrap();
            v.set_region_filter_source(second, Some(regions), cx);
            let beat = v
                .add_child_layer(LayerKind::BeatFilter, second, w, cx)
                .unwrap();
            let last = v
                .add_child_layer(LayerKind::RegionFilter, beat, w, cx)
                .unwrap();
            v.set_region_filter_source(last, Some(regions), cx);
            [first, second, beat, last]
        })
    });
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        for id in chain {
            assert_eq!(times(v, id), vec![2.5, 9.5]);
        }
        let o = v
            .layers
            .events_result(&chain[3])
            .unwrap()
            .output
            .as_ref()
            .unwrap();
        assert_eq!(o.filter_provenance(chain[3], 0).unwrap().stages.len(), 4);
    });
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            v.set_region_mode(regions, RegionMode::Below, w, cx)
        })
    });
    cx.run_until_parked();
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            for id in chain {
                assert_eq!(times(v, id), vec![0.5, 5.5, 12.5, 18.5]);
            }
            v.remove_layer(regions, w, cx);
            for id in chain {
                assert!(v.layers.events_result(&id).unwrap().output.is_none());
            }
        })
    });
}

#[gpui_kit::test]
fn region_filter_state_diamond_invalidation_preserves_feedback_and_unrelated_outputs(
    cx: &mut TestAppContext,
) {
    let (view, cx, _) = setup(cx);
    let (events, regions, first) = fixture(&view, cx);
    let (second, density) = cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            let second = v
                .add_child_layer(LayerKind::RegionFilter, first, w, cx)
                .unwrap();
            v.set_region_filter_source(second, Some(regions), cx);
            let density = v
                .add_child_layer(LayerKind::Density, second, w, cx)
                .unwrap();
            (second, density)
        })
    });
    cx.run_until_parked();
    view.update(cx, |v, cx| {
        let original_events = v
            .layers
            .events_result(&events)
            .unwrap()
            .output
            .clone()
            .unwrap();
        assert!(
            v.layers
                .descriptors_result(&density)
                .unwrap()
                .output
                .is_some()
        );
        v.jobs.get_mut(&first).unwrap().message = Some("Secondary input changed".into());
        v.jobs.get_mut(&second).unwrap().message = Some("Old descendant feedback".into());
        v.jobs.get_mut(&density).unwrap().message = Some("Old descendant feedback".into());
        v.reconcile_processing(
            LayerId::Energy,
            crate::processing::graph::Change::Requested,
            cx,
        );
        for id in [regions, first, second] {
            assert!(
                v.layers.events_result(&id).unwrap().output.is_none(),
                "{id:?}"
            );
        }
        assert!(
            v.layers
                .descriptors_result(&density)
                .unwrap()
                .output
                .is_none()
        );
        assert_eq!(
            v.jobs.get(&first).unwrap().message.as_deref(),
            Some("Secondary input changed")
        );
        assert!(v.jobs.get(&second).unwrap().message.is_none());
        assert!(v.jobs.get(&density).unwrap().message.is_none());
        assert!(Arc::ptr_eq(
            v.layers
                .events_result(&events)
                .unwrap()
                .output
                .as_ref()
                .unwrap(),
            &original_events
        ));
        assert!(
            v.layers
                .energy_result(&LayerId::Energy)
                .unwrap()
                .output
                .is_some()
        );
        v.reconcile_dependents(LayerId::Energy, cx);
    });
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        assert_eq!(times(v, first), vec![2.5, 9.5]);
        assert_eq!(times(v, second), vec![2.5, 9.5]);
        let output = v
            .layers
            .descriptors_result(&density)
            .unwrap()
            .output
            .as_ref()
            .unwrap();
        assert!(v.input_queries().descriptor_current(density, output));
    });
}

fn invalidate_overlapping_branch(
    cx: &mut TestAppContext,
    policy: crate::processing::graph::invalidation::AuditionInvalidation,
) {
    use crate::processing::graph::invalidation::AuditionInvalidation;
    let (view, cx, _) = setup(cx);
    let (events, regions, filter) = fixture(&view, cx);
    let density = cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            v.add_child_layer(LayerKind::Density, filter, w, cx)
                .unwrap()
        })
    });
    cx.run_until_parked();
    view.update(cx, |v, cx| {
        let ids = [events, regions, filter, density];
        let generations = ids.map(|id| v.jobs.generation(id));
        assert!(
            v.layers
                .descriptors_result(&density)
                .unwrap()
                .output
                .is_some()
        );
        v.jobs.get_mut(&filter).unwrap().message = Some("Secondary input changed".into());
        v.jobs.get_mut(&density).unwrap().message = Some("Old descendant feedback".into());
        v.invalidate_branch_with_policy(LayerId::Audio, false, policy, cx);
        for (id, before) in ids.into_iter().zip(generations) {
            assert_eq!(
                v.jobs.generation(id) - before,
                1,
                "{id:?} invalidated twice"
            );
        }
        // A secondary dependency clears retained output even under RetainApplied.
        assert!(v.layers.events_result(&filter).unwrap().output.is_none());
        assert_eq!(
            v.jobs.get(&filter).unwrap().message.as_deref(),
            Some("Secondary input changed")
        );

        assert!(
            v.layers
                .descriptors_result(&density)
                .unwrap()
                .output
                .is_none()
        );
        assert!(v.jobs.get(&density).unwrap().message.is_none());
        assert_eq!(
            v.layers.events_result(&events).unwrap().output.is_some(),
            policy == AuditionInvalidation::RetainApplied
        );
    });
}

#[gpui_kit::test]
fn branch_invalidation_overlapping_regions_apply_once_with_fallback(cx: &mut TestAppContext) {
    invalidate_overlapping_branch(
        cx,
        crate::processing::graph::invalidation::AuditionInvalidation::Fallback,
    );
}

#[gpui_kit::test]
fn branch_invalidation_overlapping_regions_apply_once_with_retention(cx: &mut TestAppContext) {
    invalidate_overlapping_branch(
        cx,
        crate::processing::graph::invalidation::AuditionInvalidation::RetainApplied,
    );
}

#[gpui_kit::test]
fn signal_freshness_reuses_retained_metadata_without_snapshot_builds(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    let (_, _, filter) = fixture(&view, cx);
    let (beat, density, nested) = cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            let beat = v
                .add_child_layer(LayerKind::BeatFilter, filter, w, cx)
                .unwrap();
            let density = v.add_child_layer(LayerKind::Density, beat, w, cx).unwrap();
            let nested = v
                .add_child_layer(LayerKind::Events, density, w, cx)
                .unwrap();
            (beat, density, nested)
        })
    });
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        // Positive control: explicit capture still constructs metadata.
        v.region_snapshot(filter).unwrap();
        v.event_snapshot(v.layers.binding(beat).unwrap()).unwrap();
        v.curve_input(nested).unwrap();
        assert!(v.perf.borrow().signal_snapshot_builds >= 3);
        v.perf.borrow_mut().signal_snapshot_builds = 0;
        for _ in 0..20 {
            for id in [filter, beat, nested] {
                let output = v
                    .layers
                    .events_result(&id)
                    .unwrap()
                    .output
                    .as_ref()
                    .unwrap();
                assert!(v.computation_current(id));
                assert!(v.input_queries().event_output_is_current(id, output));
                assert!(!v.input_stale(id));
                assert!(
                    v.input_feedback(
                        id,
                        v.layer_processing(id),
                        v.input_queries().input_ready(id).err()
                    )
                    .is_none()
                );
            }
            let output = v
                .layers
                .descriptors_result(&density)
                .unwrap()
                .output
                .as_ref()
                .unwrap();
            assert!(v.input_queries().descriptor_current(density, output));
        }
        assert_eq!(
            v.perf.borrow().signal_snapshot_builds,
            0,
            "freshness rebuilt provenance"
        );
    });
}

#[gpui_kit::test]
fn signal_freshness_rejects_changed_event_and_region_metadata(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    let (_, _, filter) = fixture(&view, cx);
    view.read_with(cx, |v, _| {
        let source = &v
            .layers
            .events_result(&filter)
            .unwrap()
            .output
            .as_ref()
            .unwrap()
            .source;
        let EventSource::RegionFiltered { snapshot, regions } = source else {
            panic!()
        };
        let event_edits: [fn(&mut crate::processing::inputs::events::EventInput); 4] = [
            |i| i.binding.revision += 1,
            |i| i.parent_run += 1,
            |i| i.audio_input.name.push_str("changed"),
            |i| {
                Arc::make_mut(&mut i.audio_input.lineage)[0]
                    .name
                    .push_str("changed")
            },
        ];
        for edit in event_edits {
            let mut captured = snapshot.clone();
            edit(Arc::make_mut(&mut captured.input));
            assert!(!v.event_snapshot_is_current(filter, &captured));
        }
        let mut captured = snapshot.clone();
        captured.parent = Arc::new((*captured.parent).clone());
        assert!(!v.event_snapshot_is_current(filter, &captured));
        let region_edits: [fn(&mut crate::processing::inputs::regions::RegionInput); 3] = [
            |i| i.binding.revision += 1,
            |i| i.run += 1,
            |i| {
                Arc::make_mut(&mut i.curve)
                    .audio_input
                    .name
                    .push_str("changed")
            },
        ];
        for edit in region_edits {
            let mut captured = (**regions).clone();
            edit(Arc::make_mut(&mut captured.input));
            assert!(!v.region_snapshot_is_current(filter, &captured));
        }
        let mut captured = (**regions).clone();
        captured.output = Arc::new((*captured.output).clone());
        assert!(!v.region_snapshot_is_current(filter, &captured));
    });
}

#[gpui_kit::test]
fn history_reuses_late_filter_after_restoring_its_later_secondary_input(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    let (_, regions, filter) = fixture(&view, cx);
    cx.update(|_, cx| {
        view.update(cx, |v, cx| {
            v.layers
                .move_subtree(
                    LayerId::OnsetStrength,
                    crate::layers::Placement {
                        parent: Some(LayerId::Audio),
                        before: Some(LayerId::Energy),
                    },
                )
                .unwrap();
            let index = |id| v.layers.records().iter().position(|l| l.id == id).unwrap();
            assert!(index(filter) < index(regions));
            v.layers.events_result_mut(&filter).unwrap().output = None;
            v.record_history(cx);
            v.snap_enabled = !v.snap_enabled;
            v.record_history(cx);
            v.queue_live_update(filter, true, cx).unwrap();
        })
    });
    cx.run_until_parked();
    let completed = view.read_with(cx, |v, _| {
        v.layers
            .events_result(&filter)
            .unwrap()
            .output
            .clone()
            .unwrap()
    });
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            let retired = v.begin_job(regions).unwrap();
            v.undo_cue(&crate::app::workspace::UndoCue, w, cx);
            assert!(retired.load(std::sync::atomic::Ordering::Relaxed));
            assert!(
                v.layers
                    .events_result(&filter)
                    .unwrap()
                    .output
                    .as_ref()
                    .is_some_and(|o| Arc::ptr_eq(o, &completed)),
                "undo must reuse the completion after restoring the secondary input"
            );
            assert!(
                !v.live_running(filter),
                "undo must not schedule another derivation"
            );
        })
    });
}

impl crate::app::workspace::Workspace {
    pub(crate) fn event_snapshot_is_current(
        &self,
        id: crate::layers::LayerId,
        captured: &crate::processing::inputs::events::EventSnapshot,
    ) -> bool {
        self.layers
            .binding(id)
            .and_then(|b| self.event_snapshot(b).ok())
            .is_some_and(|s| s.equivalent(captured))
    }
    pub(crate) fn region_snapshot_is_current(
        &self,
        id: crate::layers::LayerId,
        captured: &crate::processing::inputs::regions::RegionSnapshot,
    ) -> bool {
        self.region_snapshot(id)
            .is_ok_and(|s| s.equivalent(captured))
    }
}

#[gpui_kit::test]
fn invalidation_observes_each_pending_cancellation_and_old_timers_cannot_restart_it(
    cx: &mut TestAppContext,
) {
    use crate::processing::{graph::invalidation::AuditionInvalidation, jobs::Outcome};
    let (view, cx, _) = setup(cx);
    let (events, regions, _) = fixture(&view, cx);
    view.update(cx, |v, cx| {
        v.perf.borrow_mut().capture.start();
        v.layers.detector_mut(regions).unwrap().minimum_duration += 0.123;
        v.queue_live_update(regions, false, cx).unwrap();
        v.layers.detector_mut(events).unwrap().sensitivity *= 0.8;
        v.queue_live_update(events, false, cx).unwrap();
        assert_eq!(v.perf.borrow().capture.active.len(), 2);
        v.invalidate_inputs(
            &[],
            &[LayerId::Audio],
            true,
            AuditionInvalidation::Fallback,
            cx,
        );
        let metrics = v.perf.borrow();
        assert!(metrics.capture.active.is_empty());
        assert_eq!(metrics.capture.runs.len(), 2);
        assert!(
            metrics
                .capture
                .runs
                .iter()
                .all(|run| run.outcome == Outcome::Cancelled)
        );
    });
    cx.executor()
        .advance_clock(std::time::Duration::from_millis(100));
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        assert!(!v.live_running(events) && !v.live_running(regions));
        assert_eq!(v.perf.borrow().capture.runs.len(), 2);
    });
}
