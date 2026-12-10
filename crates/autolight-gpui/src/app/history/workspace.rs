use crate::{
    app::workspace::Workspace, controls::numeric_parameter::NumericParameter, layers::LayerId,
    processing::inputs::audio::AudioInput,
};
use gpui_kit::{
    App, Context, Entity, Focusable, Window,
    component::{
        input::{InputEvent, InputState},
        slider::SliderEvent,
    },
};
impl Workspace {
    /// Schedule one snapshot check for a document edit or retained-result change.
    pub(crate) fn history_changed(&mut self, cx: &mut Context<Self>) {
        self.history.changed();
        cx.notify();
    }
    pub(crate) fn reconcile_history(&mut self, cx: &App) {
        if self.history.needs_record(self.sources.revision()) {
            self.record_history(cx);
        }
    }
    pub(crate) fn watch_history_parameter(p: &NumericParameter, cx: &mut Context<Self>) {
        cx.subscribe(&p.state, |v, _, event, cx| {
            if matches!(event, SliderEvent::Change(_) | SliderEvent::Release(_)) {
                v.history_changed(cx);
            }
        })
        .detach();
    }
    pub(crate) fn watch_history_label(
        id: LayerId,
        input: &Entity<InputState>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        cx.subscribe_in(input, window, move |v, input, event, window, cx| {
            match event {
                InputEvent::Focus => {
                    v.history_label_edit = Some(id);
                }
                InputEvent::Change => {
                    v.layers.set_label(id, input.read(cx).value().to_string());
                    if input.read(cx).focus_handle(cx).is_focused(window) {
                        v.history_label_edit = Some(id);
                    }
                }
                InputEvent::Blur | InputEvent::PressEnter { .. } => {
                    v.history_label_edit = v.history_label_edit.filter(|owner| *owner != id);
                }
            }
            v.history_changed(cx);
        })
        .detach();
    }
    fn history_busy(&self, cx: &App) -> bool {
        self.layer_edit.is_some()
            || self.grid_drag.is_some()
            || self.event_drag.is_some()
            || self.layers.cue_layers().any(|(_, c)| c.active())
            || self.history_parameter_dragging(cx)
            || self.layer_name.target.is_some()
            || self.renaming_cue.is_some()
            || self.history_label_edit.is_some()
    }
    pub(crate) fn record_history(&mut self, cx: &App) {
        #[cfg(test)]
        self.history
            .reconciliations
            .set(self.history.reconciliations.get() + 1);
        if self.import.loading {
            return;
        }
        let source = self
            .resolve_source_ref(AudioInput::Original)
            .ok()
            .map(|s| s.key);
        self.history.record(
            &self.layers,
            self.history_options(),
            source,
            self.sources.revision(),
            self.history_busy(cx),
        );
    }
    fn history_options(&self) -> crate::document::history::Options {
        crate::document::history::Options {
            grid: self.grid,
            snap_enabled: self.snap_enabled,
            default_theme: self.default_waveform_theme().id,
        }
    }
    pub(super) fn capture_history(&self) -> crate::document::history::Snapshot {
        self.history.capture(&self.layers, self.history_options())
    }
    pub(crate) fn record_result_edit(&mut self, id: LayerId) {
        self.history.changed();
        self.layers.mark_result_edited(id);
    }

    pub(crate) fn undo_document(
        &mut self,
        redo: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.import.loading
            || !self.finish_layer_rename(false, window, cx)
            || !self.finish_cue_rename(false, window, cx)
        {
            return;
        }
        self.focus.focus(window, cx);
        self.history_label_edit = None;
        if self.history_busy(cx) {
            return;
        }
        self.record_history(cx);
        let Some(step) = self.history.begin_step(redo) else {
            return;
        };
        self.restore_history(&step.target, window, cx);
        let restored = self.capture_history();
        self.history.finish_step(step, restored);
        cx.notify();
    }
}
