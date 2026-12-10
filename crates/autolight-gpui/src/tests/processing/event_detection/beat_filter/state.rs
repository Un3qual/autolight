use crate::{
    layers::{LayerId, LayerKind},
    processing::event_detection::{
        BeatFilterSettings, BeatGroup, CrossingSettings, DetectorKind, DetectorSettings,
    },
    tests::support::{Gate, Wait, import_tone, setup},
};
use autolight_analysis::signal_curve::SignalCurve;
use gpui_kit::TestAppContext;
use std::sync::Arc;

fn publish(v: &mut crate::app::workspace::Workspace) {
    import_tone(v);
    v.grid_visible = true;
    v.grid.bpm = 120.0;
    v.grid.first_beat = 0.0;
    crate::tests::support::install_strength_scene(
        v,
        LayerId::OnsetStrength,
        Arc::new(SignalCurve::new(vec![0.0, 0.8, 0.0, 0.6, 0.0], 0.25, 1.25).unwrap()),
    );
}
#[test]
fn beat_filter_state_parent_matrix() {
    assert!(!LayerKind::BeatFilter.accepts_parent(None));
    for kind in LayerKind::ALL {
        assert_eq!(
            LayerKind::BeatFilter.accepts_parent(Some(kind)),
            matches!(
                kind,
                LayerKind::Events | LayerKind::BeatFilter | LayerKind::RegionFilter
            )
        );
    }
}
#[gpui_kit::test]
fn beat_filter_state_first_publication_and_nested_source(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    let (parent, child, nested) = cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            publish(v);
            let parent = v
                .add_child_layer(LayerKind::Events, LayerId::OnsetStrength, w, cx)
                .unwrap();
            let child = v
                .add_child_layer(LayerKind::BeatFilter, parent, w, cx)
                .unwrap();
            let nested = v
                .add_child_layer(LayerKind::BeatFilter, child, w, cx)
                .unwrap();
            assert!(v.event_snapshot(v.layers.binding(child).unwrap()).is_err());
            (parent, child, nested)
        })
    });
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        let output = v
            .layers
            .events_result(&child)
            .unwrap()
            .output
            .as_ref()
            .unwrap();
        let crate::processing::event_detection::EventSource::Events { snapshot, grid } =
            &output.source
        else {
            panic!()
        };
        assert!(Arc::ptr_eq(
            &snapshot.parent,
            v.layers
                .events_result(&parent)
                .unwrap()
                .output
                .as_ref()
                .unwrap()
        ));
        assert_eq!(*grid, v.grid);
        assert_eq!(snapshot.input.binding, v.layers.binding(child).unwrap());
        assert_eq!(output.events.times(), vec![0.25, 0.75]);
        assert_eq!(output.parent_indices, vec![0, 1]);
        let mut missing_ancestry = (**output).clone();
        missing_ancestry.parent_indices.clear();
        assert!(missing_ancestry.filter_provenance(child, 0).is_none());
        assert_eq!(
            v.layers
                .events_result(&nested)
                .unwrap()
                .output
                .as_ref()
                .unwrap()
                .events
                .times(),
            output.events.times()
        );
        assert_eq!(v.layers.events_result(&parent).unwrap().run, 1);
        assert!(!v.input_stale(nested));
    });
}
#[gpui_kit::test]
fn beat_filter_state_pending_copies_are_independent(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    let gate = Arc::new(Gate::default());
    let (parent, child) = cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            publish(v);
            let parent = v
                .add_child_layer(LayerKind::Events, LayerId::OnsetStrength, w, cx)
                .unwrap();
            (
                parent,
                v.add_child_layer(LayerKind::BeatFilter, parent, w, cx)
                    .unwrap(),
            )
        })
    });
    cx.run_until_parked();
    let (copy, copy_child) = cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            v.jobs.gate = Some(Box::pin(Wait(gate.clone())));
            v.layers.detector_mut(child).unwrap().beat_group = BeatGroup::Bar;
            v.request_event_filter(
                child,
                BeatFilterSettings {
                    group: BeatGroup::Bar,
                    ..Default::default()
                },
                cx,
            )
            .unwrap();
            let copy = v.duplicate_layer(parent, w, cx).unwrap();
            let copy_child = v.layers.subtree_ids(copy)[1];
            (copy, copy_child)
        })
    });
    cx.run_until_parked();
    gate.release();
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        let o = v
            .layers
            .events_result(&copy_child)
            .unwrap()
            .output
            .as_ref()
            .unwrap();
        let crate::processing::event_detection::EventSource::Events { snapshot, .. } = &o.source
        else {
            panic!()
        };
        assert_eq!(snapshot.input.parent, copy);
        assert_eq!(
            o.settings,
            DetectorSettings::BeatFilter(BeatFilterSettings {
                group: BeatGroup::Bar,
                ..Default::default()
            })
        );
        assert_eq!(o.events.times(), vec![0.25]);
        assert!(!v.input_stale(copy_child));
    });
}
#[gpui_kit::test]
fn beat_filter_state_mode_switch_rebuilds_chain_and_rejects_pending_output(
    cx: &mut TestAppContext,
) {
    let (view, cx, _) = setup(cx);
    let (parent, child, nested) = cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            publish(v);
            let parent = v
                .add_child_layer(LayerKind::Events, LayerId::OnsetStrength, w, cx)
                .unwrap();
            let child = v
                .add_child_layer(LayerKind::BeatFilter, parent, w, cx)
                .unwrap();
            (
                parent,
                child,
                v.add_child_layer(LayerKind::BeatFilter, child, w, cx)
                    .unwrap(),
            )
        })
    });
    cx.run_until_parked();
    let gate = Arc::new(Gate::default());
    view.update(cx, |v, cx| {
        v.jobs.gate = Some(Box::pin(Wait(gate.clone())));
        v.request_event_filter(nested, Default::default(), cx)
            .unwrap();
        v.set_event_detector(parent, DetectorKind::Crossings, cx);
        assert!(v.event_snapshot(v.layers.binding(child).unwrap()).is_err());
        assert!(v.layers.events_result(&nested).unwrap().output.is_none());
        assert!(v.event_selection().is_none());
    });
    gate.release();
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        for id in [child, nested] {
            let output = v
                .layers
                .events_result(&id)
                .unwrap()
                .output
                .as_ref()
                .unwrap();
            assert_eq!(output.events.times(), vec![0.15625, 0.7083333]);
            assert_eq!(
                output.root_curve().2,
                DetectorSettings::Crossings(CrossingSettings {
                    spacing_ms: 80.0,
                    ..Default::default()
                })
            );
            assert!(!v.input_stale(id));
        }
    });
    view.update(cx, |v, cx| {
        v.set_event_detector(parent, DetectorKind::Peaks, cx)
    });
    cx.run_until_parked();
    view.read_with(cx, |v, _| assert!(!v.input_stale(nested)));
}
#[gpui_kit::test]
fn beat_filter_state_cancel_restores_only_current_inputs(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    let (parent, child) = cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            publish(v);
            let parent = v
                .add_child_layer(LayerKind::Events, LayerId::OnsetStrength, w, cx)
                .unwrap();
            (
                parent,
                v.add_child_layer(LayerKind::BeatFilter, parent, w, cx)
                    .unwrap(),
            )
        })
    });
    cx.run_until_parked();
    let run = view.read_with(cx, |v, _| v.layers.events_result(&child).unwrap().run);
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            v.snap_enabled = !v.snap_enabled;
            assert_eq!(v.layers.events_result(&child).unwrap().run, run);
            v.toggle_grid(w, cx);
            assert!(v.layers.events_result(&child).unwrap().output.is_some());
            assert!(v.event_snapshot(v.layers.binding(child).unwrap()).is_ok());
            assert_eq!(v.layers.events_result(&child).unwrap().run, run);
            v.toggle_grid(w, cx);
        })
    });
    cx.run_until_parked();
    view.read_with(cx, |v, _| assert!(!v.input_stale(child)));
    let gate = Arc::new(Gate::default());
    view.update(cx, |v, cx| {
        v.jobs.gate = Some(Box::pin(Wait(gate.clone())));
        let settings = v.detector_settings(parent).unwrap();
        v.request_curve_events(parent, settings, cx).unwrap();
        assert!(v.layers.events_result(&child).unwrap().output.is_none());
        v.cancel_curve_events(parent, cx);
    });
    gate.release();
    cx.run_until_parked();
    view.read_with(cx, |v, _| assert!(!v.input_stale(child)));
}

