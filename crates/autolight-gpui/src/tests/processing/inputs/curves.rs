use crate::{
    app::workspace::Workspace,
    layers::{InputBinding, LayerId},
    processing::{
        energy_detection::methods::{Aggregation, Config, Method},
        inputs::curves::CurveProducerSettings,
    },
    tests::support::{import_tone, install_energy_scene, setup},
};
use autolight_analysis::{beat_grid::BeatGrid, signal_curve::SignalCurve};
use gpui_kit::TestAppContext;
use std::sync::Arc;

fn child_binding(v: &Workspace, parent: LayerId) -> InputBinding {
    InputBinding {
        parent: Some(parent),
        revision: v.layers.binding(parent).unwrap().revision + 100,
    }
}

#[gpui_kit::test]
fn curve_input_strength_shares_curve_and_applied_version(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    let curve = Arc::new(SignalCurve::new(vec![0.0, 1.0, 0.0], 0.05, 0.15).unwrap());
    view.update(cx, |v, _| {
        import_tone(v);
        crate::tests::support::install_strength_scene(v, LayerId::OnsetStrength, curve.clone());
        let snapshot = v
            .curve_snapshot(v.layers.binding(LayerId::Events).unwrap())
            .unwrap();
        assert!(Arc::ptr_eq(&snapshot.curve, &curve));
        assert_eq!(snapshot.input.parent_run, 1);
        assert_eq!(
            snapshot.input.producer,
            CurveProducerSettings::OnsetStrength {
                processor: crate::document::layers::LayerKind::OnsetStrength
                    .processor()
                    .into(),
                version: "autolight-superflux-v1".into(),
            }
        );
        assert_eq!(
            snapshot.input.audio_input.binding,
            Some(snapshot.input.binding)
        );
        let encoded = serde_json::to_string(&snapshot.input).unwrap();
        let decoded = serde_json::from_str(&encoded).unwrap();
        assert_eq!(snapshot.input, decoded);
    });
}

#[gpui_kit::test]
fn curve_input_energy_captures_applied_config_and_grid(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    view.update(cx, |v, _| {
        import_tone(v);
        let config = Config {
            method: Method::Envelope,
            aggregation: Aggregation::Beat,
            ..Config::default()
        };
        let grid = BeatGrid {
            bpm: 120.0,
            first_beat: 0.01,
        };
        let curve = install_energy_scene(v, LayerId::Energy, config, Some(grid));
        let binding = child_binding(v, LayerId::Energy);
        v.grid_visible = true;
        v.grid = grid;
        v.layers.energy_mut(LayerId::Energy).unwrap().method = Method::Multiband;
        let snapshot = v.curve_snapshot(binding).unwrap();
        assert!(Arc::ptr_eq(&snapshot.curve, &curve));
        assert_eq!(
            snapshot.input.producer,
            CurveProducerSettings::Energy {
                config,
                grid: Some(grid)
            }
        );
        assert_eq!(
            v.layers
                .energy_result(&LayerId::Energy)
                .unwrap()
                .output
                .as_ref()
                .unwrap()
                .energy()
                .unwrap()
                .grid,
            Some(grid)
        );
        let copy_binding = InputBinding {
            revision: binding.revision + 1,
            ..binding
        };
        assert_ne!(
            v.curve_snapshot(copy_binding).unwrap().input,
            snapshot.input
        );
        v.grid.bpm = 150.0;
        assert!(v.curve_snapshot(binding).is_err());
        assert_eq!(
            snapshot.input.producer,
            CurveProducerSettings::Energy {
                config,
                grid: Some(grid)
            }
        );
        install_energy_scene(v, LayerId::Energy, Config::default(), Some(grid));
        let current = v.curve_snapshot(binding).unwrap();
        assert_ne!(current.input, snapshot.input);
        assert_eq!(
            current.input.producer,
            CurveProducerSettings::Energy {
                config: Config::default(),
                grid: None
            }
        );
    });
}

#[gpui_kit::test]
fn curve_input_queued_parent_update_is_unavailable_before_worker_start(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    view.update(cx, |v, cx| {
        import_tone(v);
        install_energy_scene(v, LayerId::Energy, Config::default(), None);
        let binding = child_binding(v, LayerId::Energy);
        v.curve_snapshot(binding).unwrap();
        assert!(v.jobs.get(&LayerId::Energy).unwrap().token().is_none());
        v.layers.energy_mut(LayerId::Energy).unwrap().method =
            crate::processing::energy_detection::methods::Method::Envelope;
        v.queue_live_update(LayerId::Energy, false, cx).unwrap();
        assert!(v.jobs.get(&LayerId::Energy).unwrap().token().is_none());
        assert!(v.live_running(LayerId::Energy));
        assert!(v.curve_snapshot(binding).is_err());
    });
    cx.run_until_parked();
}

