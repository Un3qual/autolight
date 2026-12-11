use crate::{layers::LayerId, processing::energy_detection::EnergyAnalysis, tests::support::setup};
use gpui_kit::{TestAppContext, px, test::TestWindowExt};
use std::sync::Arc;

#[gpui_kit::test]
fn energy_inspector_grows_to_contain_wrapped_warnings(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    cx.simulate_resize(gpui_kit::size(px(820.0), px(460.0)));
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            v.select_layer(LayerId::Energy, w, cx);
            v.numeric_controls_mut(LayerId::Energy).unwrap().error = Some("Short warning".into());
            cx.notify();
        });
        w.render_frame(cx);
    });
    let before = cx.update(|w, _| w.find("layer-inspector").bounds().size.height);
    view.update(cx, |v, cx| {
        v.numeric_controls_mut(LayerId::Energy).unwrap().error = Some(
            "A detailed warning explaining how to recover from an unavailable analysis input. "
                .repeat(25),
        );
        cx.notify();
    });
    cx.run_until_parked();
    cx.update(|w, cx| {
        w.render_frame(cx);
        let inspector = w.find("layer-inspector").bounds();
        let warning = w.find("energy-warning").bounds();
        assert!(inspector.size.height > before);
        assert!(warning.top() >= inspector.top());
        assert!(warning.bottom() <= inspector.bottom());
    });
}

