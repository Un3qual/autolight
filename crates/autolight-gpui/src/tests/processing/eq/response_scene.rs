use crate::{
    layers::{LayerId, LayerKind},
    processing::eq::settings::BandKind,
    tests::support::{eq_settings, setup},
};
use gpui_kit::{TestAppContext, test::TestWindowExt};
use std::cell::Cell;
thread_local! { static PAINTS: Cell<usize> = const { Cell::new(0) }; }
thread_local! { static BOUNDS: Cell<Option<gpui_kit::Bounds<gpui_kit::Pixels>>> = const { Cell::new(None) }; }
pub(crate) fn painted(bounds: gpui_kit::Bounds<gpui_kit::Pixels>) {
    BOUNDS.with(|last| last.set(Some(bounds)));
    PAINTS.with(|n| n.set(n.get() + 1));
}
fn paints() -> usize {
    PAINTS.with(Cell::get)
}

#[gpui_kit::test]
fn response_scene_reuses_clock_draws_and_invalidates_selection_settings_and_refresh(
    cx: &mut TestAppContext,
) {
    let (view, cx, _) = setup(cx);
    let eq = cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            let eq = v
                .add_child_layer(LayerKind::FrequencyFilter, LayerId::Audio, w, cx)
                .unwrap();
            *v.layers.eq_mut(eq).unwrap() =
                eq_settings(&[(BandKind::Bell, 500_000), (BandKind::LowPass, 2_000_000)]);
            v.select_layer(eq, w, cx);
            eq
        })
    });
    cx.run_until_parked();
    cx.update(|w, cx| {
        w.render_frame(cx);
        assert_eq!(
            BOUNDS.with(Cell::get),
            view.read(cx).filter_editor(eq).unwrap().graph_bounds.get()
        );
        let before = paints();
        for _ in 0..3 {
            view.update(cx, |v, cx| {
                v.preview_seconds += 0.1;
                cx.notify();
            });
            w.draw(cx).clear(cx);
        }
        assert_eq!(
            paints(),
            before,
            "audio clock must reuse the native response scene"
        );
        view.update(cx, |v, cx| {
            let band = v.layers.eq(eq).unwrap().bands[1].id;
            v.filter_editor_mut(eq)
                .unwrap()
                .popup
                .reconcile_selection(Some(band));
            cx.notify();
        });
        w.draw(cx).clear(cx);
        assert_eq!(
            paints(),
            before + 1,
            "band highlighting updates immediately"
        );
        view.update(cx, |v, cx| {
            v.layers.eq_mut(eq).unwrap().bands[0].gain_millidb = 6000;
            cx.notify();
        });
        w.draw(cx).clear(cx);
        assert_eq!(
            paints(),
            before + 2,
            "changed coefficients update immediately"
        );
        w.render_frame(cx);
        assert_eq!(
            paints(),
            before + 3,
            "explicit refresh and layout remain supported"
        );
    });
    cx.simulate_resize(gpui_kit::size(gpui_kit::px(820.0), gpui_kit::px(460.0)));
    cx.run_until_parked();
    cx.update(|w, cx| {
        w.draw(cx).clear(cx);
        assert_eq!(
            BOUNDS.with(Cell::get),
            view.read(cx).filter_editor(eq).unwrap().graph_bounds.get(),
            "native layout must keep the response aligned with handles after resizing"
        );
    });
}
