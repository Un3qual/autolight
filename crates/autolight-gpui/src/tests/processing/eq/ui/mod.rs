use crate::{
    app::workspace::{RedoCue, UndoCue, Workspace},
    layers::{LayerId, LayerKind},
    processing::{
        eq::settings::{BandKind, EqSettings as Settings},
        inputs::audio::AudioInput,
    },
    tests::support::{eq_settings, setup},
};
use gpui_kit::{Entity, TestAppContext, VisualTestContext, test::TestWindowExt};
use std::{sync::Arc, time::Duration};
fn add(view: &Entity<Workspace>, cx: &mut VisualTestContext) -> (tempfile::TempDir, LayerId) {
    let (dir, src) = crate::tests::support::pcm_fixture(2, 48001);
    let id = cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            let src = Arc::new(src);

            v.sources.set_original(1, src);
            v.add_child_layer(LayerKind::FrequencyFilter, LayerId::Audio, w, cx)
                .unwrap()
        })
    });
    cx.run_until_parked();
    cx.update(|w, cx| {
        view.update(cx, |v, cx| v.select_layer(id, w, cx));
        w.render_frame(cx);
    });
    (dir, id)
}

fn hidden_response_points(
    view: &Workspace,
    id: LayerId,
    plot: gpui_kit::Bounds<gpui_kit::Pixels>,
    popup: gpui_kit::Bounds<gpui_kit::Pixels>,
) -> usize {
    let curves = crate::processing::eq::graph::Curves::new(
        view.layers.eq(id).unwrap(),
        view.eq_sample_rate(id),
    )
    .unwrap();
    curves
        .combined
        .iter()
        .chain(curves.bands.iter().flat_map(|(_, points)| points))
        .filter(|&&(x, y)| {
            popup.contains(&gpui_kit::point(
                plot.left() + plot.size.width * x,
                plot.top() + plot.size.height * y,
            ))
        })
        .count()
}

fn assert_graph_gesture_finished(v: &Workspace, id: LayerId, cx: &gpui_kit::App) {
    let editor = &v.filter_editor(id).unwrap();
    assert!(!editor.graph_dragging());
    assert!(editor.graph_drag.is_none());
    assert!(editor.popup.anchor.is_none());
    assert!(editor.wheel_start.is_none());
    assert_eq!(editor.wheel_slope_remainder, 0.0);
    assert!(!v.history_parameter_dragging(cx));
}

mod bands;
mod gestures;
mod popup;
mod routing;
mod spectrum;