#[gpui_kit::test]
fn beat_filter_state_nested_audio_removal_and_reparent(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    let (_dir, source) = crate::tests::support::pcm_fixture(1, 48001);
    let (_, harmonic) = crate::tests::support::pair(&view, cx, Arc::new(source));
    let (parent, child) = cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            v.grid_visible = true;
            let strength = v
                .add_child_layer(LayerKind::OnsetStrength, harmonic, w, cx)
                .unwrap();
            crate::tests::support::install_strength_scene(
                v,
                strength,
                Arc::new(SignalCurve::new(vec![0.0, 0.8, 0.0], 0.2, 0.6).unwrap()),
            );
            let parent = v
                .add_child_layer(LayerKind::Events, strength, w, cx)
                .unwrap();
            (
                parent,
                v.add_child_layer(LayerKind::BeatFilter, parent, w, cx)
                    .unwrap(),
            )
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
            assert_eq!(
                output.audio_input().key,
                v.audio_source(harmonic).unwrap().key
            );
            assert_eq!(output.audio_input().binding, v.layers.binding(child));
            assert_eq!(output.audio_input().lineage.len(), 3);
            let other = v.duplicate_layer(parent, w, cx).unwrap();
            assert!(
                v.reparent_layer(
                    child,
                    crate::layers::Placement {
                        parent: Some(other),
                        before: None
                    },
                    cx
                )
                .is_err()
            );
            v.remove_layer(parent, w, cx);
            assert!(v.layers.events_result(&child).is_none());
        })
    });
}
#[gpui_kit::test]
fn beat_filter_state_energy_cancel_and_grid_restore(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    let child = cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            import_tone(v);
            v.grid_visible = true;
            crate::tests::support::install_energy_scene(
                v,
                LayerId::Energy,
                Default::default(),
                None,
            );
            let parent = v
                .add_child_layer(LayerKind::Events, LayerId::Energy, w, cx)
                .unwrap();
            v.add_child_layer(LayerKind::BeatFilter, parent, w, cx)
                .unwrap()
        })
    });
    cx.run_until_parked();
    let gate = Arc::new(Gate::default());
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            let original = v.grid;
            v.set_grid(130.0, 0.01, w, cx).unwrap();
            v.grid_drag = Some(crate::timeline::grid::edit::GridDrag::new(
                original, 4, 0.0, false,
            ));
            v.cancel_grid_drag(cx);
            v.select_layer(LayerId::Energy, w, cx);
            v.jobs.gate = Some(Box::pin(Wait(gate.clone())));
            v.set_numeric_value(LayerId::Energy, "smoothing", 2.0, cx);
            v.queue_live_update(LayerId::Energy, true, cx).unwrap();
            v.cancel_energy(LayerId::Energy, cx);
            assert!(
                v.curve_input(v.layers.binding(child).unwrap().parent.unwrap())
                    .is_err()
            );
            assert!(v.layers.events_result(&child).unwrap().output.is_none());
            assert!(
                v.layers
                    .energy_result(&LayerId::Energy)
                    .unwrap()
                    .output
                    .is_some(),
                "keep cached features for recovery"
            );
        })
    });
    gate.release();
    cx.run_until_parked();
    view.read_with(cx, |v, _| assert!(v.input_stale(child)));
    view.update(cx, |v, cx| {
        v.queue_live_update(LayerId::Energy, true, cx).unwrap();
    });
    cx.run_until_parked();
    view.read_with(cx, |v, _| assert!(!v.input_stale(child)));
}
#[gpui_kit::test]
fn beat_filter_state_cancel_rejects_changed_grid(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    let child = cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            publish(v);
            let p = v
                .add_child_layer(LayerKind::Events, LayerId::OnsetStrength, w, cx)
                .unwrap();
            v.add_child_layer(LayerKind::BeatFilter, p, w, cx).unwrap()
        })
    });
    cx.run_until_parked();
    let gate = Arc::new(Gate::default());
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            v.jobs.gate = Some(Box::pin(Wait(gate.clone())));
            v.set_grid(130.0, 0.01, w, cx).unwrap();
            v.cancel_curve_events(child, cx);
            assert!(v.layers.events_result(&child).unwrap().output.is_none());
        })
    });
    gate.release();
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        assert!(v.layers.events_result(&child).unwrap().output.is_none())
    });
}

