use crate::{
    layers::{LayerId, LayerKind, Placement},
    processing::{
        event_detection::AdaptivePeakSettings as Settings,
        onset_detection::{OnsetAnalysis as StrengthAnalysis, dsp::Strength},
    },
    tests::support::{install_event_scene, install_strength_scene, setup},
};
use gpui_kit::{TestAppContext, test::TestWindowExt};
use std::sync::Arc;

#[gpui_kit::test]
fn onset_parent_shared_curve(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    let mut values = vec![0.0; 2000];
    values[25] = 1.0;
    values[35] = 0.2;
    values[45] = 0.8;
    let curve = Arc::new(Strength::new(values, 0.05, 100.0).unwrap());
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            v.sources
                .set_original(0, crate::tests::support::readable_source());
            let input = v
                .analysis_source(LayerId::OnsetStrength)
                .unwrap()
                .provenance();

            let token = v.begin_job(LayerId::OnsetStrength).unwrap();
            v.publish_result(
                LayerId::OnsetStrength,
                &token,
                Ok(StrengthAnalysis::strength(Some(input), curve.clone())),
                |v, id| v.onset_strength_result_mut(&id),
            );
            v.select_layer(LayerId::Events, w, cx);
            v.analyze_selected_events(cx);
        })
    });
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        assert!(
            v.layers
                .events_result(&LayerId::Events)
                .unwrap()
                .output
                .is_some(),
            "Expected parent-derived events: {:?}",
            v.jobs.get(&LayerId::Events).unwrap().message
        );
        let output = v
            .layers
            .events_result(&LayerId::Events)
            .unwrap()
            .output
            .as_ref()
            .unwrap();
        assert!(Arc::ptr_eq(&curve, output.root_curve().1));
        assert_eq!(output.events.times(), vec![1.25, 1.75, 2.25]);
    });
}

#[gpui_kit::test]
fn onset_parent_strength_hides_event_settings(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    cx.update(|w, cx| view.update(cx, |v, cx| v.select_layer(LayerId::OnsetStrength, w, cx)));
    cx.update(|w, cx| {
        w.render_frame(cx);
        assert!(w.try_find("adaptive-peaks-sensitivity").is_none());
        assert!(w.try_find("adaptive-peaks-spacing").is_none());
    });
}

type OnsetAnalysis = crate::tests::support::OnsetFixture;

#[gpui_kit::test]
fn onset_parent_replacement(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    view.update(cx, |v, _| {
        v.sources
            .set_original(0, crate::tests::support::readable_source());
    });
    let mut values = vec![0.0; 2000];
    values[25] = 1.0;
    values[35] = 0.2;
    values[45] = 0.8;
    let curve = Arc::new(Strength::new(values, 0.05, 100.0).unwrap());
    let (second, old) = cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            install_strength_scene(v, LayerId::OnsetStrength, curve.clone());
            let second = v
                .add_child_layer(LayerKind::Events, LayerId::OnsetStrength, w, cx)
                .unwrap();
            v.set_and_submit_events(
                LayerId::Events,
                crate::processing::event_detection::DetectorSettings::AdaptivePeaks(
                    Settings::default(),
                ),
                cx,
            )
            .unwrap();
            v.set_and_submit_events(
                second,
                crate::processing::event_detection::DetectorSettings::AdaptivePeaks(Settings {
                    sensitivity: 0.0,
                    spacing_ms: 80.0,
                }),
                cx,
            )
            .unwrap();
            (second, v.curve_input(LayerId::Events).unwrap().input)
        })
    });
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        assert_eq!(
            v.layers
                .events_result(&LayerId::Events)
                .unwrap()
                .output
                .as_ref()
                .unwrap()
                .events
                .times(),
            vec![1.25, 1.75, 2.25]
        );
        assert_eq!(
            v.layers
                .events_result(&second)
                .unwrap()
                .output
                .as_ref()
                .unwrap()
                .events
                .times(),
            vec![1.25, 2.25]
        );
    });
    view.update(cx, |v, cx| {
        v.set_and_submit_events(
            LayerId::Events,
            crate::processing::event_detection::DetectorSettings::AdaptivePeaks(Settings::default()),
            cx,
        )
        .unwrap();
        install_strength_scene(
            v,
            LayerId::OnsetStrength,
            Arc::new(Strength::new(vec![0.0, 0.0, 0.9, 0.0], 0.05, 100.0).unwrap()),
        );
        assert!(!v.curve_input(LayerId::Events).is_ok_and(|s| s.input == old));
        assert!(v.input_stale(LayerId::Events));
        v.reconcile_dependents(LayerId::OnsetStrength, cx);
    });
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        for id in [LayerId::Events, second] {
            let output = v
                .layers
                .events_result(&id)
                .unwrap()
                .output
                .as_ref()
                .unwrap();
            assert_eq!(output.events.times(), vec![0.1]);
            assert!(!v.input_stale(id));
            assert_eq!(output.root_curve().0.clone().parent_run, 2);
        }
    });
}