#[gpui_kit::test]
fn curve_input_rejects_busy_missing_wrong_source_and_incompatible_parents(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            import_tone(v);
            let binding = v.layers.binding(LayerId::Events).unwrap();
            assert!(v.curve_snapshot(binding).is_err());
            for parent in [
                None,
                Some(LayerId::Audio),
                Some(LayerId::Events),
                Some(LayerId::Annotations),
            ] {
                assert!(
                    v.curve_snapshot(InputBinding {
                        parent,
                        revision: 0
                    })
                    .is_err()
                );
            }
            crate::tests::support::install_strength_scene(
                v,
                LayerId::OnsetStrength,
                Arc::new(SignalCurve::new(vec![0.0, 1.0, 0.0], 0.05, 0.15).unwrap()),
            );
            let old = v.curve_snapshot(binding).unwrap();
            let token = v.begin_job(LayerId::OnsetStrength).unwrap();
            assert!(v.curve_snapshot(binding).is_err());
            v.publish_result(
                LayerId::OnsetStrength,
                &token,
                Err("failed".into()),
                |v, id| v.onset_strength_result_mut(&id),
            );
            v.sources
                .set_original(1, v.sources.original_source().cloned().unwrap());
            assert!(
                !v.curve_snapshot(binding)
                    .is_ok_and(|s| s.input == old.input)
            );
            v.remove_layer(LayerId::OnsetStrength, w, cx);
            assert!(v.curve_snapshot(binding).is_err());
        })
    });
}

#[gpui_kit::test]
fn curve_input_duplicate_bindings_are_independent_and_share_parent_curve(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            import_tone(v);
            crate::tests::support::install_strength_scene(
                v,
                LayerId::OnsetStrength,
                Arc::new(SignalCurve::new(vec![0.0, 1.0, 0.0], 0.05, 0.15).unwrap()),
            );
            let original = v.curve_input(LayerId::Events).unwrap();
            let duplicate = v.duplicate_layer(LayerId::Events, w, cx).unwrap();
            let copy = v.curve_input(duplicate).unwrap();
            assert!(Arc::ptr_eq(&original.curve, &copy.curve));
            assert_ne!(duplicate, LayerId::Events);
            assert_eq!(original.input, copy.input);
            assert!(
                v.curve_input(duplicate)
                    .is_ok_and(|s| s.input == original.input)
            );
            let parent_copy = v.duplicate_layer(LayerId::OnsetStrength, w, cx).unwrap();
            let child = v.layers.subtree_ids(parent_copy)[1];
            let nested = v.curve_input(child).unwrap();
            assert!(Arc::ptr_eq(&original.curve, &nested.curve));
            assert_eq!(nested.input.parent, parent_copy);
            assert_eq!(
                nested.input.parent_binding,
                v.layers.binding(parent_copy).unwrap()
            );
            assert_ne!(
                nested.input.audio_input.binding,
                original.input.audio_input.binding
            );
            assert_eq!(nested.input.producer, original.input.producer);
        })
    });
}

#[gpui_kit::test]
fn curve_reuse_distinguishes_republication_of_the_same_curve(cx: &mut TestAppContext) {
    use crate::processing::event_detection::EventSource;

    let (view, cx, _) = setup(cx);
    view.update(cx, |v, _| {
        import_tone(v);
        let curve = Arc::new(SignalCurve::new(vec![0.0, 1.0, 0.0], 0.05, 0.15).unwrap());
        let capture = |v: &Workspace| {
            let snapshot = v.curve_input(LayerId::Events).unwrap();
            EventSource::Curve {
                input: snapshot.input,
                curve: snapshot.curve,
            }
        };
        crate::tests::support::install_strength_scene(v, LayerId::OnsetStrength, curve.clone());
        let before = capture(v);
        assert!(before.equivalent(&capture(v)));
        crate::tests::support::install_strength_scene(v, LayerId::OnsetStrength, curve);
        assert!(!before.equivalent(&capture(v)));
    });
}
