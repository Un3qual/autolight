use crate::document::results::curves::CurveSource;
use crate::processing::inputs::Queries;
use crate::{
    layers::{InputBinding, LayerId},
    processing::inputs::audio::AudioInputProvenance,
};
use autolight_analysis::signal_curve::SignalCurve;
use std::sync::Arc;

pub use crate::document::provenance::curves::*;
/// Transient validated view; only explicit capture owns a new provenance record.
pub struct CurveRef<'a> {
    parent: LayerId,
    parent_binding: InputBinding,
    run: u64,
    curve: &'a Arc<SignalCurve>,
    applied: &'a AudioInputProvenance,
    source: &'a CurveSource,
}

impl<'a> Queries<'a> {
    pub fn curve_input(&self, id: LayerId) -> Result<CurveSnapshot, String> {
        self.curve_snapshot(self.curve_binding(id)?)
    }
    pub fn curve_snapshot(&self, binding: InputBinding) -> Result<CurveSnapshot, String> {
        Ok(self.curve_ref(binding)?.capture(binding))
    }
    pub fn curve_ready(&self, id: LayerId) -> Result<(), String> {
        self.curve_ref(self.curve_binding(id)?).map(|_| ())
    }
    pub fn curve_ref(&self, binding: InputBinding) -> Result<CurveRef<'a>, String> {
        if self.importing {
            return Err("Audio is importing".into());
        }
        let parent = binding.parent.ok_or("Choose a curve parent")?;
        let parent_binding = self
            .layers
            .binding(parent)
            .ok_or("Parent layer no longer exists")?;
        let state = self
            .layers
            .curve_result(&parent)
            .ok_or("This layer does not supply a curve")?;
        let missing = match parent.kind() {
            crate::layers::LayerKind::OnsetStrength => {
                "Analyze the parent Onset Strength layer first"
            }
            crate::layers::LayerKind::Energy => "Analyze the parent Energy layer first",
            _ => "Update the parent curve first",
        };
        let output = state.output.as_ref().ok_or(missing)?;
        if !self.computation_current(parent) {
            return Err("Parent curve changed; update it first".into());
        }
        let applied = output
            .audio_input
            .as_ref()
            .ok_or("Parent curve input changed; reanalyze it")?;
        Ok(CurveRef {
            parent,
            parent_binding,
            run: state.run,
            curve: &output.curve,
            applied,
            source: &output.source,
        })
    }
}

impl Queries<'_> {
    pub fn curve_binding(&self, id: LayerId) -> Result<crate::layers::InputBinding, String> {
        let binding = self.layers.binding(id).ok_or("Layer no longer exists")?;
        if !id.is_curve_event() || !id.kind().accepts_parent(binding.parent.map(|p| p.kind())) {
            return Err("Choose a compatible curve parent".into());
        }
        Ok(binding)
    }
}

impl CurveRef<'_> {
    pub(crate) fn capture(self, binding: InputBinding) -> CurveSnapshot {
        let mut audio_input = self.applied.clone();
        audio_input.binding = Some(binding);
        CurveSnapshot {
            input: Arc::new(CurveInput {
                binding,
                parent: self.parent,
                parent_binding: self.parent_binding,
                parent_run: self.run,
                audio_input,
                producer: self.source.producer(),
            }),
            curve: self.curve.clone(),
        }
    }
}