#[gpui_kit::test]
fn beat_filter_state_cancelled_strength_rerun_recovers_chain(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    let (parent, child) = cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            publish(v);
            let parent = v
                .add_child_layer(LayerKind::Events, LayerId::OnsetStrength, w, cx)
                .unwrap();
            let child = v
                .add_child_layer(LayerKind::BeatFilter, parent, w, cx)
                .unwrap();
            (parent, child)
        })
    });
    cx.run_until_parked();
    let (curve, run, times) = view.read_with(cx, |v, _| {
        (
            v.layers
                .onset_strength_result(&LayerId::OnsetStrength)
                .unwrap()
                .output
                .as_ref()
                .unwrap()
                .curve
                .clone(),
            v.layers
                .onset_strength_result(&LayerId::OnsetStrength)
                .unwrap()
                .run,
            v.layers
                .events_result(&child)
                .unwrap()
                .output
                .as_ref()
                .unwrap()
                .events
                .times()
                .to_vec(),
        )
    });
    assert!(!times.is_empty());
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            v.select_layer(LayerId::OnsetStrength, w, cx);
            v.analyze_onsets(w, cx);
            assert!(
                v.jobs
                    .get(&LayerId::OnsetStrength)
                    .unwrap()
                    .token()
                    .is_some()
            );
            assert!(v.layers.events_result(&parent).unwrap().output.is_none());
            assert!(v.layers.events_result(&child).unwrap().output.is_none());
            v.cancel_onsets(w, cx);
        })
    });
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        assert_eq!(
            v.layers
                .onset_strength_result(&LayerId::OnsetStrength)
                .unwrap()
                .run,
            run
        );
        assert!(Arc::ptr_eq(
            &curve,
            &v.layers
                .onset_strength_result(&LayerId::OnsetStrength)
                .unwrap()
                .output
                .as_ref()
                .unwrap()
                .curve
        ));
        let output = v
            .layers
            .events_result(&child)
            .unwrap()
            .output
            .as_ref()
            .expect("valid retained strength must recover the filter chain");
        assert_eq!(output.events.times(), times);
        assert!(!v.input_stale(parent));
        assert!(!v.input_stale(child));
    });
}

