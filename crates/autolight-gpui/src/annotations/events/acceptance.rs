use crate::{app::workspace::Workspace, layers::LayerId};
use gpui_kit::{Context, Window};
impl Workspace {
    pub fn accept_event(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(selection) = self.event_selection() else {
            return;
        };
        let layer = selection.layer;
        if self.import.loading
            || self.layer_processing(layer)
            || self.input_stale(layer)
            || self.event_drag.is_some()
        {
            return;
        }
        let Some(source) = self.sources.original_source() else {
            return;
        };
        let Some(prepared) = self.layers.prepare_cues(selection, &source.path) else {
            return;
        };
        let target = self.ensure_annotation_target();
        let accepted = prepared.accept(
            self.layers
                .cue_mut(target)
                .expect("annotation target was installed"),
        );
        match accepted {
            Ok(0) => {}
            Ok(_) => {
                if let Some(editor) = self.label_editor_mut(layer) {
                    editor.error = None;
                }
                self.reveal_annotation_layer(window, cx);
                self.follow_playback = false;
                self.focus.focus(window, cx);
            }
            Err(error) => {
                if let Some(editor) = self.label_editor_mut(layer) {
                    editor.error = Some(error.into());
                }
            }
        }
        self.history_changed(cx);
    }
    pub fn accepted_selected_count(&self) -> usize {
        let Some(selection) = self.event_selection() else {
            return 0;
        };
        let Some(source) = self.sources.original_source() else {
            return 0;
        };
        self.layers.accepted_count(selection, &source.path)
    }
    pub fn event_accepted(&self, layer: LayerId, time: f64) -> bool {
        self.sources
            .original_source()
            .is_some_and(|s| self.layers.event_accepted(layer, time, &s.path))
    }
}
