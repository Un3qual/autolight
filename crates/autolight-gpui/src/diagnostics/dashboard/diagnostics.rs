use super::{counter, dashboard, info, memory, metric, muted, panel, scroll, summary};
use crate::diagnostics::window::DiagnosticsWindow;
use gpui_kit::{AnyElement, Context, IntoElement, div, prelude::*, px, relative, rgb, rgba};

impl DiagnosticsWindow {
    pub(in crate::diagnostics) fn diagnostics(&mut self, _cx: &mut Context<Self>) -> AnyElement {
        let r = &self.readings.resources;
        let strip = summary([
            metric("Memory", memory(r.process.resident_bytes)),
            metric(
                "Undo / redo",
                format!("{} / {}", r.undo_steps, r.redo_steps),
            ),
            metric(
                "FFT / raster",
                format!(
                    "{} / {}",
                    counter(&self.readings.cache_counters, "Spectral jobs"),
                    counter(&self.readings.cache_counters, "Raster jobs")
                ),
            ),
            metric("Layers", self.readings.layers.len().to_string()),
        ]);
        let buffers = [
            ("Waveforms", r.waveform_bytes),
            ("Curves", r.curve_sample_bytes),
            ("Fine waveforms", r.waveform_detail_bytes),
            ("Spectra", r.spectral_bytes),
            ("Rasters", r.raster_bytes),
        ];
        let total = buffers.iter().map(|(_, v)| *v).sum::<usize>().max(1);
        let memory_rows = buffers.map(|(name, n)| {
            div()
                .flex()
                .flex_col()
                .gap(px(3.0))
                .child(
                    div()
                        .flex()
                        .justify_between()
                        .text_size(px(10.0))
                        .child(name)
                        .child(muted(memory(Some(n as u64)))),
                )
                .child(
                    div().h(px(3.0)).w_full().bg(rgba(0xffffff06)).child(
                        div()
                            .h_full()
                            .w(relative(n as f32 / total as f32))
                            .bg(rgb(0x90bfb2)),
                    ),
                )
        });
        let cache = &self.readings.cache_counters;
        let cache_rows = [
            (
                "Waveform",
                "Fine waveform hits",
                "Fine waveform misses",
                "Fine waveform evictions",
            ),
            (
                "Spectrogram",
                "Desired spectrogram tile hits",
                "Desired spectrogram tile misses",
                "Spectrogram evictions",
            ),
        ]
        .map(|(name, h, m, e)| {
            div()
                .flex()
                .justify_between()
                .text_size(px(10.0))
                .child(name)
                .child(muted(format!(
                    "{} / {} / {}",
                    counter(cache, h),
                    counter(cache, m),
                    counter(cache, e)
                )))
        });
        let stems = &r.stems;
        let stem_rows = [
            (
                "Sets · history only",
                format!("{} · {}", stems.sets, stems.history_only_sets),
            ),
            ("PCM payload", memory(Some(stems.pcm_bytes))),
            (
                "History-only PCM",
                memory(Some(stems.history_only_pcm_bytes)),
            ),
            (
                "Waveform buffers",
                memory(Some(stems.waveform_bytes as u64)),
            ),
        ]
        .map(|(label, value)| {
            div()
                .flex()
                .justify_between()
                .text_size(px(10.0))
                .child(label)
                .child(muted(value))
        });
        let layers = self
            .readings
            .layers
            .iter()
            .enumerate()
            .map(|(i, l)| {
                div()
                    .flex()
                    .flex_col()
                    .gap(px(2.0))
                    .py(px(4.0))
                    .text_size(px(10.0))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.0))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .overflow_hidden()
                                    .text_ellipsis()
                                    .child(l.name.clone()),
                            )
                            .child(muted(
                                l.progress
                                    .map_or_else(|| l.state.clone(), |p| format!("{p:.0}%")),
                            ))
                            .child(info(
                                format!("layer-info-{i}"),
                                &format!(
                                    "{}\nInput: {}\n{}\n{}",
                                    l.kind,
                                    l.input,
                                    l.settings,
                                    l.error.as_deref().unwrap_or("")
                                ),
                            )),
                    )
            })
            .collect::<Vec<_>>();
        let metrics = self.metrics.borrow();
        let events = metrics
            .capture
            .events
            .iter()
            .skip(metrics.capture.events.len().saturating_sub(100))
            .map(|e| {
                div()
                    .flex()
                    .gap(px(8.0))
                    .py(px(2.0))
                    .text_size(px(10.0))
                    .child(muted(format!("{:.1}s", e.at_s)).w(px(42.0)).flex_shrink_0())
                    .child(e.message.clone())
            })
            .collect::<Vec<_>>();
        dashboard().child(strip).child(div().flex().flex_1().min_h_0().gap(px(12.0))
            .child(div().id("diagnostic-resource-scroll").w(relative(0.35)).flex_shrink_0().min_w_0().min_h_0().overflow_y_scroll().flex().flex_col().gap(px(10.0))
                .child(div().flex().items_center().gap(px(6.0)).child(muted("Retained buffers")).child(info("buffer-limits","Shared buffers are deduplicated. Excludes model allocations, curve pyramids and history-held analysis; categories are not total process memory.")))
                .children(memory_rows)
                .child(div().flex().items_center().gap(px(6.0)).child(muted("Cache · hit / miss / evict")).child(info("cache-scope","App-lifetime availability checks; job counters count actual computation.")))
                .children(cache_rows)
                .child(div().flex().items_center().gap(px(6.0)).child(muted("Stems · state + history")).child(info("stem-retention-scope", "Unique stem sets retained by layer state and current/undo/redo history. PCM counts sample payload, excluding headers. Waveform capacity is separate; neither is total process memory. No audio is evicted.")))
                .children(stem_rows))
            .child(div().flex_1().min_w_0().min_h_0().flex().flex_col().gap(px(10.0))
                .child(panel("diagnostic-layers","Layers",scroll("diagnostic-layer-scroll").children(layers)).flex_1())
                .child(panel("diagnostic-events","Events",scroll("diagnostic-event-scroll").children(events)).flex_1())))
            .into_any_element()
    }
}
