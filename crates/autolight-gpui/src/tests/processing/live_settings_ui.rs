use crate::{
    layers::LayerId,
    processing::{
        event_detection::AdaptivePeakSettings as Settings, onset_detection::dsp::Strength,
    },
    tests::support::{OnsetFixture as OnsetAnalysis, setup},
};
use gpui_kit::{Modifiers, MouseButton, TestAppContext, point, px, test::TestWindowExt};
use std::sync::Arc;

#[gpui_kit::test]
fn live_settings_continuous_drag_updates_before_release(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    let curve = Arc::new(Strength::new(vec![0.0; 2000], 0.05, 100.0).unwrap());
    let before = cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            v.sources
                .set_original(0, crate::tests::support::readable_source());
            crate::tests::support::install_event_scene(
                v,
                LayerId::Events,
                OnsetAnalysis {
                    events: vec![],
                    curve: curve.clone(),
                    settings: Settings::default(),
                },
            );
            v.select_layer(LayerId::Events, w, cx);
            (v.playback.desired().revision, v.viewport)
        })
    });
    let bounds = cx.update(|w, cx| {
        w.render_frame(cx);
        w.find("adaptive-peaks-sensitivity").bounds()
    });
    let position = |fraction| {
        point(
            bounds.left() + bounds.size.width * fraction,
            bounds.center().y,
        )
    };
    cx.simulate_mouse_down(position(0.05), MouseButton::Left, Modifiers::default());
    // Kit's first motion picks up the thumb; subsequent motions change its value.
    cx.simulate_mouse_move(position(0.2), MouseButton::Left, Modifiers::default());
    for fraction in [0.3, 0.4, 0.6, 0.7, 0.8, 0.9, 0.95, 0.85, 0.75] {
        cx.simulate_mouse_move(position(fraction), MouseButton::Left, Modifiers::default());
        cx.update(|w, cx| w.render_frame(cx));
        cx.run_until_parked();
        cx.executor()
            .advance_clock(std::time::Duration::from_millis(20));
        cx.run_until_parked();
        if fraction == 0.7 || fraction == 0.85 {
            view.read_with(cx, |v, cx| {
                let output = v
                    .layers
                    .events_result(&LayerId::Events)
                    .unwrap()
                    .output
                    .as_ref()
                    .unwrap();
                assert_eq!(
                    crate::tests::support::onset_settings(output.settings).sensitivity,
                    v.numeric_controls_for(LayerId::Events).unwrap()["sensitivity"].value(cx),
                    "continued pointer motion must publish before mouse-up"
                );
                assert!(Arc::ptr_eq(&curve, output.root_curve().1));
            });
        }
    }
    cx.simulate_mouse_up(position(0.75), MouseButton::Left, Modifiers::default());
    cx.run_until_parked();
    view.read_with(cx, |v, cx| {
        assert_eq!(
            crate::tests::support::onset_settings(
                v.layers
                    .events_result(&LayerId::Events)
                    .unwrap()
                    .output
                    .as_ref()
                    .unwrap()
                    .settings
            )
            .sensitivity,
            v.numeric_controls_for(LayerId::Events).unwrap()["sensitivity"].value(cx)
        );
        assert_eq!(v.playback.desired().revision, before.0);
        assert_eq!(v.viewport.start_seconds, before.1.start_seconds);
        assert_eq!(v.viewport.pixels_per_second, before.1.pixels_per_second);
    });
}

#[gpui_kit::test]
fn live_settings_latest_wins(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            v.sources
                .set_original(0, crate::tests::support::readable_source());
            let mut values = vec![0.0; 2000];
            values[25] = 1.0;
            values[35] = 0.2;
            let curve = Arc::new(Strength::new(values, 0.05, 100.0).unwrap());
            crate::tests::support::install_event_scene(
                v,
                LayerId::Events,
                OnsetAnalysis {
                    events: vec![1.25, 1.75],
                    curve,
                    settings: Settings::default(),
                },
            );
            v.select_layer(LayerId::Events, w, cx);
        })
    });
    let bounds = cx.update(|w, cx| {
        w.render_frame(cx);
        w.find("adaptive-peaks-sensitivity").bounds()
    });
    let from = point(bounds.left() + px(3.0), bounds.center().y);
    let to = point(bounds.left() + bounds.size.width * 0.9, bounds.center().y);
    cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::default());
    for fraction in [0.3, 0.6, 0.9] {
        cx.simulate_mouse_move(
            point(
                bounds.left() + bounds.size.width * fraction,
                bounds.center().y,
            ),
            MouseButton::Left,
            Modifiers::default(),
        );
        cx.update(|w, cx| w.render_frame(cx));
    }
    cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::default());
    cx.run_until_parked();
    view.read_with(cx, |v, cx| {
        assert!(
            crate::tests::support::onset_settings(
                v.layers
                    .events_result(&LayerId::Events)
                    .unwrap()
                    .output
                    .as_ref()
                    .unwrap()
                    .settings
            )
            .sensitivity
                >= 85.0,
            "slider={}, run={}, message={:?}, error={:?}, running={} bounds={:?}",
            v.numeric_controls_for(LayerId::Events).unwrap()["sensitivity"].value(cx),
            v.layers.events_result(&LayerId::Events).unwrap().run,
            v.jobs.get(&LayerId::Events).unwrap().message,
            v.numeric_controls_for(LayerId::Events).unwrap().error,
            v.jobs.get(&LayerId::Events).unwrap().token().is_some(),
            bounds
        )
    });
}

