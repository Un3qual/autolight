use crate::{
    layers::{LayerId, LayerKind, Layers},
    processing::{
        energy_detection::methods::{Band, Method},
        event_detection::{DetectorSettings, RegionMode},
    },
    tests::support::{Gate, Wait, install_region_steps as publish, setup},
};
use gpui_kit::TestAppContext;
use std::{sync::Arc, time::Duration};

#[test]
fn regions_state_parent_compatibility_and_no_default_row() {
    let mut layers = Layers::default();
    assert!(
        !layers
            .records()
            .iter()
            .any(|l| l.id.kind() == LayerKind::Regions)
    );
    assert!(layers.add(LayerKind::Regions).is_err());
    for kind in LayerKind::ALL {
        assert_eq!(
            LayerKind::Regions.accepts_parent(Some(kind)),
            matches!(
                kind,
                LayerKind::Energy
                    | LayerKind::OnsetStrength
                    | LayerKind::Density
                    | LayerKind::FrequencyBalance
            )
        );
    }
}
#[gpui_kit::test]
fn regions_state_first_publication_multiple_modes_and_exact_input(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    let (above, below, curve) = cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            let above = v
                .add_child_layer(LayerKind::Regions, LayerId::Energy, w, cx)
                .unwrap();
            assert!(v.curve_input(above).is_err());
            let below = v
                .add_child_layer(LayerKind::Regions, LayerId::OnsetStrength, w, cx)
                .unwrap();
            let curve = publish(v);
            crate::tests::support::install_strength_scene(v, LayerId::OnsetStrength, curve.clone());
            v.reconcile_dependents(LayerId::Energy, cx);
            v.set_region_mode(below, RegionMode::Below, w, cx);
            (above, below, curve)
        })
    });
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        for id in [above, below] {
            let output = v
                .layers
                .events_result(&id)
                .unwrap()
                .output
                .as_ref()
                .unwrap();
            assert!(Arc::ptr_eq(output.root_curve().1, &curve));
            assert_eq!(output.root_curve().0.clone().parent_run, 1);
            assert_eq!(
                output.root_curve().0.clone().binding,
                v.layers.binding(id).unwrap()
            );
        }
        assert_eq!(
            v.layers
                .events_result(&above)
                .unwrap()
                .output
                .as_ref()
                .unwrap()
                .events
                .times(),
            vec![2.0, 9.0]
        );
        assert_eq!(
            v.layers
                .events_result(&below)
                .unwrap()
                .output
                .as_ref()
                .unwrap()
                .events
                .times(),
            vec![0.0, 5.0, 12.0]
        );
        assert_eq!(v.layers.energy_result(&LayerId::Energy).unwrap().run, 1);
    });
    view.update(cx, |v, cx| {
        assert!(
            v.request_curve_events(above, DetectorSettings::default(), cx)
                .is_err()
        )
    });
}

