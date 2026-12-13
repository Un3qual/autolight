use super::*;
use crate::{processing::queue::tests::prepare, tests::support::setup};
use autolight_analysis::signal_curve::SignalCurve as Strength;
use gpui_kit::TestAppContext;

#[gpui_kit::test]
fn queued_admission_resolves_audio_once(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    prepare(&view, cx);
    view.read_with(cx, |v, _| {
        v.sources.take_resolve_count();
        let request = v.live_request(LayerId::Events).unwrap().unwrap();
        assert!(request.origin.is_some());
        assert_eq!(v.sources.take_resolve_count(), 1);
    });
}

#[gpui_kit::test]
#[ignore = "paired release processing admission probe"]
fn queued_admission_timing(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    prepare(&view, cx);
    view.read_with(cx, |v, _| {
        crate::tests::support::measure::measure("event-admission", 50_000, || {
            v.live_request(LayerId::Events).unwrap().unwrap()
        });
    });
}

#[gpui_kit::test]
fn queued_completion_checks_origin_once(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    prepare(&view, cx);
    cx.update(|_, cx| {
        view.update(cx, |v, cx| {
            v.perf.borrow_mut().completion_input_checks = 0;
            v.analyze_events_for(LayerId::Events, cx);
        });
    });
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        assert_eq!(v.layers.events_result(&LayerId::Events).unwrap().run, 2);
        assert_eq!(v.perf.borrow().completion_input_checks, 1);
    });
}

#[gpui_kit::test]
#[ignore = "paired release processing completion probe"]
fn queued_completion_timing(cx: &mut TestAppContext) {
    use crate::tests::support::measure::measure;
    let (view, cx, _) = setup(cx);
    prepare(&view, cx);
    let mut id = LayerId::Events;
    for label in ["flat", "nested"] {
        if label == "nested" {
            cx.update(|w, cx| {
                view.update(cx, |v, cx| v.set_grid(120.0, 0.0, w, cx).unwrap());
            });
            for _ in 0..16 {
                id = cx.update(|w, cx| {
                    view.update(cx, |v, cx| {
                        v.add_child_layer(LayerKind::BeatFilter, id, w, cx).unwrap()
                    })
                });
                cx.run_until_parked();
            }
        }
        let run_count = |cx: &mut gpui_kit::VisualTestContext| {
            view.read_with(cx, |v, _| v.layers.events_result(&id).unwrap().run)
        };
        let before = run_count(cx);
        measure(&format!("completion-{label}"), 100, || {
            cx.update(|_, cx| view.update(cx, |v, cx| v.analyze_events_for(id, cx)));
            cx.run_until_parked();
        });
        assert_eq!(run_count(cx) - before, 1001);
    }
}

#[gpui_kit::test]
#[ignore = "release-only preparation lookup timing probe"]
fn preparation_lookup_timing(cx: &mut TestAppContext) {
    use crate::tests::support::measure::measure;
    let (view, cx, _) = setup(cx);
    let curve = prepare(&view, cx);
    cx.update(|_, cx| view.update(cx, |v, cx| v.analyze_selected_events(cx)));
    cx.run_until_parked();
    let sibling = view.update(cx, |v, _| {
        v.layers
            .insert(
                LayerKind::Events,
                crate::layers::Placement {
                    parent: Some(LayerId::OnsetStrength),
                    before: None,
                },
            )
            .unwrap()
    });
    view.read_with(cx, |v, _cx| {
        let settings = v.layers.detector_settings(LayerId::Events).unwrap();
        let changed = Arc::new(Strength::new(vec![0.3; 2000], 0.05, 100.0).unwrap());
        for (label, id, curve) in [
            ("preparation-local", LayerId::Events, &curve),
            ("preparation-sibling", sibling, &curve),
            ("preparation-miss", sibling, &changed),
        ] {
            assert_eq!(
                v.curve_preparation(id, curve, settings).is_some(),
                label != "preparation-miss"
            );
            measure(label, 50_000, || v.curve_preparation(id, curve, settings));
        }
    });
}
