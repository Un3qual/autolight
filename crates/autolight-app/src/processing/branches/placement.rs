use crate::{
    layers::{LayerId, LayerKind, Placement},
    processing::inputs::Queries,
};

impl Queries<'_> {
    pub fn can_add_child(&self, kind: LayerKind, parent: LayerId) -> bool {
        self.layers.record(parent).is_some()
            && kind.accepts_parent(Some(parent.kind()))
            && self.supports_child_input(kind, parent)
    }
    fn supports_child_input(&self, kind: LayerKind, parent: LayerId) -> bool {
        !(kind.is_event_filter() || kind == LayerKind::Density)
            || self.event_parent_supported(parent)
    }
    pub fn validate_layer_move(&self, id: LayerId, at: Placement) -> Result<(), String> {
        self.layers.validate_move(id, at)?;

        if self.layers.detector(id).is_some_and(|e| {
            e.detector == autolight_analysis::event_detection::DetectorKind::AdaptivePeaks
        }) && at
            .parent
            .is_none_or(|p| p.kind() != LayerKind::OnsetStrength)
        {
            return Err("Adaptive Peaks requires an Onset Strength parent".into());
        }
        if self
            .layers
            .binding(id)
            .is_some_and(|b| b.parent == at.parent)
        {
            return Ok(());
        }
        if at
            .parent
            .is_some_and(|parent| self.layer_depends_on(parent, id))
        {
            return Err("Moving this layer would create a dependency cycle".into());
        }
        if at
            .parent
            .is_some_and(|parent| !self.supports_child_input(id.kind(), parent))
        {
            return Err("Choose a compatible parent for this layer".into());
        }
        let branch = self.layers.subtree_ids(id);
        let mut results = branch
            .iter()
            .copied()
            .filter(|&id| {
                self.layers
                    .record(id)
                    .is_some_and(|r| r.computation.data.has_output())
            })
            .peekable();
        if results.peek().is_none() {
            return Ok(());
        }
        if id.is_event_processor() || id.kind() == LayerKind::Density {
            return Err("Event results belong to a different parent curve".into());
        }
        let target = self
            .audio_from_parent_ref(at.parent)
            .map_err(|_| "Cannot move existing results to unavailable audio".to_owned())?;
        for layer in results {
            let applied = self.applied_input(layer).ok_or_else(|| {
                format!("Cannot verify the audio behind {} results", layer.label())
            })?;
            let input = if layer == id {
                target.key
            } else {
                let parent = self
                    .layers
                    .binding(layer)
                    .and_then(|b| b.parent)
                    .ok_or_else(|| {
                        format!("{} has results from unavailable audio", layer.label())
                    })?;
                if parent.is_event_processor()
                    || parent.kind().output_type() == crate::layers::SignalType::Curve
                {
                    self.applied_input(parent).map(|p| p.key)
                } else {
                    self.audio_source_ref(parent).map(|s| s.key)
                }
                .ok_or_else(|| format!("{} has results from unavailable audio", layer.label()))?
            };
            if applied.key != input {
                return Err(format!(
                    "{} results belong to different audio",
                    layer.label()
                ));
            }
        }
        Ok(())
    }
}
