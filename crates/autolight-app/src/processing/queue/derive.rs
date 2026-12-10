use super::{Basis, DerivedEvents, Output, Request};
use crate::document::results::events::{EventAnalysis, EventSource};
use autolight_analysis::event_detection::DetectorSettings;
use std::sync::atomic::{AtomicBool, Ordering};
fn derive_with_cancellation<T>(
    token: &AtomicBool,
    work: impl FnOnce() -> Result<T, String>,
) -> Result<T, String> {
    if token.load(Ordering::Relaxed) {
        return Err("Cancelled".into());
    }
    let output = work()?;
    if token.load(Ordering::Relaxed) {
        return Err("Cancelled".into());
    }
    Ok(output)
}
impl Request {
    pub fn derive(
        &self,
        token: &AtomicBool,
        progress: &autolight_audio::job_progress::JobProgress,
    ) -> Output {
        match &self.basis {
            Basis::Events {
                source,
                settings,
                preparation,
            } => Output::CurveEvents(derive_with_cancellation(token, || {
                let (events, parent_indices, prepared) = match (source, *settings) {
                    (
                        EventSource::RegionFiltered { snapshot, regions },
                        DetectorSettings::RegionFilter(mode),
                    ) => {
                        let filtered = autolight_analysis::event_detection::region_filter::filter(
                            &snapshot.parent.events,
                            &regions.output.events,
                            mode,
                            token,
                            progress,
                        )?;
                        (filtered.events, filtered.parent_indices, None)
                    }
                    (
                        EventSource::Events { snapshot, grid },
                        DetectorSettings::BeatFilter(settings),
                    ) => {
                        let filtered = autolight_analysis::event_detection::beat_filter::filter(
                            &snapshot.parent.events,
                            self.input.audio.source.duration_seconds(),
                            *grid,
                            settings,
                            token,
                            progress,
                        )?;
                        (filtered.events, filtered.parent_indices, None)
                    }
                    (EventSource::Curve { curve, .. }, settings) => {
                        if matches!(settings, DetectorSettings::Crossings(_)) {
                            (
                                autolight_analysis::event_detection::dsp::detect(
                                    curve, settings, token, progress,
                                )?,
                                Vec::new(),
                                None,
                            )
                        } else {
                            let prepared = autolight_analysis::event_detection::Prepared::new(
                                curve.clone(),
                                settings,
                                preparation.as_ref(),
                                token,
                                progress,
                            )?;
                            let events = prepared.detect(settings, token, progress)?;
                            (events, Vec::new(), Some(prepared))
                        }
                    }
                    _ => return Err("Wrong detector settings".into()),
                };
                Ok(Box::new(DerivedEvents {
                    preparation: prepared,
                    analysis: EventAnalysis {
                        source: source.clone(),
                        settings: *settings,
                        events,
                        parent_indices,
                    },
                }))
            })),
            Basis::Curve(request) => Output::Curve(derive_with_cancellation(token, || {
                request.derive(&self.input, token)
            })),
            Basis::Eq { settings, .. } => Output::Audio(derive_with_cancellation(token, || {
                let source = autolight_audio::eq::render::render(
                    &self.input.audio.source,
                    settings,
                    token,
                    |done, total| progress.report(done, total),
                )?;
                Ok((
                    source,
                    crate::processing::inputs::audio::ProcessingMetadata::FrequencyFilter(
                        crate::processing::inputs::audio::FilterMetadata {
                            settings: settings.clone(),
                            version: autolight_audio::eq::settings::VERSION.into(),
                        },
                    ),
                ))
            })),
            Basis::Sections { analysis, settings } => {
                Output::Sections(derive_with_cancellation(token, || {
                    let mut output = analysis.rederive(*settings, token)?;
                    output.audio_input = Some(self.input.provenance());
                    Ok(output)
                }))
            }
        }
    }
}
