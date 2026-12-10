use crate::{
    app::workspace::Workspace,
    layers::{LayerId, LayerKind},
};
use gpui_kit::{Context, Window};
impl Workspace {
    pub(crate) fn prepare_layer_interaction(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if !self.finish_layer_rename(false, window, cx)
            || !self.finish_cue_rename(false, window, cx)
        {
            return false;
        }
        self.cancel_layer_edit();
        self.cancel_event_drag();
        self.cancel_cue_gesture();
        self.cancel_grid_drag(cx);
        self.finish_scrub();
        true
    }
    pub fn select_layer(&mut self, id: LayerId, window: &mut Window, cx: &mut Context<Self>) {
        self.finish_eq_gesture(window, cx);
        if !self.prepare_layer_interaction(window, cx) {
            return;
        }
        if id.kind() != LayerKind::Annotations
            && let Some(cues) = self.layers.active_cues_mut()
        {
            cues.deselect();
        }
        if !self.layers.records().iter().any(|l| l.id == id) {
            return;
        }
        if self.layers.selected != id {
            self.stop_eq_band_audition();
        }
        self.activate_layer(id);
        self.layers.selected = id;
        self.mount_layer_controls(id, window, cx);
        self.reveal_layer = Some(id);
        if id.is_energy() && self.perf.borrow().enabled {
            eprintln!(
                "ENERGY_SELECT layer={} source={} loading={} running={}",
                id.key(),
                self.sources.original_source().is_some(),
                self.import.loading,
                self.job(id).is_some_and(|s| s.token().is_some())
            );
        }
        self.layers.event = None;
        self.focus.focus(window, cx);
        cx.notify();
    }
    pub fn change_layer(
        &mut self,
        id: LayerId,
        collapse: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.prepare_layer_interaction(window, cx) {
            return;
        }
        if let Some(layer) = self.layers.record(id).map(|r| r.header) {
            if collapse {
                self.layers.set_collapsed(id, !layer.collapsed);
            } else {
                self.layers.set_visible(id, !layer.visible);
            }
        }
        if !self
            .layer_rows()
            .iter()
            .any(|r| r.layer.id == self.layers.selected)
        {
            self.activate_layer(id);
            self.layers.selected = id;
            self.mount_layer_controls(id, window, cx);
            self.layers.event = None;
        } else if self
            .layers
            .event
            .as_ref()
            .is_some_and(|s| !self.layers.expanded(s.layer))
        {
            self.layers.event = None;
        }
        self.focus.focus(window, cx);
        self.history_changed(cx);
    }
    pub(crate) fn activate_layer(&mut self, id: LayerId) {
        self.layers.activate_annotation_layer(id);
        if self.layers.analysis_result(&id).is_some() {
            self.grid_analysis_layer = Some(id);
        }
    }
}
