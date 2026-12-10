use super::{dashboard, format_ms, info, metric, muted, summary};
use crate::diagnostics::chart::{ChartId, Unit, chart};
use crate::diagnostics::window::DiagnosticsWindow;
use gpui_kit::{AnyElement, Context, IntoElement, div, prelude::*, px};

impl DiagnosticsWindow {
    pub(in crate::diagnostics) fn audio(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let a = &self.readings.audio;
        let buffer_ms = a
            .buffer_frames
            .zip(a.sample_rate)
            .map(|(f, r)| f64::from(f) / f64::from(r) * 1000.0);
        let strip = summary([
            metric(
                "EQ → DSP",
                format_ms(a.eq_last_us.map(|v| v as f64 / 1000.0)),
            ),
            metric("EQ max", format_ms(a.eq_max_us.map(|v| v as f64 / 1000.0))),
            metric("Buffer · estimate", format_ms(buffer_ms)),
            metric("Stream errors", a.stream_errors.to_string()),
        ]);
        let config=div().flex().items_center().flex_wrap().gap(px(10.0)).text_size(px(10.0))
            .child(self.readings.listening.clone())
            .child(muted(format!("{} Hz · {} ch · {}",a.sample_rate.map_or_else(|| "—".into(),|v|v.to_string()),a.channels.map_or_else(|| "—".into(),|v|v.to_string()),a.sample_format.clone().unwrap_or_else(||"—".into()))))
            .child(info("audio-limits","Configured buffer duration excludes device/speaker latency. Physical latency, callback timing and device underruns are unavailable from Rodio. EQ crossfade: 20 ms plus warm-up."))
            .child(muted(format!("Capture drops  {} / {}",a.capture_drops,a.eq_capture_drops)))
            .child(info("audio-capture","Visualizer blocks dropped; audio playback is unaffected."))
            .when_some(a.requested_device.clone(),|el,name|el.child(muted(name)))
            .when_some(a.last_error.clone(),|el,e|el.child(muted(e)));
        let metrics = self.metrics.borrow();
        let paused = metrics.capture.paused;
        let charts = [
            ("EQ control to DSP ms", "EQ control → DSP"),
            ("EQ edit to preview publication ms", "EQ edit → preview"),
            ("Spectrum preview work + queue ms", "Preview work + queue"),
            ("Live output monitor read ms", "Monitor read"),
        ]
        .map(|(key, title)| {
            chart(
                &mut self.charts,
                ChartId::Series(key),
                title,
                Unit::Ms,
                metrics
                    .capture
                    .series
                    .get(key)
                    .map(|v| v.iter().cloned().collect())
                    .unwrap_or_default(),
                paused,
                cx,
            )
        });
        dashboard()
            .child(strip)
            .child(config)
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .grid()
                    .grid_cols(2)
                    .grid_rows(2)
                    .gap(px(12.0))
                    .children(charts),
            )
            .into_any_element()
    }
}
