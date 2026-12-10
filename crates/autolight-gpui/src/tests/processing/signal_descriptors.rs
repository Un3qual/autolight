use crate::{
    layers::{LayerId, LayerKind},
    tests::support::{import_tone, setup},
};
use gpui_kit::TestAppContext;

#[gpui_kit::test]
fn descriptor_layers_use_compatible_parents_and_independent_settings(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            import_tone(v);
            let balance = v
                .add_child_layer(LayerKind::FrequencyBalance, LayerId::Audio, w, cx)
                .unwrap();
            let second = v
                .add_child_layer(LayerKind::FrequencyBalance, LayerId::Audio, w, cx)
                .unwrap();
            assert_ne!(balance, second);
            assert!(
                v.add_child_layer(LayerKind::Density, LayerId::Audio, w, cx)
                    .is_err()
            );
            let density = v
                .add_child_layer(LayerKind::Density, LayerId::Events, w, cx)
                .unwrap();
            assert!(v.layers.descriptors_result(&density).is_some());
            assert!(v.layers.descriptor(balance).is_some());
            for kind in [LayerKind::Events, LayerKind::Changes, LayerKind::Regions] {
                assert!(v.can_add_child(kind, balance));
                assert!(v.can_add_child(kind, density));
            }
        })
    });
}

use crate::{
    app::workspace::{RedoCue, UndoCue, Workspace},
    processing::{
        event_detection::{DetectorKind, DetectorSettings},
        signal_descriptors::{Basis, Settings},
    },
    tests::support::{Gate, Wait, install_strength_scene},
};
use autolight_analysis::signal_curve::SignalCurve;
use gpui_kit::{Entity, VisualTestContext, test::TestWindowExt};
use std::sync::Arc;

fn density_fixture(view: &Entity<Workspace>, cx: &mut VisualTestContext) -> LayerId {
    let id = cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            let source = crate::tests::support::readable_source();

            v.sources.set_original(0, source);
            let mut values = vec![0.0; 2000];
            for i in (20..800).step_by(20).chain((800..1600).step_by(10)) {
                values[i] = 0.8;
            }
            install_strength_scene(
                v,
                LayerId::OnsetStrength,
                Arc::new(SignalCurve::new(values, 0.05, 100.0).unwrap()),
            );
            v.set_event_detector(LayerId::Events, DetectorKind::Peaks, cx);
            v.add_child_layer(LayerKind::Density, LayerId::Events, w, cx)
                .unwrap()
        })
    });
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        let output = v
            .layers
            .descriptors_result(&id)
            .unwrap()
            .output
            .as_ref()
            .unwrap();
        assert!(v.input_queries().descriptor_current(id, output));
        assert!((output.curve.value_at(20.0) - 0.125).abs() < 1e-6);
        assert!((output.curve.value_at(60.0) - 0.25).abs() < 1e-6);
        assert_eq!(output.curve.value_at(90.0), 0.0);
    });
    id
}

#[gpui_kit::test]
fn event_snapshot_reuse_requires_same_input_and_parent_output(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    let id = density_fixture(&view, cx);
    view.read_with(cx, |v, _| {
        let output = v
            .layers
            .descriptors_result(&id)
            .unwrap()
            .output
            .as_ref()
            .unwrap();
        let Basis::Density(snapshot) = &output.basis else {
            panic!("Expected event-based density");
        };
        let same = (**snapshot).clone();
        assert!(snapshot.equivalent(&same));
        let mut changed_input = same.clone();
        Arc::make_mut(&mut changed_input.input).parent_run += 1;
        assert!(!snapshot.equivalent(&changed_input));
        let mut replaced_output = same;
        replaced_output.parent = Arc::new((*snapshot.parent).clone());
        assert!(!snapshot.equivalent(&replaced_output));
    });
}

