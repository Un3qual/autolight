//! Notify-driven draws deliberately avoid TestWindowExt::render_frame's global refresh.
use crate::{
    layers::{LayerId, LayerKind},
    processing::eq::settings::BandKind,
    tests::support::{eq_settings, measure::measure, setup},
};
use gpui_kit::{TestAppContext, test::TestWindowExt};

#[gpui_kit::test]
#[ignore = "frozen release notify-driven redraw comparison"]
fn playback_redraw_comparison(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    for count in [0, 2, 8, 16] {
        let eq = cx.update(|w, cx| {
            view.update(cx, |v, cx| {
                let eq = v
                    .add_child_layer(LayerKind::FrequencyFilter, LayerId::Audio, w, cx)
                    .unwrap();
                let bands: Vec<_> = (0..count)
                    .map(|i| (BandKind::Bell, 50_000 * (i + 1) * (i + 1)))
                    .collect();
                *v.layers.eq_mut(eq).unwrap() = eq_settings(&bands);
                v.select_layer(eq, w, cx);
                v.reveal_layer = None;
                eq
            })
        });
        cx.run_until_parked();
        cx.update(|w, cx| {
            for _ in 0..8 {
                w.draw(cx).clear(cx);
            }
            eprintln!(
                "REDRAW_SCENE {count} {:?} {:?}",
                w.find("eq-plot").bounds(),
                w.find("layer-inspector").bounds()
            );
            measure(&format!("notify-eq-{count}"), 32, || {
                view.update(cx, |v, cx| {
                    v.preview_seconds += 0.016;
                    cx.notify();
                });
                w.draw(cx).clear(cx);
            });
            measure(&format!("refresh-eq-{count}"), 32, || w.render_frame(cx));
            measure(&format!("edit-eq-{count}"), 16, || {
                view.update(cx, |v, cx| {
                    if let Some(band) = v.layers.eq_mut(eq).unwrap().bands.first_mut() {
                        band.gain_millidb = if band.gain_millidb == 0 { 1000 } else { 0 };
                    }
                    cx.notify();
                });
                w.draw(cx).clear(cx);
            });
        });
    }
}

#[gpui_kit::test]
#[ignore = "frozen release shared/deep graph redraw comparison"]
fn graph_redraw_comparison(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    cx.update(|_, cx| {
        view.update(cx, |v, cx| {
            crate::tests::support::install_energy_steps(v);
            crate::tests::support::install_strength_scene(
                v,
                LayerId::OnsetStrength,
                std::sync::Arc::new(
                    autolight_analysis::signal_curve::SignalCurve::new(
                        (0..400)
                            .map(|i| if i % 10 == 0 { 1.0 } else { 0.0 })
                            .collect(),
                        0.05,
                        20.0,
                    )
                    .unwrap(),
                ),
            );
            v.analyze_events_for(LayerId::Events, cx);
        })
    });
    cx.run_until_parked();
    let mut parent = LayerId::Events;
    for count in 1..=32 {
        parent = cx.update(|w, cx| {
            view.update(cx, |v, cx| {
                v.add_child_layer(LayerKind::BeatFilter, parent, w, cx)
                    .unwrap()
            })
        });
        cx.run_until_parked();
        if ![1, 8, 32].contains(&count) {
            continue;
        }
        view.read_with(cx, |v, _| {
            assert!(v.computation_current(parent));
            measure(&format!("deep-queries-{count}"), 64, || {
                v.layers
                    .records()
                    .iter()
                    .filter(|r| v.computation_current(r.id))
                    .count()
            });
        });
        cx.update(|w, cx| {
            for _ in 0..4 {
                w.draw(cx).clear(cx);
            }
            eprintln!(
                "DEEP_SCENE {count} {:?} {}",
                view.read(cx).timeline_bounds,
                view.read(cx).layers.records().len()
            );
            measure(&format!("deep-notify-{count}"), 16, || {
                view.update(cx, |v, cx| {
                    v.preview_seconds += 0.016;
                    cx.notify();
                });
                w.draw(cx).clear(cx);
            });
        });
    }
}
