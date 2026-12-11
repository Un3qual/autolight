//! Shared event-layer workflows; detector-specific assertions stay in their suites.
use crate::{
    annotations::cues::CueProvenance,
    app::workspace::Workspace,
    layers::{LayerId, LayerKind},
    processing::event_detection::DetectorSettings,
};
use autolight_analysis::signal_curve::SignalCurve;
use gpui_kit::{Context, Entity, TestAppContext, VisualTestContext, Window, test::TestWindowExt};
use std::{sync::Arc, time::Duration};

impl Workspace {
    pub(crate) fn set_and_submit_events(
        &mut self,
        id: LayerId,
        settings: DetectorSettings,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        *self.layers.detector_mut(id).unwrap() =
            crate::processing::event_detection::Config::new(settings);
        self.submit_events(id, cx)
    }
}

pub(crate) fn assert_pending_event_row(
    view: &Entity<Workspace>,
    cx: &mut VisualTestContext,
    id: LayerId,
    settings: DetectorSettings,
) {
    view.update(cx, |v, cx| {
        v.jobs.gate = Some(Box::pin(std::future::pending()));
        v.set_and_submit_events(id, settings, cx).unwrap();
    });
    cx.run_until_parked();
    cx.executor().advance_clock(Duration::from_millis(150));
    cx.run_until_parked();
    cx.update(|w, cx| {
        w.render_frame(cx);
        let rail = w.find(format!("layer-{}", id.key())).bounds();
        let lane = w.find(format!("lane-{}", id.key())).bounds();
        let overlay = w.find(format!("processing-row-{}", id.key())).bounds();
        assert_eq!(overlay.left(), rail.left());
        assert_eq!(overlay.right(), lane.right());
        assert_eq!(overlay.top(), rail.top());
        let label = format!("{} progress: 0.0%", id.label());
        assert_eq!(w.find("layer-analyze").label(), Some(label.as_str()));
    });
    view.read_with(cx, |v, _| {
        assert!(
            v.job(id)
                .and_then(|j| j.progress())
                .unwrap()
                .percent()
                .unwrap()
                .is_finite()
        )
    });
}

pub(crate) fn assert_event_row_geometry(
    view: &Entity<Workspace>,
    cx: &mut VisualTestContext,
    id: LayerId,
) {
    let (copy, output) = cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            let copy = v.duplicate_layer(id, w, cx).unwrap();

            v.layers.resize(id, 110.0);
            v.layers.move_before(copy, Some(id));
            cx.notify();
            (
                copy,
                v.layers.events_result(&id).unwrap().output.clone().unwrap(),
            )
        })
    });
    for collapsed in [false, true, false] {
        view.update(cx, |v, cx| {
            v.layers
                .test_records_mut()
                .iter_mut()
                .find(|l| l.id == id)
                .unwrap()
                .header
                .collapsed = collapsed;
            cx.notify();
        });
        cx.update(|w, cx| {
            w.render_frame(cx);
            for layer in [id, copy] {
                let rail = w.find(format!("layer-{}", layer.key())).bounds();
                let lane = w.find(format!("lane-{}", layer.key())).bounds();
                assert_eq!(
                    (rail.top(), rail.size.height),
                    (lane.top(), lane.size.height)
                );
            }
        });
    }
    view.update(cx, |v, cx| {
        v.layers
            .test_records_mut()
            .iter_mut()
            .find(|l| l.id == id)
            .unwrap()
            .header
            .visible = false;
        cx.notify();
    });
    cx.update(|w, cx| {
        w.render_frame(cx);
        assert!(w.try_find(format!("lane-{}", id.key())).is_none());
    });
    view.read_with(cx, |v, _| {
        assert!(Arc::ptr_eq(
            &output,
            v.layers
                .events_result(&id)
                .unwrap()
                .output
                .as_ref()
                .unwrap()
        ))
    });
}

