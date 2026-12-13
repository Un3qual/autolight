use crate::document::provenance::events::EventSnapshot;
use std::sync::Arc;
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