#[gpui_kit::test]
fn beat_filter_state_cancelled_energy_debounce_recovers_chain(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    let (parent, child) = cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            import_tone(v);
            v.grid_visible = true;
            crate::tests::support::install_energy_scene(
                v,
                LayerId::Energy,
                Default::default(),
                None,
            );
            let parent = v
                .add_child_layer(LayerKind::Events, LayerId::Energy, w, cx)
                .unwrap();
            let child = v
                .add_child_layer(LayerKind::BeatFilter, parent, w, cx)
                .unwrap();
            (parent, child)
        })
    });
    cx.run_until_parked();
    let (curve, run, times) = view.read_with(cx, |v, _| {
        (
            v.layers
                .energy_result(&LayerId::Energy)
                .unwrap()
                .output
                .as_ref()
                .unwrap()
                .curve
                .clone(),
            v.layers.energy_result(&LayerId::Energy).unwrap().run,
            v.layers
                .events_result(&child)
                .unwrap()
                .output
                .as_ref()
                .unwrap()
                .events
                .times()
                .to_vec(),
        )
    });
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            v.select_layer(LayerId::Energy, w, cx);
            let smoothing = v
                .layers
                .energy_result(&LayerId::Energy)
                .unwrap()
                .output
                .as_ref()
                .unwrap()
                .config()
                .smoothing_seconds;
            v.set_numeric_value(LayerId::Energy, "smoothing", smoothing + 1.0, cx);
            v.queue_live_update(LayerId::Energy, false, cx).unwrap();
            v.set_numeric_value(LayerId::Energy, "smoothing", smoothing, cx);
            v.queue_live_update(LayerId::Energy, false, cx).unwrap();
            assert!(v.live_running(LayerId::Energy));
            assert!(
                v.jobs.get(&LayerId::Energy).unwrap().token().is_none(),
                "cancel before any worker starts"
            );
            assert!(v.layers.events_result(&parent).unwrap().output.is_none());
            assert!(v.layers.events_result(&child).unwrap().output.is_none());
            v.cancel_energy(LayerId::Energy, cx);
            assert!(!v.live_running(LayerId::Energy));
            assert!(
                v.curve_input(parent).is_ok(),
                "restored controls match the retained curve"
            );
        })
    });
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        assert_eq!(
            v.layers.energy_result(&LayerId::Energy).unwrap().run,
            run,
            "cancellation must not scan or rederive Energy"
        );
        assert!(Arc::ptr_eq(
            &curve,
            &v.layers
                .energy_result(&LayerId::Energy)
                .unwrap()
                .output
                .as_ref()
                .unwrap()
                .curve
        ));
        let output = v
            .layers
            .events_result(&child)
            .unwrap()
            .output
            .as_ref()
            .expect("valid queued-only cancellation must recover the filter chain");
        assert_eq!(output.events.times(), times);
        assert!(!v.input_stale(parent));
        assert!(!v.input_stale(child));
    });
}
