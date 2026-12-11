use super::*;
use crate::{layers::LayerId, tests::support::setup};
use gpui_kit::test::TestWindowExt;

#[gpui_kit::test]
fn numeric_parameter_pointer_endpoints_stay_inside_analysis_ranges(
    cx: &mut gpui_kit::TestAppContext,
) {
    use gpui_kit::{Axis, point, px};
    let (view, cx, _) = setup(cx);
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            crate::tests::support::install_energy_steps(v);
            v.select_layer(LayerId::Energy, w, cx);
        });
    });
    for id in ["energy-smoothing", "energy-bin"] {
        for low in [true, false] {
            let slider = cx.update(|w, _| w.find(id).bounds());
            let end = point(
                if low {
                    slider.left() - px(50.0)
                } else {
                    slider.right() + px(50.0)
                },
                slider.center().y,
            );
            cx.update(|w, cx| {
                view.update(cx, |v, cx| {
                    let parameter = if id == "energy-smoothing" {
                        &v.numeric_controls_for(LayerId::Energy).unwrap()["smoothing"]
                    } else {
                        &v.numeric_controls_for(LayerId::Energy).unwrap()["bins"]
                    };
                    parameter.state.update(cx, |state, cx| {
                        state.update_value_by_position(Axis::Horizontal, end, false, w, cx);
                        state.handle_release(cx);
                    });
                });
            });
            cx.run_until_parked();
            view.read_with(cx, |v, cx| {
                let parameter = if id == "energy-smoothing" {
                    &v.numeric_controls_for(LayerId::Energy).unwrap()["smoothing"]
                } else {
                    &v.numeric_controls_for(LayerId::Energy).unwrap()["bins"]
                };
                let state = parameter.state.read(cx);
                assert_eq!(
                    parameter.value(cx),
                    if low {
                        state.min_value()
                    } else {
                        state.max_value()
                    }
                );
                assert!(v.layers.energy_config(LayerId::Energy).is_ok());
                assert!(
                    v.numeric_controls_for(LayerId::Energy)
                        .unwrap()
                        .error
                        .is_none()
                );
            });
        }
    }
}

#[gpui_kit::test]
fn numeric_parameter_double_click_commits_exact_value_and_updates_energy(
    cx: &mut gpui_kit::TestAppContext,
) {
    let (view, cx, _) = setup(cx);
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            crate::tests::support::install_energy_steps(v);
            v.select_layer(LayerId::Energy, w, cx);
        });
        w.double_click("energy-smoothing-value", cx);
    });
    cx.simulate_keystrokes("cmd-a");
    cx.simulate_input("0.375");
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    view.read_with(cx, |v, cx| {
        assert_eq!(
            v.numeric_controls_for(LayerId::Energy).unwrap()["smoothing"].value(cx),
            0.375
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
                .config
                .smoothing_seconds,
            0.375
        );
    });
    cx.update(|w, _| assert_eq!(w.find("energy-smoothing-value").label(), Some("0.375 s")));
}

#[gpui_kit::test]
fn numeric_parameter_manual_entry_rejects_invalid_values_and_escape_cancels(
    cx: &mut gpui_kit::TestAppContext,
) {
    let (view, cx, _) = setup(cx);
    cx.update(|w, cx| {
        w.activate_window();
        w.render_frame(cx);
        view.update(cx, |v, cx| {
            crate::tests::support::install_energy_steps(v);
            v.select_layer(LayerId::Energy, w, cx);
        });
        w.double_click("energy-smoothing-value", cx);
    });
    for text in ["NaN", "-1", "100", ""] {
        cx.simulate_keystrokes("cmd-a backspace");
        cx.simulate_input(text);
        cx.simulate_keystrokes("enter");
        view.read_with(cx, |v, cx| {
            assert_eq!(
                v.numeric_controls_for(LayerId::Energy).unwrap()["smoothing"].value(cx),
                1.0
            )
        });
    }
    cx.simulate_keystrokes("cmd-a");
    cx.simulate_input("0.5");
    cx.simulate_keystrokes("escape");
    view.read_with(cx, |v, cx| {
        assert_eq!(
            v.numeric_controls_for(LayerId::Energy).unwrap()["smoothing"].value(cx),
            1.0
        )
    });
    cx.update(|w, cx| w.double_click("energy-smoothing-value", cx));
    cx.simulate_keystrokes("cmd-a");
    cx.simulate_input("0.75");
    cx.update(|w, cx| w.click("select-layer-energy", cx));
    cx.run_until_parked();
    view.read_with(cx, |v, cx| {
        assert_eq!(
            v.numeric_controls_for(LayerId::Energy).unwrap()["smoothing"].value(cx),
            0.75
        )
    });
}
#[gpui_kit::test]
fn numeric_parameter_range_keeps_entity_and_clamps_finite_values(
    cx: &mut gpui_kit::TestAppContext,
) {
    cx.update(|cx| {
        let mut p = NumericParameter::new(10.0, -100.0, 100.0, 1.0, SliderScale::Linear, cx);
        let id = p.state.entity_id();
        p.reconfigure_range(-5.0, 5.0, cx);
        assert_eq!(p.state.entity_id(), id);
        assert_eq!(p.value(cx), 5.0);
        p.reconfigure_range(-500.0, 500.0, cx);
        assert_eq!(p.value(cx), 5.0);
        let time = NumericParameter::new(0.005, 0.005, 10.0, 0.005, SliderScale::Logarithmic, cx);
        assert_eq!(time.value(cx), 0.005);
    });
}
