use crate::document::results::events::EventAnalysis;
use crate::layers::{InputBinding, LayerId, LayerKind};
use crate::processing::inputs::Queries;
use autolight_analysis::event_detection::DetectorSettings;
use std::sync::Arc;

pub use crate::document::provenance::events::*;
/// Borrowed local parent identity; chain validation stays iterative for completed outputs.
pub struct EventParent<'a> {
    layer: LayerId,
    binding: InputBinding,
    run: u64,
    output: &'a Arc<EventAnalysis>,
}

impl<'a> Queries<'a> {
    pub fn event_parent_supported(&self, parent: LayerId) -> bool {
        match parent.kind() {
            LayerKind::BeatFilter | LayerKind::RegionFilter => true,
            LayerKind::Events => self.layers.detector_settings(parent).ok().is_some_and(|s| {
                matches!(
                    s,
                    DetectorSettings::AdaptivePeaks(_)
                        | DetectorSettings::Peaks(_)
                        | DetectorSettings::Crossings(_)
                )
            }),
            _ => false,
        }
    }
    #[cfg(any(test, feature = "test-support"))]
    pub fn event_snapshot(&self, binding: InputBinding) -> Result<EventSnapshot, String> {
        Ok(self.event_parent(binding)?.capture(binding))
    }
    pub fn event_parent(&self, binding: InputBinding) -> Result<EventParent<'a>, String> {
        let parent = self.event_parent_ref(binding)?;
        if !self.event_output_is_current(parent.layer, parent.output) {
            return Err("Update the parent events first".into());
        }
        Ok(parent)
    }
    fn event_parent_ref(&self, binding: InputBinding) -> Result<EventParent<'a>, String> {
        if self.importing {
            return Err("Audio is importing".into());
        }
        let parent = binding
            .parent
            .filter(|p| self.event_parent_supported(*p))
            .ok_or("Choose an Events or event filter parent")?;
        let state = self
            .layers
            .events_result(&parent)
            .ok_or("Parent no longer exists")?;
        let output = state
            .output
            .as_ref()
            .ok_or("Update the parent events first")?;
        if output.events.strengths().is_none() {
            return Err("Parent events have no candidate strengths".into());
        }
        Ok(EventParent {
            layer: parent,
            binding: self
                .layers
                .binding(parent)
                .ok_or("Parent no longer exists")?,
            run: state.run,
            output,
        })
    }
    pub fn event_output_is_current(&self, id: LayerId, output: &EventAnalysis) -> bool {
        self.layers
            .events_result(&id)
            .and_then(|s| s.output.as_ref())
            .is_some_and(|o| std::ptr::eq(o.as_ref(), output))
            && self.computation_current(id)
    }
}

impl EventParent<'_> {
    pub(crate) fn capture(self, binding: InputBinding) -> EventSnapshot {
        let mut audio_input = self.output.audio_input().clone();
        audio_input.binding = Some(binding);
        EventSnapshot {
            input: Arc::new(EventInput {
                binding,
                parent: self.layer,
                parent_binding: self.binding,
                parent_run: self.run,
                parent_settings: self.output.settings,
                audio_input,
            }),
            parent: self.output.clone(),
        }
    }
}

impl Queries<'_> {
    pub fn detector_supported(
        &self,
        id: LayerId,
        detector: autolight_analysis::event_detection::DetectorKind,
    ) -> bool {
        self.layers
            .binding(id)
            .is_some_and(|binding| id.kind().accepts_detector(binding, detector))
    }
}

impl LayerKind {
    pub(crate) fn accepts_detector(
        self,
        binding: InputBinding,
        detector: autolight_analysis::event_detection::DetectorKind,
    ) -> bool {
        use autolight_analysis::event_detection::DetectorKind;
        let parent = binding.parent.map(|p| p.kind());
        self.accepts_parent(parent)
            && match self {
                LayerKind::Events => match detector {
                    DetectorKind::AdaptivePeaks => parent == Some(LayerKind::OnsetStrength),
                    DetectorKind::Peaks | DetectorKind::Crossings => true,
                    _ => false,
                },
                LayerKind::Changes => detector == DetectorKind::Changes,
                LayerKind::Regions => detector == DetectorKind::Regions,
                LayerKind::BeatFilter => detector == DetectorKind::BeatFilter,
                LayerKind::RegionFilter => detector == DetectorKind::RegionFilter,
                _ => false,
            }
    }
}