#[gpui_kit::test]
fn density_derives_filters_and_refreshes_its_detectors_after_upstream_edits(
    cx: &mut TestAppContext,
) {
    let (view, cx, _) = setup(cx);
    let id = density_fixture(&view, cx);
    let (events, changes, regions, filter, density2) = cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            let events = v.add_child_layer(LayerKind::Events, id, w, cx).unwrap();
            v.set_event_detector(events, DetectorKind::Crossings, cx);
            v.set_numeric_value(events, "threshold", 18.0, cx);
            v.queue_live_update(events, true, cx).unwrap();
            let changes = v.add_child_layer(LayerKind::Changes, id, w, cx).unwrap();
            let regions = v.add_child_layer(LayerKind::Regions, id, w, cx).unwrap();
            let filter = v
                .add_child_layer(LayerKind::BeatFilter, LayerId::Events, w, cx)
                .unwrap();
            let density2 = v
                .add_child_layer(LayerKind::Density, filter, w, cx)
                .unwrap();
            (events, changes, regions, filter, density2)
        })
    });
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        for child in [events, changes, regions] {

            assert!(v.input_queries().event_output_is_current(child, v.layers.events_result(&child).unwrap().output.as_ref().unwrap()));
            assert_eq!(v.layers.events_result(&child).unwrap().output.as_ref().unwrap().root_curve().0.parent, id);
        }
        let output = v.layers.descriptors_result(&density2)
            .unwrap()

            .output
            .as_ref()
            .unwrap();
        let Basis::Density(input) = &output.basis else {
            panic!()
        };
        assert_eq!(input.input.parent, filter);
        let frozen=crate::document::results::descriptors::EventSeriesInput::new(input);
        assert_eq!(frozen.filters.len(),1);
        assert!(matches!(&frozen.filters[0],crate::document::results::descriptors::SeriesFilter::Beat {input,grid} if input.parent==LayerId::Events && *grid==v.grid));
        assert!(v.input_queries().descriptor_current(density2, output));
        assert!(
            !v.layers.events_result(&events)
                .unwrap()

                .output
                .as_ref()
                .unwrap()
                .events
                .times()
                .is_empty()
        );
    });
    cx.update(|_w, cx| {
        view.update(cx, |v, cx| {
            v.set_numeric_value(LayerId::Events, "minimum_height", 95.0, cx);
            v.queue_live_update(LayerId::Events, true, cx).unwrap();
            assert!(v.layers.descriptors_result(&id).unwrap().output.is_none());
            assert!(v.layers.events_result(&events).unwrap().output.is_none());
        })
    });
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        for id in [id, density2] {
            let output = v
                .layers
                .descriptors_result(&id)
                .unwrap()
                .output
                .as_ref()
                .unwrap();
            assert!(v.input_queries().descriptor_current(id, output));
            assert!(output.curve.values().iter().all(|v| *v == 0.0));
        }
        assert!(
            v.layers
                .events_result(&events)
                .unwrap()
                .output
                .as_ref()
                .unwrap()
                .events
                .times()
                .is_empty()
        );
    });
}

#[gpui_kit::test]
fn balance_scans_audio_then_reuses_features_for_live_band_and_smoothing_controls(
    cx: &mut TestAppContext,
) {
    let (view, cx, _) = setup(cx);
    let id = cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            import_tone(v);
            v.add_child_layer(LayerKind::FrequencyBalance, LayerId::Audio, w, cx)
                .unwrap()
        })
    });
    cx.update(|w, cx| {
        w.render_frame(cx);
        w.click("descriptor-analyze", cx);
    });
    cx.run_until_parked();
    let before = view.read_with(cx, |v, _| {
        v.layers
            .descriptors_result(&id)
            .unwrap()
            .output
            .clone()
            .unwrap()
    });
    assert!(before.curve.values().iter().any(|v| *v > 0.0));
    cx.update(|w, cx| {
        w.render_frame(cx);
        w.click("balance-band-Treble", cx);
    });
    cx.run_until_parked();
    cx.update(|_w, cx| {
        view.update(cx, |v, cx| {
            v.set_numeric_value(id, "window", 2.0, cx);
            v.queue_live_update(id, true, cx).unwrap();
        })
    });
    cx.run_until_parked();
    view.read_with(cx,|v,_| {

        assert!(before.basis.equivalent(&v.layers.descriptors_result(&id).unwrap().output.as_ref().unwrap().basis));
        assert!(v.input_queries().descriptor_current(id,v.layers.descriptors_result(&id).unwrap().output.as_ref().unwrap()));
        assert!(matches!(v.layers.descriptors_result(&id).unwrap().output.as_ref().unwrap().settings(),Settings::Balance(c) if c.band==crate::processing::signal_descriptors::BalanceBand::Treble && c.smoothing_seconds==2.0));
        assert_ne!(before.curve.values(),v.layers.descriptors_result(&id).unwrap().output.as_ref().unwrap().curve.values());
    });
}

