use crate::{
    app::workspace::Workspace,
    layers::{LayerId, LayerKind},
    processing::event_detection::BeatFilterSettings,
    tests::support::{Gate, Wait, import_tone, setup},
};
use autolight_analysis::signal_curve::SignalCurve;
use gpui_kit::{Entity, TestAppContext, VisualTestContext, test::TestWindowExt};
use std::{sync::Arc, time::Duration};

fn filter(view: &Entity<Workspace>, cx: &mut VisualTestContext) -> LayerId {
    let id = cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            import_tone(v);
            v.grid_visible = true;
            crate::tests::support::install_strength_scene(
                v,
                LayerId::OnsetStrength,
                Arc::new(SignalCurve::new(vec![0.0, 0.8, 0.0, 0.6, 0.0], 0.25, 1.25).unwrap()),
            );
            let parent = v
                .add_child_layer(LayerKind::Events, LayerId::OnsetStrength, w, cx)
                .unwrap();
            v.add_child_layer(LayerKind::BeatFilter, parent, w, cx)
                .unwrap()
        })
    });
    cx.run_until_parked();
    cx.update(|w, cx| {
        view.update(cx, |v, cx| v.select_layer(id, w, cx));
        w.render_frame(cx);
    });
    id
}

#[gpui_kit::test]
fn loading_indicators_quick_slider_update_never_flashes(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    let id = filter(&view, cx);
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            v.set_numeric_value(id, "minimum_strength", 75.0, cx);
            v.queue_live_update(id, false, cx).unwrap();
            assert!(v.layer_processing(id));
            assert!(v.event_selection().is_none());
        });
        w.render_frame(cx);
        assert!(
            w.try_find(format!("processing-row-{}", id.key())).is_none(),
            "debouncing a quick update must not shimmer"
        );
        assert!(w.try_find("layer-analyze").is_none());
        assert!(w.try_find("layer-cancel").is_none());
        assert!(
            w.find("layer-status")
                .label()
                .unwrap_or_default()
                .is_empty(),
            "pending settings must not flicker a reanalyze warning"
        );
    });
    cx.run_until_parked();
    cx.executor().advance_clock(Duration::from_millis(90));
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        assert_eq!(
            v.layers
                .events_result(&id)
                .unwrap()
                .output
                .as_ref()
                .unwrap()
                .events
                .times(),
            vec![0.25]
        );
        assert!(!v.layer_processing(id));
    });
    cx.executor().advance_clock(Duration::from_millis(400));
    cx.run_until_parked();
    cx.update(|w, cx| {
        w.render_frame(cx);
        assert!(
            w.try_find(format!("processing-row-{}", id.key())).is_none(),
            "a completed job must not reveal a late indicator"
        );
        assert!(w.try_find("layer-analyze").is_none());
        assert!(
            w.find("layer-status")
                .label()
                .unwrap_or_default()
                .is_empty()
        );
    });
}

#[gpui_kit::test]
fn loading_indicators_slow_job_reveals_progress_without_a_progress_change(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    let id = filter(&view, cx);
    let gate = Arc::new(Gate::default());
    view.update(cx, |v, cx| {
        v.jobs.gate = Some(Box::pin(Wait(gate.clone())));
        v.request_event_filter(id, Default::default(), cx).unwrap();
    });
    cx.run_until_parked();
    cx.executor().advance_clock(Duration::from_millis(100));
    cx.run_until_parked();
    cx.update(|w, cx| {
        w.render_frame(cx);
        assert!(
            w.try_find(format!("processing-row-{}", id.key())).is_none(),
            "short running jobs must stay visually quiet"
        );
        assert!(w.try_find("layer-analyze").is_none());
        assert!(w.try_find("layer-cancel").is_none());
        view.update(cx, |v, cx| {
            v.select_event_at(id, 0.25 * v.viewport.pixels_per_second, w, cx);
            assert!(
                v.event_selection().is_none(),
                "hiding progress must not make old results reviewable"
            );
        });
    });
    cx.executor().advance_clock(Duration::from_millis(60));
    cx.run_until_parked();
    cx.update(|w, cx| {
        w.render_frame(cx);
        let overlay = w.find(format!("processing-row-{}", id.key())).bounds();
        assert_eq!(
            overlay.left(),
            w.find(format!("layer-{}", id.key())).bounds().left()
        );
        assert_eq!(
            overlay.right(),
            w.find(format!("lane-{}", id.key())).bounds().right()
        );
        assert_eq!(
            w.find("layer-analyze").label(),
            Some(format!("{} progress: 0.0%", id.label()).as_str())
        );
        w.click("layer-cancel", cx);
        assert!(
            view.read(cx)
                .job(id)
                .unwrap()
                .token()
                .unwrap()
                .load(std::sync::atomic::Ordering::Relaxed)
        );
    });
    gate.release();
    cx.run_until_parked();
    cx.update(|w, cx| {
        w.render_frame(cx);
        assert!(w.try_find(format!("processing-row-{}", id.key())).is_none());
        assert!(w.try_find("layer-cancel").is_none());
    });
}

#[gpui_kit::test]
fn loading_indicators_replaced_job_cannot_reveal_new_job_early(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    let id = filter(&view, cx);
    let old = Arc::new(Gate::default());
    view.update(cx, |v, cx| {
        v.jobs.gate = Some(Box::pin(Wait(old.clone())));
        v.request_event_filter(id, Default::default(), cx).unwrap();
    });
    cx.run_until_parked();
    cx.executor().advance_clock(Duration::from_millis(100));
    cx.run_until_parked();
    let new = Arc::new(Gate::default());
    view.update(cx, |v, cx| {
        v.jobs.gate = Some(Box::pin(Wait(new.clone())));
        v.request_event_filter(
            id,
            BeatFilterSettings {
                minimum_strength_percent: 75.0,
                ..Default::default()
            },
            cx,
        )
        .unwrap();
    });
    old.release();
    cx.run_until_parked();
    cx.executor().advance_clock(Duration::from_millis(60));
    cx.run_until_parked();
    cx.update(|w, cx| {
        w.render_frame(cx);
        assert!(
            w.try_find(format!("processing-row-{}", id.key())).is_none(),
            "the previous job's timer must not reveal its replacement"
        );
        assert!(w.try_find("layer-analyze").is_none());
    });
    cx.executor().advance_clock(Duration::from_millis(100));
    cx.run_until_parked();
    cx.update(|w, cx| {
        w.render_frame(cx);
        assert!(w.try_find(format!("processing-row-{}", id.key())).is_some());
    });
    new.release();
    cx.run_until_parked();
}