#[gpui_kit::test]
fn original_energy_analyze_button_publishes_a_curve_without_adding_a_layer(
    cx: &mut TestAppContext,
) {
    let (view, cx, _) = setup(cx);
    let path = autolight_audio::test_support::fixture("tone.mp3");
    let source = autolight_audio::audio_import::load_audio(
        &path,
        &crate::processing::job_progress::JobProgress::default(),
    )
    .unwrap();
    view.update(cx, |v, cx| {
        v.sources.set_original(0, Arc::new(source));
        cx.notify();
    });
    cx.update(|window, cx| window.click("select-layer-energy", cx));
    cx.update(|window, cx| window.click("layer-analyze", cx));
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        assert!(v.jobs.get(&LayerId::Energy).unwrap().token().is_none());
        assert!(
            v.layers
                .energy_result(&LayerId::Energy)
                .unwrap()
                .output
                .is_some(),
            "Energy analysis did not publish a curve: {:?}",
            v.jobs.get(&LayerId::Energy).unwrap().message
        );
        assert_eq!(v.layers.energy_result(&LayerId::Energy).unwrap().run, 1);
        assert!(
            v.layers
                .events_result(&LayerId::Changes)
                .unwrap()
                .output
                .is_some()
        );
    });
}
#[gpui_kit::test]
fn grid_visibility_allows_beat_and_bar_energy_analysis_while_hidden(cx: &mut TestAppContext) {
    use crate::processing::energy_detection::methods::Aggregation;
    let (view, cx, _) = setup(cx);
    let path = autolight_audio::test_support::fixture("tone.mp3");
    let source = autolight_audio::audio_import::load_audio(
        &path,
        &crate::processing::job_progress::JobProgress::default(),
    )
    .unwrap();
    view.update(cx, |v, cx| {
        v.sources.set_original(0, Arc::new(source));
        cx.notify();
    });
    cx.update(|w, cx| w.click("select-layer-energy", cx));
    for (option, aggregation) in [
        ("energy-aggregation-1", Aggregation::Beat),
        ("energy-aggregation-2", Aggregation::Bar),
    ] {
        cx.update(|w, cx| w.click("energy-aggregation-button", cx));
        cx.update(|w, cx| w.click(option, cx));
        cx.update(|w, cx| w.click("layer-analyze", cx));
        cx.run_until_parked();
        view.read_with(cx, |v, _| {
            assert!(!v.grid_visible);

            let output = v
                .layers
                .energy_result(&LayerId::Energy)
                .unwrap()
                .output
                .as_ref()
                .unwrap_or_else(|| {
                    panic!(
                        "Hidden grid rejected analysis: {:?}",
                        v.jobs.get(&LayerId::Energy).unwrap().message
                    )
                });
            assert_eq!(output.energy().unwrap().config.aggregation, aggregation);
            assert_eq!(output.energy().unwrap().grid, Some(v.grid));
            assert!(
                v.numeric_controls_for(LayerId::Energy)
                    .unwrap()
                    .error
                    .is_none()
            );
            assert!(
                v.layers
                    .events_result(&LayerId::Changes)
                    .unwrap()
                    .output
                    .is_some()
            );
            assert!(!v.input_stale(LayerId::Changes));
        });
    }
}
#[gpui_kit::test]
fn energy_method_controls_rederive_cached_features_only_in_the_selected_instance(
    cx: &mut TestAppContext,
) {
    use crate::processing::energy_detection::methods;
    use crate::processing::energy_detection::methods::Aggregation;
    use crate::processing::energy_detection::methods::Config;
    use crate::processing::energy_detection::methods::Method;
    let (view, cx, _) = setup(cx);
    let path = autolight_audio::test_support::fixture("tone.mp3");
    let source = autolight_audio::audio_import::load_audio(
        &path,
        &crate::processing::job_progress::JobProgress::default(),
    )
    .unwrap();
    let features = Arc::new(
        methods::analyze(
            &source,
            &std::sync::atomic::AtomicBool::new(false),
            &crate::processing::job_progress::JobProgress::default(),
        )
        .unwrap(),
    );
    let second = cx.update(|window, cx| {
        view.update(cx, |v, cx| {
            v.sources.set_original(0, Arc::new(source));
            v.select_layer(LayerId::Energy, window, cx);
            let token = v.begin_job(LayerId::Energy).unwrap();
            let mut result = EnergyAnalysis::from_features(
                features.clone(),
                Config::default(),
                None,
                &std::sync::atomic::AtomicBool::new(false),
            )
            .unwrap();
            result.audio_input = Some(v.analysis_source(LayerId::Energy).unwrap().provenance());
            v.publish_result(LayerId::Energy, &token, Ok(result), |v, id| {
                v.energy_result_mut(&id)
            });
            v.duplicate_layer(LayerId::Energy, window, cx).unwrap()
        })
    });
    for (index, method) in Method::ALL.into_iter().enumerate() {
        cx.update(|window, cx| window.click("energy-method-button", cx));
        cx.update(|window, cx| window.click(format!("energy-method-{index}"), cx));
        cx.update(|_, cx| {
            view.update(cx, |v, cx| {
                let _ = v.queue_live_update(v.layers.selected, true, cx);
            })
        });
        cx.run_until_parked();
        view.read_with(cx, |v, _| {
            let own = v
                .layers
                .energy_result(&second)
                .unwrap()
                .output
                .as_ref()
                .unwrap();
            assert_eq!(own.energy().unwrap().config.method, method);
            assert!(Arc::ptr_eq(own.features().unwrap(), &features));
            assert_eq!(
                v.layers
                    .energy_result(&LayerId::Energy)
                    .unwrap()
                    .output
                    .as_ref()
                    .unwrap()
                    .energy()
                    .unwrap()
                    .config
                    .method,
                Method::Rms
            );
        });
    }
    // Bar aggregation uses the stored grid even while its lines are hidden.
    cx.update(|window, cx| {
        view.update(cx, |v, cx| {
            v.layers.energy_mut(second).unwrap().aggregation = Aggregation::Bar;
            assert!(!v.grid_visible);
            v.set_grid(120.0, 0.1, window, cx).unwrap();
            v.queue_live_update(v.layers.selected, true, cx).unwrap();
            assert!(v.numeric_controls_for(second).unwrap().error.is_none());
            assert_eq!(
                v.layers
                    .energy_result(&second)
                    .unwrap()
                    .output
                    .as_ref()
                    .unwrap()
                    .energy()
                    .unwrap()
                    .config
                    .aggregation,
                Aggregation::Time
            );
        })
    });
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        assert_eq!(
            v.layers
                .energy_result(&second)
                .unwrap()
                .output
                .as_ref()
                .unwrap()
                .energy()
                .unwrap()
                .config
                .aggregation,
            Aggregation::Bar
        )
    });
    cx.simulate_resize(gpui_kit::size(px(820.0), px(460.0)));
    cx.update(|window, _| {
        let bounds = window.find("layer-inspector").bounds();
        for id in [
            "energy-method-button",
            "energy-smoothing",
            "energy-aggregation-button",
            "energy-contrast",
        ] {
            let control = window.find(id).bounds();
            assert!(
                control.left() >= bounds.left()
                    && control.right() <= bounds.right()
                    && control.bottom() <= bounds.bottom(),
                "{id}: {control:?}"
            );
        }
    });
}

#[gpui_kit::test]
fn first_energy_scan_rejects_grid_replacement_before_reporting(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    let token = cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            crate::tests::support::import_tone(v);
            v.perf.borrow_mut().enabled = true;
            v.layers.energy_mut(LayerId::Energy).unwrap().aggregation =
                crate::processing::energy_detection::methods::Aggregation::Beat;
            v.select_layer(LayerId::Energy, w, cx);
            v.analyze_energy(w, cx);
            let token = v
                .jobs
                .get(&LayerId::Energy)
                .unwrap()
                .token()
                .cloned()
                .unwrap();
            v.set_grid(121.0, 0.0, w, cx).unwrap();
            token
        })
    });
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        assert!(token.load(std::sync::atomic::Ordering::Relaxed));
        assert!(v.jobs.get(&LayerId::Energy).unwrap().token().is_none());
        assert!(
            v.layers
                .energy_result(&LayerId::Energy)
                .unwrap()
                .output
                .is_none()
        );
    });
}