pub(crate) fn assert_cue_clipboard(
    v: &mut Workspace,
    original: &CueProvenance,
    seek: f64,
    w: &mut Window,
    cx: &mut Context<Workspace>,
) {
    v.copy_cue(&crate::app::workspace::CopyCue, w, cx);
    v.playback.seek(seek);
    v.paste_cue(&crate::app::workspace::PasteCue, w, cx);
    assert_eq!(
        v.layers
            .active_cues()
            .unwrap()
            .selected()
            .unwrap()
            .provenance
            .as_ref()
            .unwrap(),
        original
    );
    let mut legacy = serde_json::to_value(original).unwrap();
    legacy.as_object_mut().unwrap().remove("curve_event");
    let decoded: crate::annotations::cues::CueProvenance = serde_json::from_value(legacy).unwrap();
    assert!(decoded.curve_event.is_none());
    assert_eq!(decoded.audio_input, original.audio_input);
}

pub(crate) fn assert_nested_event_clipboard(cx: &mut TestAppContext, kind: LayerKind) {
    let (view, cx, _) = super::setup(cx);
    let (_dir, source) = crate::tests::support::pcm_fixture(1, 48001);
    let (p, h) = crate::tests::support::pair(&view, cx, Arc::new(source));
    let id = cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            let energy = v.add_child_layer(LayerKind::Energy, h, w, cx).unwrap();
            super::install_energy_scene(v, energy, Default::default(), None);
            Arc::get_mut(
                v.layers
                    .energy_result_mut(&energy)
                    .unwrap()
                    .output
                    .as_mut()
                    .unwrap(),
            )
            .unwrap()
            .curve = Arc::new(
                SignalCurve::new(
                    if kind == LayerKind::Changes {
                        vec![0.4, 0.8, 0.4]
                    } else {
                        vec![0.0, 1.0, 0.0]
                    },
                    0.2,
                    0.6,
                )
                .unwrap(),
            );
            let id = v.add_child_layer(kind, energy, w, cx).unwrap();
            if kind == LayerKind::Changes {
                v.set_numeric_value(id, "window", 0.1, cx);
                v.set_numeric_value(id, "spacing", 0.25, cx);
                v.queue_live_update(id, true, cx).unwrap();
            }
            id
        })
    });
    cx.run_until_parked();
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            v.select_event_at(id, 0.2 * v.viewport.pixels_per_second, w, cx);
            v.accept_event(w, cx);
            let original = v
                .layers
                .active_cues()
                .unwrap()
                .selected()
                .unwrap()
                .provenance
                .clone()
                .unwrap();
            assert_eq!(
                original
                    .curve_event
                    .as_ref()
                    .unwrap()
                    .input
                    .audio_input
                    .lineage
                    .iter()
                    .filter_map(|step| match step.key.provider {
                        crate::processing::inputs::audio::AudioInput::Layer(id) => Some(id),
                        crate::processing::inputs::audio::AudioInput::Original => None,
                    })
                    .collect::<Vec<_>>(),
                vec![p, h]
            );
            crate::tests::support::assert_cue_clipboard(v, &original, 0.5, w, cx);
        })
    });
}

/// Exercise a captured control after duplication has selected a different layer.
pub(crate) fn duplicate_then_edit_original(
    view: &Entity<Workspace>,
    cx: &mut VisualTestContext,
    id: LayerId,
    parameter: fn(
        &crate::layers::inspector::form::Controls,
    ) -> &crate::controls::numeric_parameter::NumericParameter,
    value: f32,
) -> (LayerId, DetectorSettings) {
    let (copy, slider) = cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            let slider = parameter(v.numeric_controls_for(id).unwrap()).state.clone();
            let copy = v.duplicate_layer(id, w, cx).unwrap();
            (copy, slider)
        })
    });
    let settings = view.read_with(cx, |v, _cx| v.layers.detector_settings(copy).unwrap());
    cx.update(|w, cx| {
        slider.update(cx, |s, cx| {
            s.set_value(value, w, cx);
            cx.emit(gpui_kit::component::slider::SliderEvent::Change(
                value.into(),
            ));
            cx.emit(gpui_kit::component::slider::SliderEvent::Release(
                value.into(),
            ));
        })
    });
    cx.run_until_parked();
    (copy, settings)
}