#[gpui_kit::test]
fn descriptor_history_duplicate_remove_and_typed_provenance_preserve_inputs(
    cx: &mut TestAppContext,
) {
    let (view, cx, _) = setup(cx);
    let id = density_fixture(&view, cx);
    let (copy, child) = cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            v.record_history(cx);
            let copy = v.duplicate_layer(id, w, cx).unwrap();
            let child = v.add_child_layer(LayerKind::Events, copy, w, cx).unwrap();
            v.set_event_detector(child, DetectorKind::Crossings, cx);
            v.set_numeric_value(child, "threshold", 18.0, cx);
            v.queue_live_update(child, true, cx).unwrap();
            (copy, child)
        })
    });
    cx.run_until_parked();
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            let output = v
                .layers
                .events_result(&child)
                .unwrap()
                .output
                .as_ref()
                .unwrap();
            let crate::processing::inputs::curves::CurveProducerSettings::Descriptor {
                events: Some(input),
                ..
            } = &output.root_curve().0.producer
            else {
                panic!()
            };
            assert_eq!(input.events.parent, LayerId::Events);
            assert_eq!(input.curve.parent, LayerId::OnsetStrength);
            assert!(matches!(input.detector, DetectorSettings::Peaks(_)));
            let encoded = serde_json::to_string(output.root_curve().0).unwrap();
            assert_eq!(
                *output.root_curve().0,
                serde_json::from_str(&encoded).unwrap()
            );
            v.select_layer(child, w, cx);
            v.layers.event = Some(crate::annotations::events::EventSelection::single(
                child,
                v.layers.events_result(&child).unwrap().run,
                0,
            ));
            v.accept_event(w, cx);
            assert!(
                v.layers
                    .cue_layers()
                    .any(|(_, c)| c.items().iter().any(|c| {
                        c.provenance
                            .as_ref()
                            .is_some_and(|p| p.curve_event.is_some())
                    }))
            );
            v.record_history(cx);
            v.set_numeric_value(copy, "ceiling", 4.0, cx);
            v.queue_live_update(copy, true, cx).unwrap();
        })
    });
    cx.run_until_parked();
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            assert_eq!(v.numeric_value(id, "ceiling", cx), 8.0);
            v.record_history(cx);
            v.undo_cue(&UndoCue, w, cx);
            assert_eq!(v.numeric_value(copy, "ceiling", cx), 8.0);
            v.redo_cue(&RedoCue, w, cx);
            assert_eq!(v.numeric_value(copy, "ceiling", cx), 4.0);
            v.record_history(cx);
            v.remove_layer(copy, w, cx);
            v.record_history(cx);
            assert!(v.layers.descriptors_result(&copy).is_none());
            assert!(v.layers.events_result(&child).is_none());
            v.undo_cue(&UndoCue, w, cx);
            assert!(v.layers.descriptors_result(&copy).is_some());
            assert!(v.layers.events_result(&child).is_some());
        })
    });
    cx.run_until_parked();
    view.read_with(cx, |v, _| assert!(!v.input_stale(copy)));
}

#[gpui_kit::test]
fn descriptor_pending_work_cannot_publish_after_upstream_change_or_import(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    let id = density_fixture(&view, cx);
    let gate = Arc::new(Gate::default());
    cx.update(|_w, cx| {
        view.update(cx, |v, cx| {
            v.jobs.gate = Some(Box::pin(Wait(gate.clone())));
            v.set_numeric_value(id, "ceiling", 4.0, cx);
            v.queue_live_update(id, true, cx).unwrap();
            assert!(
                v.curve_snapshot(crate::layers::InputBinding {
                    parent: Some(id),
                    revision: 0
                })
                .is_err()
            );
            v.invalidate_branch(LayerId::OnsetStrength, true, cx);
            v.sources
                .set_original(9, crate::tests::support::readable_source());
        })
    });
    gate.release();
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        assert!(v.layers.descriptors_result(&id).unwrap().output.is_none());
        assert!(v.jobs.get(&id).unwrap().token().is_none());
    });
}

