//! Visible waveform detail requests and publication.
use super::Workspace;
use crate::{
    layers::{LayerId, RULER_HEIGHT, Row},
    timeline::audio_appearance::{AudioAppearance, AudioDisplay},
};
use gpui_kit::Context;

impl Workspace {
    pub(crate) fn visible_audio_rows<'a>(
        &'a self,
        rows: &'a [Row],
    ) -> impl Iterator<Item = (&'a Row, &'a AudioAppearance)> {
        let height = f32::from(self.timeline_bounds.size.height);
        rows.iter()
            .filter(move |r| {
                r.layer.id.kind().is_audio()
                    && !r.layer.collapsed
                    && r.top + r.height > RULER_HEIGHT
                    && r.top < height
            })
            .filter_map(|r| Some((r, self.layers.appearance(r.layer.id)?)))
    }

    #[cfg(test)]
    pub fn prepare_detail(&mut self, width: f64, scale: f64, cx: &mut Context<Self>) {
        self.prepare_detail_rows(&self.committed_layer_rows(), width, scale, cx);
    }

    pub(crate) fn prepare_detail_rows(
        &mut self,
        rows: &[Row],
        width: f64,
        scale: f64,
        cx: &mut Context<Self>,
    ) {
        let sources = self
            .visible_audio_rows(rows)
            .filter(|(_, appearance)| appearance.mode == AudioDisplay::Waveform)
            .filter_map(|(r, _)| self.audio_source(r.layer.id))
            .collect();
        self.detail
            .borrow_mut()
            .set_visible_sources(sources, |key| match key.provider {
                crate::processing::inputs::audio::AudioInput::Original => {
                    self.layers
                        .records()
                        .iter()
                        .any(|l| l.id.kind() == crate::layers::LayerKind::Audio)
                        && self
                            .resolve_source_ref(key.provider)
                            .is_ok_and(|s| s.key == key)
                }
                crate::processing::inputs::audio::AudioInput::Layer(id) => {
                    self.layers.binding(id).is_some()
                        && self.audio_source_ref(id).is_some_and(|s| s.key == key)
                }
            });
        self.detail
            .borrow_mut()
            .request(&self.viewport, width, scale);
        self.start_detail_load(cx);
    }

    pub(super) fn start_detail_load(&mut self, cx: &mut Context<Self>) {
        let Some(loads) = self.detail.borrow_mut().next_batch() else {
            return;
        };
        let requests: Vec<_> = loads
            .into_iter()
            .map(|load| {
                let diagnostic = self.diagnostic_span(
                    match load.key.provider {
                        crate::processing::inputs::audio::AudioInput::Original => LayerId::Audio,
                        crate::processing::inputs::audio::AudioInput::Layer(id) => id,
                    },
                    "Waveform detail",
                    "Tile",
                    || format!("Tile {}", load.index),
                    None,
                );
                (load, diagnostic)
            })
            .collect();
        let work = cx.background_executor().spawn(async move {
            requests
                .into_iter()
                .map(|(load, diagnostic)| {
                    let result =
                        crate::diagnostics::capture::Span::measure(diagnostic.as_ref(), || {
                            autolight_audio::waveform::detail::read_tile(&load.source, load.index)
                        });
                    (load, diagnostic, result)
                })
                .collect::<Vec<_>>()
        });
        cx.spawn(async move |view, cx| {
            let results = work.await;
            let _ = view.update(cx, |view, cx| {
                for (load, diagnostic, result) in results {
                    let succeeded = result.is_ok();
                    let published = view.detail.borrow_mut().finish(&load, result);
                    view.finish_diagnostic(
                        diagnostic,
                        if published {
                            crate::diagnostics::capture::Outcome::Published
                        } else if succeeded {
                            crate::diagnostics::capture::Outcome::Discarded
                        } else {
                            crate::diagnostics::capture::Outcome::Failed
                        },
                    );
                    if view.perf.borrow().enabled {
                        eprintln!(
                            "DETAIL tile={} retained_bytes={}",
                            load.index,
                            view.detail.borrow().retained_bytes()
                        );
                    }
                }
                view.start_detail_load(cx);
                cx.notify();
            });
        })
        .detach();
    }
}
