use crate::{
    app::workspace::Workspace,
    layers::{LayerId, LayerKind},
};
#[cfg(test)]
pub use autolight_app::processing::inputs::regions::*;

impl Workspace {
    pub(crate) fn region_source_allowed(&self, filter: LayerId, source: LayerId) -> bool {
        self.input_queries().region_source_allowed(filter, source)
    }

    #[cfg(test)]
    pub fn region_snapshot(&self, filter: LayerId) -> Result<RegionSnapshot, String> {
        #[cfg(test)]
        {
            self.perf.borrow_mut().signal_snapshot_builds += 1;
        }
        self.input_queries().region_snapshot(filter)
    }
    pub fn set_region_filter_source(
        &mut self,
        id: LayerId,
        source: Option<LayerId>,
        cx: &mut gpui_kit::Context<Self>,
    ) {
        if id.kind() != LayerKind::RegionFilter
            || source
                .is_some_and(|s| s.kind() != LayerKind::Regions || self.layers.binding(s).is_none())
        {
            return;
        }
        if source.is_some_and(|s| !self.region_source_allowed(id, s)) {
            if let Some(editor) = self.numeric_controls_mut(id) {
                editor.error = Some("Regions input would create a dependency cycle".into());
            }
            self.history_changed(cx);
            return;
        }
        self.edit_settings(id, true, cx, |settings| {
            if let crate::document::settings::Settings::Detector(c) = settings {
                c.region_source = source;
            }
        });
    }
    pub fn set_region_filter_mode(
        &mut self,
        id: LayerId,
        mode: crate::processing::event_detection::RegionFilterMode,
        cx: &mut gpui_kit::Context<Self>,
    ) {
        if id.kind() != LayerKind::RegionFilter {
            return;
        }
        self.edit_settings(id, true, cx, |settings| {
            if let crate::document::settings::Settings::Detector(c) = settings {
                c.region_filter_mode = mode;
            }
        });
    }
}
