use super::{dashboard, format_ms, memory, metric, summary};
use crate::diagnostics::chart::{ChartId, Unit, chart};
use crate::diagnostics::perf::percentile;
use crate::diagnostics::window::DiagnosticsWindow;
use gpui_kit::{AnyElement, Context, IntoElement, TestSupportExt, div, prelude::*, px};

impl DiagnosticsWindow {
    pub(in crate::diagnostics) fn overview(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let metrics = self.metrics.borrow();
        let capture = &metrics.capture;
        let draws = capture
            .series
            .get("Main draw ms")
            .map_or_else(Vec::new, |v| v.iter().map(|p| p.value).collect());
        let strip = summary([
            metric(
                "App",
                self.fps
                    .map_or_else(|| "Idle".into(), |v| format!("{v:.0} fps")),
            ),
            metric("Draw p95", format_ms(percentile(draws, 0.95))),
            metric(
                "CPU",
                self.readings
                    .resources
                    .process
                    .cpu_percent
                    .map_or_else(|| "—".into(), |v| Unit::Percent.value(v)),
            ),
            metric(
                "Memory",
                memory(self.readings.resources.process.resident_bytes),
            ),
        ]);
        let paused = capture.paused;
        let specs = [
            ("Main FPS", "Frame rate", Unit::Fps),
            ("Main draw ms", "Draw", Unit::Ms),
            ("Animation interval ms", "Frame interval", Unit::Ms),
            ("Input to timeline paint ms", "Input → paint", Unit::Ms),
            (
                "CPU % (one core = 100%)",
                "CPU · 100% = 1 core",
                Unit::Percent,
            ),
            ("Resident memory MiB", "Memory", Unit::MiB),
        ];
        let charts = specs
            .into_iter()
            .map(|(key, title, unit)| {
                chart(
                    &mut self.charts,
                    ChartId::Series(key),
                    title,
                    unit,
                    capture
                        .series
                        .get(key)
                        .map(|v| v.iter().cloned().collect())
                        .unwrap_or_default(),
                    paused,
                    cx,
                )
            })
            .collect::<Vec<_>>();
        dashboard()
            .child(strip)
            .child(
                div()
                    .id("overview-charts")
                    .test_support()
                    .flex_1()
                    .min_h_0()
                    .grid()
                    .grid_cols(2)
                    .grid_rows(3)
                    .gap(px(12.0))
                    .children(charts),
            )
            .into_any_element()
    }
}
