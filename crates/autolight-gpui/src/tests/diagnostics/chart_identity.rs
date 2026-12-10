use super::*;
use crate::{diagnostics::window::DiagnosticsWindow, tests::support::setup};
use gpui_kit::TestAppContext;

#[gpui_kit::test]
fn chart_categories_preserve_series_and_processing_cache_lifetimes(cx: &mut TestAppContext) {
    let (workspace, cx, _) = setup(cx);
    let handle =
        cx.update(|w, cx| workspace.update(cx, |v, cx| v.open_diagnostics(w, cx).unwrap()));
    let window = handle
        .downcast::<gpui_kit::base::Root>()
        .unwrap()
        .update(cx, |root, _, _| {
            root.view().clone().downcast::<DiagnosticsWindow>().unwrap()
        })
        .unwrap();
    let data = || {
        vec![Point {
            seconds: 1.0,
            value: 77.0,
        }]
    };
    let (series, process) = window.update(cx, |v, cx| {
        v.charts.clear();
        let series = chart(
            &mut v.charts,
            ChartId::Series("process:sample"),
            "Sample",
            Unit::Ms,
            data(),
            false,
            cx,
        );
        assert_eq!(series.read(cx).time_axis, "Capture time");
        let ordinary = chart(
            &mut v.charts,
            ChartId::Series("Main draw ms"),
            "Draw",
            Unit::Ms,
            data(),
            false,
            cx,
        );
        let first = chart(
            &mut v.charts,
            ChartId::Processing("Energy:Full:1".into()),
            "Work duration (ms)",
            Unit::Ms,
            data(),
            false,
            cx,
        );
        let again = chart(
            &mut v.charts,
            ChartId::Processing("Energy:Full:1".into()),
            "Work duration (ms)",
            Unit::Ms,
            data(),
            false,
            cx,
        );
        assert_eq!(first.entity_id(), again.entity_id());
        let second = chart(
            &mut v.charts,
            ChartId::Processing("Main draw ms".into()),
            "Work duration (ms)",
            Unit::Ms,
            data(),
            false,
            cx,
        );
        assert_ne!(first.entity_id(), second.entity_id());
        assert_eq!(second.read(cx).time_axis, "Run start · capture time");
        assert_eq!(v.charts.len(), 3);
        assert!(
            !v.charts
                .contains_key(&ChartId::Processing("Energy:Full:1".into()))
        );
        assert_eq!(
            v.charts[&ChartId::Series("Main draw ms")].entity_id(),
            ordinary.entity_id()
        );
        let path = series.read(cx).path.clone();
        series.update(cx, |v, _| v.hover_x = Some(0.5));
        let renamed = chart(
            &mut v.charts,
            ChartId::Series("process:sample"),
            "Renamed sample",
            Unit::Ms,
            data(),
            true,
            cx,
        );
        assert_eq!(series.entity_id(), renamed.entity_id());
        assert!(Rc::ptr_eq(&path, &renamed.read(cx).path));
        assert!(renamed.read(cx).hover_x.is_none());
        assert!(renamed.read(cx).motion.data == data());
        assert_eq!(v.charts.len(), 3);
        (series, second)
    });
    workspace.update(cx, |v, _| {
        let mut metrics = v.perf.borrow_mut();
        metrics.capture.sample("process:sample", 91.0);
        metrics.capture.sample("Main draw ms", 13.0);
    });
    cx.executor()
        .advance_clock(std::time::Duration::from_millis(20));
    cx.run_until_parked();
    series.read_with(cx, |v, _| {
        assert!(v.motion.data.iter().any(|p| p.value == 91.0));
    });
    process.read_with(cx, |v, _| assert!(v.motion.data == data()));
}