#[gpui_kit::test]
fn onset_parent_lifecycle(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            let curve = Arc::new(Strength::new(vec![0.0, 1.0, 0.0], 0.05, 100.0).unwrap());
            install_event_scene(
                v,
                LayerId::Events,
                OnsetAnalysis {
                    curve,
                    events: vec![0.05],
                    settings: Settings::default(),
                },
            );
            let sibling = v.duplicate_layer(LayerId::Events, w, cx).unwrap();
            assert!(!v.input_stale(sibling));
            let binding = v.layers.binding(sibling);
            v.reparent_layer(
                sibling,
                Placement {
                    parent: Some(LayerId::OnsetStrength),
                    before: Some(LayerId::Events),
                },
                cx,
            )
            .unwrap();
            assert_eq!(v.layers.binding(sibling), binding);
            let copy = v.duplicate_layer(LayerId::OnsetStrength, w, cx).unwrap();
            let copied_child = v.layers.subtree_ids(copy)[1];
            assert_eq!(
                v.layers
                    .events_result(&copied_child)
                    .unwrap()
                    .output
                    .as_ref()
                    .unwrap()
                    .root_curve()
                    .0
                    .clone()
                    .parent,
                copy
            );
            assert!(!v.input_stale(copied_child));
            assert!(
                v.reparent_layer(
                    LayerId::Events,
                    Placement {
                        parent: Some(copy),
                        before: None
                    },
                    cx
                )
                .is_err()
            );
            let token = v.begin_job(LayerId::OnsetStrength).unwrap();
            assert!(v.input_stale(LayerId::Events));
            let stale_copy = v.duplicate_layer(LayerId::OnsetStrength, w, cx).unwrap();
            assert!(
                v.input_stale(v.layers.subtree_ids(stale_copy)[1]),
                "duplicating a running parent must not revive its child"
            );
            v.jobs.get_mut(&LayerId::OnsetStrength).unwrap().cancel();
            v.publish_result(
                LayerId::OnsetStrength,
                &token,
                Err("cancelled".into()),
                |v, id| v.onset_strength_result_mut(&id),
            );
            assert!(!v.input_stale(LayerId::Events));
            let child_token = v.begin_job(LayerId::Events).unwrap();
            v.remove_layer(LayerId::OnsetStrength, w, cx);
            assert!(child_token.load(std::sync::atomic::Ordering::Relaxed));
            assert!(v.curve_input(LayerId::Events).is_err());
            assert!(v.layers.events_result(&LayerId::Events).is_none());
        })
    });
}

#[gpui_kit::test]
fn onset_parent_cues(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    view.update(cx, |v, _| {
        v.sources
            .set_original(0, crate::tests::support::readable_source());
    });
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            let curve = Arc::new(Strength::new(vec![0.0, 1.0, 0.0], 0.05, 100.0).unwrap());
            install_event_scene(
                v,
                LayerId::Events,
                OnsetAnalysis {
                    curve,
                    events: vec![0.05],
                    settings: Settings::default(),
                },
            );
            v.select_event_at(LayerId::Events, 0.05 * v.viewport.pixels_per_second, w, cx);
            v.accept_event(w, cx);
            assert_eq!(v.layers.active_cues().unwrap().items().len(), 1);
            let accepted = v.layers.active_cues().unwrap().items().to_vec();
            install_strength_scene(
                v,
                LayerId::OnsetStrength,
                Arc::new(Strength::new(vec![0.0, 0.0, 1.0], 0.05, 100.0).unwrap()),
            );
            v.reconcile_dependents(LayerId::OnsetStrength, cx);
            assert_eq!(v.layers.active_cues().unwrap().items(), accepted.as_slice());
        })
    });
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        assert_eq!(v.layers.active_cues().unwrap().items()[0].start_frame, 5)
    });
}