#[gpui_kit::test]
fn live_settings_accessibility_notifications_update_cached_output(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            v.sources
                .set_original(0, crate::tests::support::readable_source());
            let mut values = vec![0.0; 2000];
            values[25] = 1.0;
            crate::tests::support::install_event_scene(
                v,
                LayerId::Events,
                OnsetAnalysis {
                    events: vec![1.25],
                    curve: Arc::new(Strength::new(values, 0.05, 100.0).unwrap()),
                    settings: Settings::default(),
                },
            );
            v.select_layer(LayerId::Events, w, cx);
            // Kit's accessibility action changes the state and notifies without SliderEvent.
            v.numeric_controls_for(LayerId::Events).unwrap()["sensitivity"]
                .state
                .update(cx, |s, cx| s.set_value(90.0, w, cx));
        })
    });
    cx.run_until_parked();
    cx.executor()
        .advance_clock(std::time::Duration::from_millis(80));
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        assert_eq!(
            crate::tests::support::onset_settings(
                v.layers
                    .events_result(&LayerId::Events)
                    .unwrap()
                    .output
                    .as_ref()
                    .unwrap()
                    .settings
            )
            .sensitivity,
            90.0
        )
    });
}

#[gpui_kit::test]
fn live_settings_controls_fit(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    cx.simulate_resize(gpui_kit::size(px(820.0), px(460.0)));
    cx.update(|w, cx| {
        view.update(cx, |v, cx| v.select_layer(LayerId::Events, w, cx));
        w.render_frame(cx);
        assert!(w.try_find("apply-onsets").is_none());
    });
}

#[gpui_kit::test]
fn live_settings_every_algorithm_controls_fit_and_dormant_parameters_are_hidden(
    cx: &mut TestAppContext,
) {
    use crate::layers::LayerKind;
    use crate::processing::energy_detection::methods::Band;
    use crate::processing::energy_detection::methods::Method;
    use crate::processing::section_detection::dsp::Algorithm;
    let (view, cx, _) = setup(cx);
    cx.simulate_resize(gpui_kit::size(px(820.0), px(460.0)));
    for method in Method::ALL {
        cx.update(|w, cx| {
            view.update(cx, |v, cx| {
                v.select_layer(LayerId::Energy, w, cx);
                v.layers.energy_mut(LayerId::Energy).unwrap().method = method;
                v.layers.energy_mut(LayerId::Energy).unwrap().band = Band::Weighted;
                cx.notify();
            })
        });
        cx.update(|w, cx| {
            w.render_frame(cx);
            let inspector = w.find("layer-inspector").bounds();
            for id in ["energy-smoothing", "energy-bin"] {
                let b = w.find(id).bounds();
                assert!(
                    b.left() >= inspector.left()
                        && b.right() <= inspector.right()
                        && b.top() >= inspector.top()
                        && b.bottom() <= inspector.bottom(),
                    "{method:?}: {id} {b:?}"
                );
            }
            for (id, active) in [
                ("energy-attack", method == Method::Envelope),
                ("energy-release", method == Method::Envelope),
                ("energy-contrast", method == Method::StructuralNovelty),
                ("energy-low-weight", method == Method::Multiband),
                ("energy-mid-weight", method == Method::Multiband),
                ("energy-high-weight", method == Method::Multiband),
            ] {
                assert_eq!(w.try_find(id).is_some(), active, "{method:?}: {id}");
                if active {
                    let b = w.find(id).bounds();
                    assert!(
                        b.right() <= inspector.right() && b.bottom() <= inspector.bottom(),
                        "{id} {b:?}"
                    );
                }
            }
            assert!(w.try_find("energy-sensitivity").is_none());
            assert!(w.try_find("apply-energy").is_none());
        });
    }
    for algorithm in Algorithm::ALL {
        cx.update(|w, cx| {
            view.update(cx, |v, cx| {
                v.select_layer(LayerId::Sections, w, cx);
                v.layers.sections_mut(LayerId::Sections).unwrap().algorithm = algorithm;
                cx.notify();
            })
        });
        cx.update(|w, cx| {
            w.render_frame(cx);
            let inspector = w.find("layer-inspector").bounds();
            for (id, active) in [
                (
                    "section-sensitivity",
                    matches!(algorithm, Algorithm::TimbreHarmony | Algorithm::Energy),
                ),
                (
                    "section-context",
                    matches!(algorithm, Algorithm::TimbreHarmony | Algorithm::Energy),
                ),
                ("section-minimum", algorithm != Algorithm::Sonara),
                ("section-groups", algorithm == Algorithm::Spectral),
            ] {
                assert_eq!(w.try_find(id).is_some(), active, "{algorithm:?}: {id}");
                if active {
                    let b = w.find(id).bounds();
                    assert!(
                        b.right() <= inspector.right() && b.bottom() <= inspector.bottom(),
                        "{id} {b:?}"
                    );
                }
            }
            assert!(w.try_find("apply-sections").is_none());
        });
    }
    cx.update(|w, cx| view.update(cx, |v, cx| v.select_layer(LayerId::Changes, w, cx)));
    cx.update(|w, cx| {
        w.render_frame(cx);
        for id in ["changes-sensitivity", "changes-window", "changes-spacing"] {
            assert!(w.find(id).bounds().bottom() <= w.find("layer-inspector").bounds().bottom());
        }
    });
    assert_eq!(
        view.read_with(cx, |v, _| v.layers.selected.kind()),
        LayerKind::Changes
    );
}
