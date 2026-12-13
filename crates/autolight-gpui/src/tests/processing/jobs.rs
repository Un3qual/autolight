use super::*;
#[test]
#[ignore = "frozen release processing-slot allocation probe"]
fn processing_slot_layout() {
    for id in [
        LayerId::Energy,
        LayerId::new(crate::layers::LayerKind::FrequencyFilter, 1),
    ] {
        crate::tests::support::measure::measure(
            &format!("processing-slot-{}", id.key()),
            1000,
            || Box::new(Job::new(id)),
        );
    }
}

#[gpui_kit::test]
fn applied_settings_follow_the_result_instead_of_newer_document_edits(
    cx: &mut gpui_kit::TestAppContext,
) {
    let (view, cx, _) = crate::tests::support::setup(cx);
    view.update(cx, |v, _| {
        crate::tests::support::install_energy_steps(v);
        let id = LayerId::Energy;
        let previous = v.layers.energy_result(&id).unwrap().output.clone().unwrap();
        let applied = v.input_queries().computation_recipe(id).unwrap();
        assert!(
            v.layers
                .record(id)
                .unwrap()
                .computation
                .data
                .matches_recipe(id, &applied)
        );
        let token = v.begin_job(id).unwrap();
        v.layers.energy_mut(id).unwrap().smoothing_seconds += 0.1;
        let newer = v.input_queries().computation_recipe(id).unwrap();
        assert!(
            v.publish_result(id, &token, Ok((*previous).clone()), |v, id| v
                .energy_result_mut(&id))
                == Outcome::Published
        );
        let node = &v.layers.record(id).unwrap().computation;
        assert!(node.data.matches_recipe(id, &applied));
        assert!(!node.data.matches_recipe(id, &newer));
        assert!(v.computation_current(id));
        v.capture_analysis_intent(id);
        assert!(!v.computation_current(id));
    });
}

#[gpui_kit::test]
fn removing_a_running_original_preserves_the_selected_copy_and_its_worker(
    cx: &mut gpui_kit::TestAppContext,
) {
    use crate::tests::support::{import_tone, setup};
    use std::sync::atomic::Ordering;
    let (view, cx, _) = setup(cx);
    cx.update(|window, cx| {
        view.update(cx, |v, cx| {
            import_tone(v);
            let id = LayerId::OnsetStrength;
            let input = v.analysis_source(id).unwrap();
            let first = v.begin_job(id).unwrap();
            let curve = Arc::new(
                autolight_analysis::signal_curve::SignalCurve::new(vec![0.0, 1.0], 0.5, 1.0)
                    .unwrap(),
            );
            let result = crate::processing::curves::CurveAnalysis::strength(
                Some(input.provenance()),
                curve.clone(),
            );
            let completion = v.check_completion(id, &input, &first).unwrap();
            assert_eq!(
                v.complete_analysis(completion, Ok(Output::Curve(result))),
                Outcome::Published
            );
            let original = v.begin_job(id).unwrap();
            let copy = v.duplicate_layer(id, window, cx).unwrap();
            assert_eq!(v.layers.selected, copy);
            assert!(v.job(copy).unwrap().token().is_none());
            let independent = v.begin_job(copy).unwrap();
            let copy_input = v.analysis_source(copy).unwrap();
            assert!(v.check_completion(copy, &copy_input, &original).is_none());
            v.remove_layer(id, window, cx);
            assert!(original.load(Ordering::Relaxed));
            assert!(v.check_completion(id, &input, &original).is_none());
            assert_eq!(v.layers.selected, copy);
            assert!(v.job(copy).unwrap().owns(&independent));
            assert!(!independent.load(Ordering::Relaxed));
            let retained = v.layers.curve_result(&copy).unwrap();
            assert!(Arc::ptr_eq(
                &retained.output.as_ref().unwrap().curve,
                &curve
            ));
            assert_eq!(retained.run, 1);
        });
    });
}
