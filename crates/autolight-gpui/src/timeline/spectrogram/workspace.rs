use super::cache::ViewRequest;
use crate::{
    app::workspace::Workspace,
    layers::{LayerId, Row},
    timeline::audio_appearance::AudioDisplay,
};
use gpui_kit::{Context, Window};
impl Workspace {
    fn request_spectrogram(&mut self, width: f64, scale: f64) {
        let rows = self.committed_layer_rows();
        self.request_spectrogram_rows(&rows, width, scale);
    }
    fn request_spectrogram_rows(&mut self, rows: &[Row], width: f64, scale: f64) {
        let rows = if self.import.loading {
            Vec::new()
        } else {
            self.visible_audio_rows(rows)
                .filter(|(_, appearance)| appearance.mode == AudioDisplay::Spectrogram)
                .filter_map(|(r, a)| {
                    Some(ViewRequest {
                        layer: r.layer.id,
                        source: self.audio_source(r.layer.id)?,
                        settings: a.spectrogram,
                        height: (f64::from(r.height) * scale).ceil().clamp(1.0, 4096.0) as u32,
                        scale_bits: (scale as f32).to_bits(),
                    })
                })
                .collect()
        };
        let _replanned = self
            .spectrogram
            .borrow_mut()
            .request(rows, &self.viewport, width);
        #[cfg(test)]
        if _replanned {
            self.perf.borrow_mut().spectrogram_plans += 1;
        }
    }
    pub fn prepare_spectrogram(&mut self, width: f64, scale: f64, cx: &mut Context<Self>) {
        let rows = self.committed_layer_rows();
        self.prepare_spectrogram_rows(&rows, width, scale, cx);
    }
    pub(crate) fn prepare_spectrogram_rows(
        &mut self,
        rows: &[Row],
        width: f64,
        scale: f64,
        cx: &mut Context<Self>,
    ) {
        self.spectrogram_scale = scale;
        self.request_spectrogram_rows(rows, width, scale);
        self.start_spectrogram_jobs(cx);
    }
    pub(crate) fn start_spectrogram_jobs(&mut self, cx: &mut Context<Self>) {
        loop {
            let Some(request) = self.spectrogram.borrow_mut().next_spectral() else {
                break;
            };
            self.perf.borrow_mut().spectral_jobs += 1;
            self.perf.borrow_mut().spectral_pool_jobs += usize::from(request.finer.is_some());
            let work_request = request.clone();
            let diagnostic = self.diagnostic_span(
                match request.key.source.provider {
                    crate::processing::inputs::audio::AudioInput::Original => LayerId::Audio,
                    crate::processing::inputs::audio::AudioInput::Layer(id) => id,
                },
                "Spectrogram FFT",
                if request.finer.is_some() {
                    "Pooled"
                } else {
                    "Tile"
                },
                || format!("{:?}", request.key),
                None,
            );
            self.run_spectrogram(
                diagnostic,
                move || work_request.run(),
                move |v, result, elapsed| {
                    if v.perf.borrow().enabled
                        && let Ok(tile) = &result
                    {
                        eprintln!(
                            "SPECTRO spectral={:?} first_frame={} frames_per_column={} ms={:.2}",
                            request.key,
                            tile.first_frame,
                            tile.frames_per_column,
                            elapsed.as_secs_f64() * 1000.0
                        );
                    }
                    v.spectrogram.borrow_mut().finish_spectral(&request, result)
                },
                cx,
            );
        }
        let raster = self.spectrogram.borrow_mut().next_raster();
        if let Some(request) = raster {
            self.perf.borrow_mut().raster_jobs += 1;
            let work_request = request.clone();
            let diagnostic = self.diagnostic_span(
                match request.key.spectral.source.provider {
                    crate::processing::inputs::audio::AudioInput::Original => LayerId::Audio,
                    crate::processing::inputs::audio::AudioInput::Layer(id) => id,
                },
                "Spectrogram raster",
                "Cached spectrum",
                || format!("{:?}", request.key),
                None,
            );
            self.run_spectrogram(
                diagnostic,
                move || {
                    super::raster::render(
                        &work_request.tile,
                        work_request.key,
                        work_request.sample_rate,
                        &work_request.cancel,
                    )
                },
                move |v, result, _| v.spectrogram.borrow_mut().finish_raster(&request, result),
                cx,
            );
        }
    }
    fn run_spectrogram<T: Send + 'static>(
        &mut self,
        diagnostic: Option<crate::diagnostics::capture::Span>,
        work: impl FnOnce() -> Result<T, String> + Send + 'static,
        finish: impl FnOnce(
            &mut Self,
            Result<T, String>,
            std::time::Duration,
        ) -> crate::processing::jobs::Outcome
        + 'static,
        cx: &mut Context<Self>,
    ) {
        let measured = diagnostic.clone();
        let task = cx.background_executor().spawn(async move {
            crate::diagnostics::capture::Span::measure_timed(measured.as_ref(), work)
        });
        cx.spawn(async move |view, cx| {
            let (result, elapsed) = task.await;
            let _ = view.update(cx, |v, cx| {
                // Re-resolve rows, sources and settings before either kind of publication.
                v.request_spectrogram(v.width(), v.spectrogram_scale);
                let outcome = finish(v, result, elapsed);
                v.finish_diagnostic(diagnostic, outcome);
                v.start_spectrogram_jobs(cx);
                cx.notify();
            });
        })
        .detach();
    }
    pub fn retire_spectrogram_images(&mut self, window: &mut Window) {
        for image in self.spectrogram.borrow_mut().drain_evicted() {
            let _ = window.drop_image(image);
        }
    }
    pub fn retry_spectrogram(&mut self, id: LayerId, cx: &mut Context<Self>) {
        self.spectrogram.borrow_mut().retry(id);
        self.prepare_spectrogram(self.width(), self.spectrogram_scale, cx);
        cx.notify();
    }
}
