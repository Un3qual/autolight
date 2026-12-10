use crate::{
    document::results::{Computation, ResultData},
    layers::{LayerId, LayerKind, Layers},
    processing::{
        inputs::{
            Queries,
            audio::{AudioInput, AudioSources, InputSnapshot, ProcessingMetadata, SourceSnapshot},
        },
        jobs::Jobs,
    },
};
use autolight_analysis::beat_grid::BeatGrid;
use std::sync::Arc;

/// Copy authored records and compatible completed data; dispatch and UI effects stay with the caller.
pub fn duplicate_branch(
    layers: &mut Layers,
    jobs: &mut Jobs,
    sources: &mut AudioSources,
    original: LayerId,
    grid: BeatGrid,
    importing: bool,
) -> Result<Vec<(LayerId, LayerId)>, String> {
    let fresh: std::collections::HashSet<_> = {
        let queries = Queries::new(layers, sources, jobs, grid, importing);
        layers
            .subtree_ids(original)
            .into_iter()
            .filter(|id| {
                if id.is_curve_event() {
                    !queries.input_stale(*id)
                } else if id.kind().output_type() == crate::layers::SignalType::Curve {
                    queries
                        .curve_ref(crate::layers::InputBinding {
                            parent: Some(*id),
                            revision: 0,
                        })
                        .is_ok()
                } else {
                    false
                }
            })
            .collect()
    };
    let pairs = layers.duplicate_subtree(original)?;
    for &(old, new) in &pairs {
        install_layer(layers, jobs, sources, new, Some(old), grid, importing);
    }
    // A copied audio ancestor changes bindings even when it supplies the same PCM.
    // Only rebind completed, current curves whose actual audio identity is retained.
    for &(old, new) in &pairs {
        if old.kind().output_type() == crate::layers::SignalType::Curve
            && fresh.contains(&old)
            && let (Ok(previous), Ok(input)) = (
                Queries::new(layers, sources, jobs, grid, importing).analysis_source(old),
                Queries::new(layers, sources, jobs, grid, importing).analysis_source(new),
            )
            && Arc::ptr_eq(&previous.audio.source, &input.audio.source)
        {
            if let Some(output) = layers
                .curve_result_mut(&new)
                .and_then(|s| s.output.as_mut())
            {
                Arc::make_mut(output).audio_input = Some(input.provenance());
            }
            let origin = Queries::new(layers, sources, jobs, grid, importing)
                .computation_origin(new)
                .ok();
            layers.retain_origin(new, origin);
        }
    }
    for &(old, new) in &pairs {
        if old.is_curve_event()
            && fresh.contains(&old)
            && let Ok(snapshot) =
                Queries::new(layers, sources, jobs, grid, importing).curve_input(new)
            && let Some(output) = layers
                .events_result_mut(&new)
                .and_then(|s| s.output.as_mut())
            && Arc::ptr_eq(output.root_curve().1, &snapshot.curve)
        {
            let output = Arc::make_mut(output);
            output.source = crate::document::results::events::EventSource::Curve {
                input: snapshot.input,
                curve: snapshot.curve,
            };
            let origin = Queries::new(layers, sources, jobs, grid, importing)
                .computation_origin(new)
                .ok();
            layers.retain_origin(new, origin);
        }
    }
    layers.remap_region_sources(&pairs);
    for &(_, new) in &pairs {
        if new.kind().is_event_filter() {
            layers
                .events_result_mut(&new)
                .expect("duplicated event filter")
                .output = None;
        }
    }
    Ok(pairs)
}

/// Install one runtime slot and adopt a copied result under its new provider identity.
pub fn install_layer(
    layers: &mut Layers,
    jobs: &mut Jobs,
    sources: &mut AudioSources,
    id: LayerId,
    original: Option<LayerId>,
    grid: BeatGrid,
    importing: bool,
) {
    let completed = original.and_then(|old| layers.record(old).map(|r| r.computation.data.clone()));
    jobs.install(id, original);
    if id.kind() == LayerKind::Annotations
        && let Some((frames, rate)) = Queries::new(layers, sources, jobs, grid, importing)
            .stored_source(AudioInput::Original)
            .map(|s| (s.source.frames, s.source.sample_rate))
    {
        layers.cue_mut(id).unwrap().initialize_format(frames, rate);
    }
    if let Some(mut data) = completed {
        if let ResultData::Audio(audio) = &mut data {
            let published = audio.output.as_ref().and_then(|saved| {
                let queries = Queries::new(layers, sources, jobs, grid, importing);
                let (input, metadata) = audio_adoption(&queries, id, original.unwrap(), saved)?;
                queries.validate_audio_input(&input.audio).ok()?;
                sources
                    .publish(id, &input, saved.source.clone(), metadata)
                    .ok()
            });
            // HPSS keeps incompatible retained audio for display, as before copying.
            if published.is_some() || id.kind().component().is_none() {
                audio.completed.output = published;
            }
        }
        let available = match &data {
            ResultData::Audio(audio) => audio
                .output
                .as_ref()
                .is_some_and(|s| s.key.provider == AudioInput::Layer(id)),
            _ => true,
        };
        layers.replace_computation(
            id,
            Arc::new(Computation {
                data,
                available,
                origin: None,
            }),
        );
        let origin = Queries::new(layers, sources, jobs, grid, importing)
            .computation_origin(id)
            .ok();
        layers.retain_origin(id, origin);
    }
}

fn audio_adoption(
    queries: &Queries<'_>,
    id: LayerId,
    original: LayerId,
    saved: &SourceSnapshot,
) -> Option<(InputSnapshot, ProcessingMetadata)> {
    let input = queries.analysis_source(id).ok()?;
    let metadata = match id.kind() {
        LayerKind::FrequencyFilter => {
            let (_, old) = queries.analysis_source_ref(original).ok()?;
            if !Arc::ptr_eq(&old.source, &input.audio.source) {
                return None;
            }
            ProcessingMetadata::FrequencyFilter(
                saved
                    .filter
                    .clone()
                    .filter(|m| Some(&m.settings) == queries.layers.eq(id))?,
            )
        }
        LayerKind::Stem => {
            if saved.applied_input.as_ref() != Some(&input.provenance()) {
                return None;
            }
            ProcessingMetadata::Stem(
                saved
                    .stem
                    .clone()
                    .filter(|m| Some(&m.settings) == queries.layers.stem(id))?,
            )
        }
        LayerKind::Harmonic | LayerKind::Percussive => {
            saved
                .applied_input
                .as_ref()
                .filter(|p| p.binding == Some(input.binding) && p.key == input.audio.key)?;
            ProcessingMetadata::Separation(saved.separation.clone()?)
        }
        _ => unreachable!(),
    };
    Some((input, metadata))
}

impl Queries<'_> {
    /// Scheduling policy for a copied layer; no work is dispatched or captured here.
    pub fn duplicate_needs_update(&self, old: LayerId, new: LayerId) -> bool {
        if new.kind().is_descriptor() || new.kind().is_event_filter() {
            true
        } else if new.kind() == LayerKind::Energy {
            self.jobs.processing(old) || !self.applied_settings_match(new).unwrap_or(false)
        } else if new.is_event_processor() {
            let settings = self.layers.detector_settings(new).ok();
            let applied = self
                .layers
                .events_result(&new)
                .and_then(|s| s.output.as_ref())
                .map(|o| o.settings);
            self.jobs.processing(old) || applied.is_none() || settings != applied
        } else {
            false
        }
    }
}