fn pending_copy(cx: &mut TestAppContext, parent: bool, flush: bool) {
    let (view, cx, _) = setup(cx);
    let id = cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            publish(v);
            v.add_child_layer(LayerKind::Regions, LayerId::Energy, w, cx)
                .unwrap()
        })
    });
    cx.run_until_parked();
    let gate = Arc::new(Gate::default());
    let copy_gate = Arc::new(Gate::default());
    let (copy_root, copy, desired) = cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            let root = if parent { LayerId::Energy } else { id };
            if parent {
                v.layers.energy_mut(root).unwrap().method = Method::Envelope;
            } else {
                v.set_numeric_value(id, "entry", 60.0, cx);
            }
            let desired = v.detector_settings(id).unwrap();
            if flush {
                v.jobs.gate = Some(Box::pin(Wait(gate.clone())));
            }
            v.queue_live_update(root, flush, cx).unwrap();
            v.jobs.gate = Some(Box::pin(Wait(copy_gate.clone())));
            let copy_root = v.duplicate_layer(root, w, cx).unwrap();
            let copy = v
                .layers
                .subtree_ids(copy_root)
                .into_iter()
                .find(|i| i.kind() == LayerKind::Regions)
                .unwrap();
            assert!(v.layer_processing(copy_root));
            assert!(
                v.editors
                    .numeric
                    .as_ref()
                    .is_some_and(|(owner, _)| *owner == v.layers.selected)
            );
            v.layers.event = Some(crate::annotations::events::EventSelection::single(
                copy,
                v.layers.events_result(&copy).unwrap().run,
                0,
            ));
            v.accept_event(w, cx);
            assert!(v.layers.active_cues().unwrap().items().is_empty());
            (copy_root, copy, desired)
        })
    });
    cx.run_until_parked();
    if flush {
        gate.release();
    } else {
        cx.executor().advance_clock(Duration::from_millis(90));
    }
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        assert!(
            v.layer_processing(copy_root),
            "original completion must not publish its copy"
        )
    });
    copy_gate.release();
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        let out = v
            .layers
            .events_result(&copy)
            .unwrap()
            .output
            .as_ref()
            .unwrap();
        assert_eq!(out.settings, desired);
        assert!(!v.input_stale(copy));
        let energy = if parent { copy_root } else { LayerId::Energy };
        assert!(Arc::ptr_eq(
            out.root_curve().1,
            &v.layers
                .energy_result(&energy)
                .unwrap()
                .output
                .as_ref()
                .unwrap()
                .curve
        ));
        if parent {
            assert_eq!(
                v.layers
                    .energy_result(&energy)
                    .unwrap()
                    .output
                    .as_ref()
                    .unwrap()
                    .config()
                    .method,
                Method::Envelope
            );
        }
    });
}
#[gpui_kit::test]
fn regions_state_pending_copies_are_independent(cx: &mut TestAppContext) {
    pending_copy(cx, false, false);
}
#[gpui_kit::test]
fn regions_state_running_child_copies_are_independent(cx: &mut TestAppContext) {
    pending_copy(cx, false, true);
}
#[gpui_kit::test]
fn regions_state_queued_parent_copies_are_independent(cx: &mut TestAppContext) {
    pending_copy(cx, true, false);
}
#[gpui_kit::test]
fn regions_state_running_parent_copies_are_independent(cx: &mut TestAppContext) {
    pending_copy(cx, true, true);
}

#[gpui_kit::test]
fn regions_state_invalid_parent_grid_removal_and_import(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    let id = cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            publish(v);
            v.add_child_layer(LayerKind::Regions, LayerId::Energy, w, cx)
                .unwrap()
        })
    });
    cx.run_until_parked();
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            v.layers.energy_mut(LayerId::Energy).unwrap().method = Method::Multiband;
            v.layers.energy_mut(LayerId::Energy).unwrap().band = Band::Weighted;
            v.layers.energy_mut(LayerId::Energy).unwrap().band_weights = [0.0; 3];
            assert!(v.queue_live_update(LayerId::Energy, true, cx).is_err());
            assert!(v.layers.events_result(&id).unwrap().output.is_none());
            assert!(v.curve_input(id).is_err());
            crate::tests::support::install_grid_energy(v);
            v.grid.bpm += 10.0;
            assert!(v.curve_input(id).is_err());
            v.remove_layer(LayerId::Energy, w, cx);
            assert!(v.layers.events_result(&id).is_none());
            assert!(!v.layers.records().iter().any(|l| l.id == id));
        })
    });
}

#[gpui_kit::test]
fn regions_state_import_rejects_late_completion(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    let id = cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            publish(v);
            v.add_child_layer(LayerKind::Regions, LayerId::Energy, w, cx)
                .unwrap()
        })
    });
    cx.run_until_parked();
    let gate = Arc::new(Gate::default());
    let (source, token) = view.update(cx, |v, cx| {
        let source = v.sources.original_source().cloned().unwrap();
        v.jobs.gate = Some(Box::pin(Wait(gate.clone())));
        v.request_curve_events(id, DetectorSettings::Regions(Default::default()), cx)
            .unwrap();
        let token = v.jobs.get(&id).unwrap().token().cloned().unwrap();
        v.import_path(source.audio_path().to_path_buf(), cx);
        (source, token)
    });
    cx.run_until_parked();
    gate.release();
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        assert!(token.load(std::sync::atomic::Ordering::Relaxed));
        assert!(v.layers.events_result(&id).unwrap().output.is_none());
        assert_eq!(
            v.sources.original_source().unwrap().path,
            source.audio_path()
        );
    });
}
