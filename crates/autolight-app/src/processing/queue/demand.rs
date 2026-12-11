//! Borrow ready inputs once; only submission captures owned work/provenance.
use super::Basis;
use crate::{
    document::{
        layers::{InputBinding, LayerId, LayerKind},
        provenance::{
            audio::{InputSnapshot, SourceSnapshot},
            regions::{RegionInput, RegionSnapshot},
        },
        results::{
            curves::CurveSource,
            events::{EventAnalysis, EventSource},
            sections::SectionAnalysis,
        },
        settings::descriptors::Settings,
    },
    processing::{
        curves::Request as CurveRequest,
        inputs::{Queries, curves::CurveRef, events::EventParent},
        jobs::Jobs,
    },
};
use autolight_analysis::{
    beat_grid::BeatGrid,
    energy_detection::methods,
    event_detection::DetectorSettings,
    section_detection::dsp as sections,
    signal_descriptors::{BalanceConfig, DensityConfig},
};
use std::sync::Arc;

pub struct Demand<'a> {
    binding: InputBinding,
    audio: &'a Arc<SourceSnapshot>,
    basis: PendingBasis<'a>,
}
enum PendingBasis<'a> {
    Events {
        source: EventInput<'a>,
        settings: DetectorSettings,
    },
    Density {
        events: EventParent<'a>,
        config: DensityConfig,
    },
    Balance {
        features: &'a Arc<methods::Profile>,
        config: BalanceConfig,
    },
    Energy {
        features: &'a Arc<methods::Profile>,
        config: methods::Config,
        grid: Option<BeatGrid>,
    },
    Sections {
        analysis: &'a Arc<SectionAnalysis>,
        settings: sections::Settings,
    },
}
enum EventInput<'a> {
    Curve {
        binding: InputBinding,
        curve: CurveRef<'a>,
    },
    Events {
        binding: InputBinding,
        events: EventParent<'a>,
        grid: BeatGrid,
    },
    Regions {
        binding: InputBinding,
        events: EventParent<'a>,
        input: RegionInput,
        output: &'a Arc<EventAnalysis>,
    },
}
impl EventInput<'_> {
    fn capture(self) -> EventSource {
        match self {
            Self::Curve { binding, curve } => {
                let snapshot = curve.capture(binding);
                EventSource::Curve {
                    input: snapshot.input,
                    curve: snapshot.curve,
                }
            }
            Self::Events {
                binding,
                events,
                grid,
            } => EventSource::Events {
                snapshot: events.capture(binding),
                grid,
            },
            Self::Regions {
                binding,
                events,
                input,
                output,
            } => EventSource::RegionFiltered {
                snapshot: events.capture(binding),
                regions: Box::new(RegionSnapshot {
                    input: Arc::new(input),
                    output: output.clone(),
                }),
            },
        }
    }
}
impl Demand<'_> {
    #[cfg(any(test, feature = "test-support"))]
    pub fn snapshot_count(&self) -> usize {
        match &self.basis {
            PendingBasis::Events {
                source: EventInput::Regions { .. },
                ..
            } => 2,
            PendingBasis::Events { .. } | PendingBasis::Density { .. } => 1,
            _ => 0,
        }
    }
    pub fn capture(self, jobs: &Jobs, id: LayerId) -> (InputSnapshot, Basis) {
        let basis = match self.basis {
            PendingBasis::Events { source, settings } => {
                let source = source.capture();
                let preparation = if let EventSource::Curve { curve, .. } = &source {
                    jobs.preparation(id, curve, settings)
                } else {
                    None
                };
                Basis::Events {
                    source,
                    settings,
                    preparation,
                }
            }
            PendingBasis::Density { events, config } => Basis::Curve(CurveRequest::Density {
                events: events.capture(self.binding),
                config,
            }),
            PendingBasis::Balance { features, config } => Basis::Curve(CurveRequest::Balance {
                features: features.clone(),
                config,
            }),
            PendingBasis::Energy {
                features,
                config,
                grid,
            } => Basis::Curve(CurveRequest::Energy {
                features: features.clone(),
                config,
                grid,
            }),
            PendingBasis::Sections { analysis, settings } => Basis::Sections {
                analysis: analysis.clone(),
                settings,
            },
        };
        (
            InputSnapshot {
                binding: self.binding,
                audio: self.audio.clone(),
            },
            basis,
        )
    }
}
impl<'a> Queries<'a> {
    pub fn live_demand(&self, id: LayerId) -> Result<Option<Demand<'a>>, String> {
        let queries = *self;
        let basis = match id.kind() {
            kind if kind.is_event_processor() => {
                let settings = self.layers.detector_settings(id)?;
                let source = match (id.kind(), settings) {
                    (LayerKind::RegionFilter, DetectorSettings::RegionFilter(_)) => {
                        let binding = self.layers.binding(id).ok_or("Layer no longer exists")?;
                        let events = queries.event_parent(binding)?;
                        let (input, output) = queries.region_input(id)?;
                        EventInput::Regions {
                            binding,
                            events,
                            input,
                            output,
                        }
                    }
                    (LayerKind::BeatFilter, DetectorSettings::BeatFilter(_)) => {
                        let binding = self.layers.binding(id).ok_or("Layer no longer exists")?;
                        EventInput::Events {
                            binding,
                            events: queries.event_parent(binding)?,
                            grid: self.grid,
                        }
                    }
                    (LayerKind::Events | LayerKind::Changes | LayerKind::Regions, settings) => {
                        if !self.detector_supported(id, settings.kind()) {
                            return Err("Detector is incompatible with this layer's parent".into());
                        }
                        let binding = queries.curve_binding(id)?;
                        EventInput::Curve {
                            binding,
                            curve: queries.curve_ref(binding)?,
                        }
                    }
                    _ => return Err("Wrong detector settings".into()),
                };
                PendingBasis::Events { source, settings }
            }
            LayerKind::Density => {
                let Settings::Density(config) = self.layers.descriptor_settings(id)? else {
                    return Err("Incompatible signal settings".into());
                };
                let binding = self.layers.binding(id).ok_or("Layer no longer exists")?;
                PendingBasis::Density {
                    events: queries.event_parent(binding)?,
                    config,
                }
            }
            LayerKind::FrequencyBalance => {
                let Settings::Balance(config) = self.layers.descriptor_settings(id)? else {
                    return Err("Incompatible signal settings".into());
                };
                let Some(CurveSource::Balance { features, .. }) = self
                    .layers
                    .curve_result(&id)
                    .and_then(|s| s.output.as_ref())
                    .map(|o| &o.source)
                else {
                    return Ok(None);
                };
                PendingBasis::Balance { features, config }
            }
            LayerKind::Energy => {
                let Some(output) = self
                    .layers
                    .curve_result(&id)
                    .and_then(|s| s.output.as_ref())
                    .and_then(|o| o.energy())
                else {
                    return Ok(None);
                };
                let config = self.layers.energy_config(id)?;
                PendingBasis::Energy {
                    features: &output.features,
                    config,
                    grid: (config.aggregation != methods::Aggregation::Time).then_some(self.grid),
                }
            }
            LayerKind::Sections => {
                let Some(output) = self
                    .layers
                    .sections_result(&id)
                    .and_then(|s| s.output.as_ref())
                else {
                    return Ok(None);
                };
                let settings = self.layers.section_settings(id)?;
                if settings.algorithm == sections::Algorithm::Sonara
                    && output.scores.profile().sonara_boundaries.is_none()
                {
                    return Err("Reanalyze to use Sonara".into());
                }
                PendingBasis::Sections {
                    analysis: output,
                    settings,
                }
            }
            _ => return Ok(None),
        };
        let (binding, audio) = queries.analysis_source_ref(id)?;
        // This borrowed lookup already establishes current input identity. Comparing the
        // applied stamp here avoids recapturing a snapshot merely to repeat that lookup.
        if !id.is_event_processor()
            && id.kind() != LayerKind::Density
            && !self
                .layers
                .applied_input(id)
                .is_some_and(|p| p.binding == Some(binding) && p.key == audio.key)
        {
            return Err("Input changed; reanalyze this layer".into());
        }
        Ok(Some(Demand {
            binding,
            audio,
            basis,
        }))
    }
}
