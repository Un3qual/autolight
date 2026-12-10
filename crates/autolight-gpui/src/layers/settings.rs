//! Native authored-setting effects over the application document edit authority.
use crate::{app::workspace::Workspace, document::settings::Settings};
use gpui_kit::Context;
impl Workspace {
    /// Ordinary authored edits share normalization, control sync, history and work policy.
    /// Audio EQ/stem and display edits retain their specialized real-time policies.
    pub(crate) fn edit_settings(
        &mut self,
        id: super::LayerId,
        flush: bool,
        cx: &mut Context<Self>,
        edit: impl FnOnce(&mut Settings),
    ) {
        if !self.layers.edit_settings(id, edit) {
            return;
        }
        if self.layers.separation(id).is_some() {
            self.history_changed(cx);
        } else {
            let _ = self.queue_live_update(id, flush, cx);
        }
        cx.notify();
    }
}
macro_rules! workspace_settings_accessors {
    ($($name:ident: $ty:ty),* $(,)?) => {$(
        impl Workspace {
            pub(crate) fn $name(&self, id: super::LayerId) -> Result<$ty, String> {
                self.layers.$name(id)
            }
        }
    )*};
}
workspace_settings_accessors!(
    energy_config: autolight_analysis::energy_detection::methods::Config,
    detector_settings: autolight_analysis::event_detection::DetectorSettings,
    descriptor_settings: crate::document::settings::descriptors::Settings,
    section_settings: autolight_analysis::section_detection::dsp::Settings,
);
