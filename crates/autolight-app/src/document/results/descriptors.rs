use crate::document::{
    provenance::{audio::AudioInputProvenance, events::EventSnapshot},
    settings::descriptors::Settings,
};
use autolight_analysis::energy_detection::methods;
use std::sync::{Arc, atomic::AtomicBool};
/// Frozen metadata for the complete event series used by an aggregate curve.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct EventSeriesInput {
    pub events: Arc<crate::document::provenance::events::EventInput>,
    pub curve: Arc<crate::document::provenance::curves::CurveInput>,
    pub detector: autolight_analysis::event_detection::DetectorSettings,
    pub filters: Vec<SeriesFilter>,
}
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum SeriesFilter {
    Beat {
        input: Arc<crate::document::provenance::events::EventInput>,
        grid: autolight_analysis::beat_grid::BeatGrid,
    },
    Region {
        input: Arc<crate::document::provenance::events::EventInput>,
        regions: Arc<crate::document::provenance::regions::RegionInput>,
    },
}
impl EventSeriesInput {
    pub fn new(snapshot: &EventSnapshot) -> Self {
        use crate::document::results::events::EventSource;
        let (curve, _, detector) = snapshot.parent.root_curve();
        let mut filters = Vec::new();
        let mut current = snapshot.parent.as_ref();
        loop {
            match &current.source {
                EventSource::Curve { .. } => break,
                EventSource::Events { snapshot, grid, .. } => {
                    filters.push(SeriesFilter::Beat {
                        input: snapshot.input.clone(),
                        grid: *grid,
                    });
                    current = &snapshot.parent;
                }
                EventSource::RegionFiltered {
                    snapshot, regions, ..
                } => {
                    filters.push(SeriesFilter::Region {
                        input: snapshot.input.clone(),
                        regions: regions.input.clone(),
                    });
                    current = &snapshot.parent;
                }
            }
        }
        filters.reverse();
        Self {
            events: snapshot.input.clone(),
            curve: curve.clone(),
            detector,
            filters,
        }
    }
}
#[derive(Clone)]
pub enum Basis {
    Strength,
    Density(Box<EventSnapshot>),
    Audio(Arc<methods::Profile>),
}
impl Basis {
    pub fn equivalent(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Density(a), Self::Density(b)) => a.equivalent(b),
            (Self::Audio(a), Self::Audio(b)) => Arc::ptr_eq(a, b),
            _ => false,
        }
    }
    pub fn derive(
        &self,
        settings: Settings,
        audio_input: AudioInputProvenance,
        duration: f64,
        cancel: &AtomicBool,
    ) -> Result<Analysis, String> {
        let curve = match (self, settings) {
            (Self::Density(s), Settings::Density(c)) => {
                autolight_analysis::signal_descriptors::density(
                    s.parent.events.times(),
                    duration,
                    c,
                    cancel,
                )?
            }
            (Self::Audio(p), Settings::Balance(c)) => p.balance(c, cancel)?,
            _ => return Err("Incompatible signal settings".into()),
        };
        Ok(Analysis {
            producer: crate::document::provenance::curves::CurveProducerSettings::Descriptor {
                settings,
                events: match self {
                    Self::Density(snapshot) => Some(Arc::new(EventSeriesInput::new(snapshot))),
                    Self::Audio(_) | Self::Strength => None,
                },
            },
            basis: self.clone(),
            audio_input: Some(audio_input),
            curve: Arc::new(curve),
        })
    }
}
pub use crate::document::results::curves::CurveAnalysis as Analysis;