#[gpui_kit::test]
fn balance_uses_immediate_nested_audio_and_rejects_a_move_to_different_pcm(
    cx: &mut TestAppContext,
) {
    let (view, cx, _) = setup(cx);
    let source = {
        let path = autolight_audio::test_support::fixture("tone.mp3");
        Arc::new(
            autolight_audio::audio_import::load_audio(
                &path,
                &crate::processing::job_progress::JobProgress::default(),
            )
            .unwrap(),
        )
    };
    let (percussive, harmonic) = crate::tests::support::pair(&view, cx, source);
    let id = cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            let id = v
                .add_child_layer(LayerKind::FrequencyBalance, harmonic, w, cx)
                .unwrap();
            v.analyze_descriptor(id, cx);
            id
        })
    });
    cx.run_until_parked();
    cx.update(|w,cx|view.update(cx,|v,cx| {

        assert_eq!(v.layers.descriptors_result(&id).unwrap().output.as_ref().unwrap().audio_input.as_ref().unwrap().key,v.audio_source(harmonic).unwrap().key);
        assert_ne!(v.layers.descriptors_result(&id).unwrap().output.as_ref().unwrap().audio_input.as_ref().unwrap().key,v.audio_source(percussive).unwrap().key);
        assert!(v.input_queries().descriptor_current(id,v.layers.descriptors_result(&id).unwrap().output.as_ref().unwrap()));
        assert!(v.validate_layer_move(id,crate::layers::Placement {parent:Some(LayerId::Audio),before:None}).is_err());
        let features=v.layers.descriptors_result(&id).unwrap().output.as_ref().unwrap().basis.clone();
        let copy=v.duplicate_layer(id,w,cx).unwrap();
        assert!(v.layers.descriptors_result(&copy).unwrap().output.as_ref().unwrap().basis.equivalent(&features));
        v.record_history(cx);
        if let Settings::Balance(c)=&mut v.layers.descriptor_mut(copy).unwrap() { c.band=crate::processing::signal_descriptors::BalanceBand::Treble; }
        v.queue_live_update(copy,true,cx).unwrap(); v.record_history(cx);
        v.undo_cue(&UndoCue,w,cx);
        assert!(matches!(v.layers.descriptor(copy).unwrap(),Settings::Balance(c) if c.band==crate::processing::signal_descriptors::BalanceBand::Bass));
        v.redo_cue(&RedoCue,w,cx);
        assert!(matches!(v.layers.descriptor(copy).unwrap(),Settings::Balance(c) if c.band==crate::processing::signal_descriptors::BalanceBand::Treble));
    }));
    cx.run_until_parked();
}

#[gpui_kit::test]
fn density_subtree_copy_rebinds_event_series_and_refreshes_deep_descendants(
    cx: &mut TestAppContext,
) {
    let (view, cx, _) = setup(cx);
    let id = density_fixture(&view, cx);
    let copy = cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            v.add_child_layer(LayerKind::Changes, id, w, cx).unwrap();
            v.duplicate_layer(LayerId::OnsetStrength, w, cx).unwrap()
        })
    });
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        let ids = v.layers.subtree_ids(copy);
        let density = *ids
            .iter()
            .find(|id| id.kind() == LayerKind::Density)
            .unwrap();
        let event_parent = v.layers.binding(density).unwrap().parent.unwrap();
        assert_ne!(event_parent, LayerId::Events);
        let output = v
            .layers
            .descriptors_result(&density)
            .unwrap()
            .output
            .as_ref()
            .unwrap();
        assert!(v.input_queries().descriptor_current(density, output));
        let Basis::Density(s) = &output.basis else {
            panic!()
        };
        assert_eq!(s.input.parent, event_parent);
        assert_eq!(s.parent.root_curve().0.parent, copy);
        let child = *ids
            .iter()
            .find(|id| id.kind() == LayerKind::Changes)
            .unwrap();
        let output = v
            .layers
            .events_result(&child)
            .unwrap()
            .output
            .as_ref()
            .unwrap();
        assert!(v.input_queries().event_output_is_current(child, output));
        let crate::processing::inputs::curves::CurveProducerSettings::Descriptor {
            settings, ..
        } = output.root_curve().0.producer
        else {
            panic!()
        };
        assert!(!output.events.times().is_empty());
        for (i, kind) in output.events.kinds().iter().enumerate() {
            assert_eq!(
                v.layers.event_name_at(child, i),
                settings.change_name(*kind)
            );
        }
    });
}

