use crate::{app::workspace::Workspace, layers::LayerKind};
pub use autolight_analysis::onset_detection::{analyze, dsp};
use dsp::Strength;
use gpui_kit::{Context, Window};

use std::sync::Arc;

#[cfg(test)]
pub use crate::processing::curves::CurveAnalysis as OnsetAnalysis;
impl Workspace {
    pub(crate) fn reusable_onset_curve(
        &self,
        input: &crate::processing::inputs::audio::InputSnapshot,
    ) -> Option<Arc<Strength>> {
        self.layers.curve_results().find_map(|(_, state)| {
            let output = state.output.as_ref()?;
            (output.source.kind() == LayerKind::OnsetStrength
                && output.audio_input.as_ref()?.key == input.audio.key)
                .then(|| output.curve.clone())
        })
    }

    pub fn analyze_onsets(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let id = self.layers.selected;
        if id.kind() == LayerKind::OnsetStrength {
            self.analyze_curve(id, Some(window), cx);
        }
    }
    pub fn cancel_onsets(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.cancel_curve(self.layers.selected, cx);
    }
}
