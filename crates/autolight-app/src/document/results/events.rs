use crate::document::provenance::{
    audio::AudioInputProvenance, curves::CurveInput, events::EventSnapshot,
};
use autolight_analysis::{
    beat_grid::BeatGrid,
    event_detection::{DetectedEvents, DetectorSettings},
    signal_curve::SignalCurve,
};
use std::sync::Arc;
#[derive(Clone, Debug)]
pub enum EventSource {
    Curve {
        input: Arc<CurveInput>,
        curve: Arc<SignalCurve>,
    },
    RegionFiltered {
        snapshot: EventSnapshot,
        regions: Box<crate::document::provenance::regions::RegionSnapshot>,
    },
    Events {
        snapshot: EventSnapshot,
        grid: BeatGrid,
    },
}
impl EventSource {
    pub fn equivalent(&self, other: &Self) -> bool {
        match (self, other) {
            (
                Self::Curve {
                    input: a,
                    curve: ac,
                },
                Self::Curve {
                    input: b,
                    curve: bc,
                },
            ) => a == b && Arc::ptr_eq(ac, bc),
            (
                Self::Events {
                    snapshot: a,
                    grid: ag,
                },
                Self::Events {
                    snapshot: b,
                    grid: bg,
                },
            ) => a.equivalent(b) && ag == bg,
            (
                Self::RegionFiltered {
                    snapshot: a,
                    regions: ar,
                },
                Self::RegionFiltered {
                    snapshot: b,
                    regions: br,
                },
            ) => a.equivalent(b) && ar.equivalent(br),
            _ => false,
        }
    }
}
#[derive(Clone, Debug)]
pub struct EventAnalysis {
    pub source: EventSource,
    pub settings: DetectorSettings,
    pub events: DetectedEvents,
    /// Filter output positions mapped to the captured parent; empty for curve detectors.
    pub parent_indices: Vec<usize>,
}

impl EventAnalysis {
    pub fn root_curve(&self) -> (&Arc<CurveInput>, &Arc<SignalCurve>, DetectorSettings) {
        let mut current = self;
        loop {
            match &current.source {
                EventSource::Curve { input, curve } => return (input, curve, current.settings),
                EventSource::Events { snapshot, .. }
                | EventSource::RegionFiltered { snapshot, .. } => current = &snapshot.parent,
            }
        }
    }
    pub fn audio_input(&self) -> &AudioInputProvenance {
        match &self.source {
            EventSource::Curve { input, .. } => &input.audio_input,
            EventSource::Events { snapshot, .. } | EventSource::RegionFiltered { snapshot, .. } => {
                &snapshot.input.audio_input
            }
        }
    }
}

impl EventAnalysis {
    pub fn filter_provenance(
        &self,
        layer: crate::document::layers::LayerId,
        index: usize,
    ) -> Option<crate::document::cues::EventFilterProvenance> {
        let strength = *self.events.strengths()?.get(index)?;
        let mut current = self;
        let mut layer = layer;
        let mut index = index;
        let mut stages = Vec::new();
        loop {
            let (snapshot, parent_index, stage) = match &current.source {
                EventSource::Events { snapshot, grid } => {
                    let DetectorSettings::BeatFilter(settings) = current.settings else {
                        return None;
                    };
                    let parent_index = *current.parent_indices.get(index)?;
                    (
                        snapshot,
                        parent_index,
                        crate::document::cues::EventFilterStage::BeatFilter {
                            layer,
                            input: snapshot.input.clone(),
                            parent_index,
                            settings,
                            grid: *grid,
                        },
                    )
                }
                EventSource::RegionFiltered { snapshot, regions } => {
                    let DetectorSettings::RegionFilter(mode) = current.settings else {
                        return None;
                    };
                    let parent_index = *current.parent_indices.get(index)?;
                    (
                        snapshot,
                        parent_index,
                        crate::document::cues::EventFilterStage::RegionFilter {
                            layer,
                            input: snapshot.input.clone(),
                            parent_index,
                            mode,
                            regions: regions.input.clone(),
                        },
                    )
                }
                EventSource::Curve { .. } => break,
            };
            stages.push(stage);
            layer = snapshot.input.parent;
            index = parent_index;
            current = &snapshot.parent;
        }
        if stages.is_empty() {
            return None;
        }
        stages.reverse();
        Some(crate::document::cues::EventFilterProvenance { strength, stages })
    }
}
