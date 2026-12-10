use crate::{
    app::workspace::Workspace,
    layers::{LayerId, LayerKind, Placement},
};
use autolight_audio::source::WaveformSource;
use gpui_kit::{Entity, VisualTestContext};
use std::sync::Arc;

pub(crate) fn pair(
    view: &Entity<Workspace>,
    cx: &mut VisualTestContext,
    source: Arc<WaveformSource>,
) -> (LayerId, LayerId) {
    let (p, h) = cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            v.sources.set_original(1, source);
            let p = v.add_layer(LayerKind::Percussive, w, cx).unwrap();
            let h = v.add_layer(LayerKind::Harmonic, w, cx).unwrap();
            v.reparent_layer(
                h,
                Placement {
                    parent: Some(p),
                    before: None,
                },
                cx,
            )
            .unwrap();
            assert!(
                v.analysis_source(h).is_err(),
                "uncomputed parent must never fall back to Original"
            );
            v.select_layer(p, w, cx);
            v.separate_audio(w, cx);
            (p, h)
        })
    });
    cx.run_until_parked();
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            assert!(v.layers.hpss_result(&p).unwrap().completed.output.is_some());
            v.select_layer(h, w, cx);
            v.separate_audio(w, cx);
        })
    });
    cx.run_until_parked();
    (p, h)
}