#[gpui_kit::test]
fn density_regions_reject_direct_transitive_and_reparent_dependency_cycles(
    cx: &mut TestAppContext,
) {
    let (view, cx, _) = setup(cx);
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            let mut branches = Vec::new();
            for _ in 0..2 {
                let filter = v
                    .add_child_layer(LayerKind::RegionFilter, LayerId::Events, w, cx)
                    .unwrap();
                let density = v
                    .add_child_layer(LayerKind::Density, filter, w, cx)
                    .unwrap();
                let regions = v
                    .add_child_layer(LayerKind::Regions, density, w, cx)
                    .unwrap();
                branches.push((filter, density, regions));
            }
            let (a, _, ra) = branches[0];
            let (b, db, rb) = branches[1];
            // Fail cleanly on the old guard before exercising its stack-overflow path.
            assert!(!v.region_source_allowed(a, ra));
            v.set_region_filter_source(a, Some(ra), cx);
            assert_eq!(v.layers.detector(a).unwrap().region_source, None);
            assert!(v.region_source_allowed(a, rb));
            v.set_region_filter_source(a, Some(rb), cx);
            assert_eq!(v.layers.detector(a).unwrap().region_source, Some(rb));
            assert!(!v.region_source_allowed(b, ra));
            v.set_region_filter_source(b, Some(ra), cx);
            assert_eq!(v.layers.detector(b).unwrap().region_source, None);
            assert!(
                v.validate_layer_move(
                    db,
                    crate::layers::Placement {
                        parent: Some(a),
                        before: None
                    }
                )
                .is_err()
            );
            assert_eq!(v.layers.binding(db).unwrap().parent, Some(b));
        })
    });
}

#[gpui_kit::test]
fn density_snapshots_share_frozen_series_metadata(cx: &mut TestAppContext) {
    use crate::processing::inputs::curves::CurveProducerSettings;
    let (view, cx, _) = setup(cx);
    let density = density_fixture(&view, cx);
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            let child = v
                .add_child_layer(LayerKind::Events, density, w, cx)
                .unwrap();
            let binding = v.layers.binding(child).unwrap();
            let first = v.curve_snapshot(binding).unwrap();
            let second = v.curve_snapshot(binding).unwrap();
            let (
                CurveProducerSettings::Descriptor {
                    events: Some(a), ..
                },
                CurveProducerSettings::Descriptor {
                    events: Some(b), ..
                },
            ) = (&first.input.producer, &second.input.producer)
            else {
                panic!("density provenance")
            };
            assert!(
                std::ptr::eq(&**a, &**b),
                "rebuilt density ancestry during snapshot lookup"
            );
            assert_eq!(
                serde_json::to_value(a).unwrap(),
                serde_json::to_value(b).unwrap()
            );
        })
    });
}

#[gpui_kit::test]
fn descriptor_curve_stays_visible_during_its_own_pending_and_cancelled_updates(
    cx: &mut TestAppContext,
) {
    let (view, cx, _) = setup(cx);
    let id = density_fixture(&view, cx);
    let gate = Arc::new(Gate::default());
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            v.select_layer(id, w, cx);
            v.show_added_layer(id);
            v.jobs.gate = Some(Box::pin(Wait(gate.clone())));
            v.set_numeric_value(id, "ceiling", 4.0, cx);
            v.queue_live_update(id, true, cx).unwrap();
        })
    });
    for pending in [true, false] {
        cx.update(|w, cx| {
            view.update(cx, |v, cx| {
                if !pending {
                    v.jobs.get_mut(&id).unwrap().cancel();
                }
                v.perf.borrow_mut().lane_geometry_visits.clear();
                cx.notify();
            });
            w.render_frame(cx);
        });
        view.read_with(cx, |v, _| {
            assert!(
                v.perf
                    .borrow()
                    .lane_geometry_visits
                    .get(&id)
                    .is_some_and(|n| *n > 0),
                "retained descriptor curve disappeared"
            )
        });
    }
    gate.release();
    cx.run_until_parked();
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            v.invalidate_branch(LayerId::OnsetStrength, true, cx);
            v.perf.borrow_mut().lane_geometry_visits.clear();
            cx.notify();
        });
        w.render_frame(cx);
    });
    view.read_with(cx, |v, _| {
        assert!(!v.perf.borrow().lane_geometry_visits.contains_key(&id))
    });
}
