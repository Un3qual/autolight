//! Section-owned controls and boundary preview/commit/rollback; the root gesture stays shared.
use super::SectionAnalysis;
use crate::{
    annotations::events::EventSelection,
    app::workspace::Workspace,
    layers::{
        LayerId,
        inspector::{NumericEditor, form::Controls},
    },
};
use gpui_kit::{
    AppContext, Context, Entity, Window,
    component::input::{InputEvent, InputState},
};
use std::sync::Arc;

pub(crate) struct Editor {
    pub controls: Controls,
    pub boundary: Entity<InputState>,
}
impl Editor {
    pub(crate) fn new(
        id: LayerId,
        controls: Controls,
        window: &mut Window,
        cx: &mut Context<Workspace>,
    ) -> Self {
        let boundary = cx.new(|cx| InputState::new(window, cx).placeholder("Seconds"));
        cx.subscribe_in(&boundary, window, move |v, input, event, window, cx| {
            if matches!(event, InputEvent::PressEnter { .. })
                && v.layers.selected == id
                && v.section_editor(id)
                    .is_some_and(|editor| &editor.boundary == input)
            {
                v.move_section_boundary(window, cx);
            }
        })
        .detach();
        Self { controls, boundary }
    }
}

/// Kept only in EventDrag, alongside its captured layer/run and shared selection rollback.
pub(crate) struct BoundaryDrag {
    index: usize,
    original: Arc<SectionAnalysis>,
}
impl BoundaryDrag {
    pub(crate) fn finish(self, view: &mut Workspace, layer: LayerId, run: u64) {
        if let Some(state) = view.layers.sections_result_mut(&layer)
            && state.run == run
            && state
                .output
                .as_ref()
                .is_some_and(|o| o.starts != self.original.starts)
        {
            state.run += 1;
            let run = state.run;
            view.record_result_edit(layer);
            view.layers.event = Some(EventSelection::single(layer, run, self.index));
        }
    }
    pub(crate) fn cancel(self, view: &mut Workspace, layer: LayerId, run: u64) {
        if let Some(state) = view.layers.sections_result_mut(&layer)
            && state.run == run
            && state.output.is_some()
        {
            state.output = Some(self.original);
        }
    }
}
impl Workspace {
    pub(crate) fn section_editor(&self, id: LayerId) -> Option<&Editor> {
        match self.numeric_editor(id)? {
            NumericEditor::Sections(editor) => Some(editor),
            NumericEditor::Fields(_) => None,
        }
    }
    pub(crate) fn preview_section_boundary(&mut self, time: f64, cx: &mut Context<Self>) {
        let Some(drag) = self.event_drag.as_ref() else {
            return;
        };
        let Some(boundary) = &drag.boundary else {
            return;
        };
        let layer = drag.layer;
        let run = drag.run;
        let index = boundary.index;
        let rate = self.sources.original_source().map_or(0, |s| s.sample_rate);
        if let Some(state) = self.layers.sections_result_mut(&layer)
            && state.run == run
            && self.jobs.get(&layer).is_none_or(|j| j.token().is_none())
            && let Some((left, right)) = boundary.original.boundary_limits(index, rate)
            && let Some(output) = state.output.as_mut()
        {
            let _ = Arc::make_mut(output).move_boundary(index, time.clamp(left, right), rate);
            cx.notify();
        }
    }
    pub fn sync_section_boundary(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(selection) = self
            .event_selection()
            .filter(|s| s.layer.kind() == crate::layers::LayerKind::Sections && s.count() == 1)
            && let Some(index) = selection.indices().next()
            && let Some(output) = self
                .layers
                .sections_result(&selection.layer)
                .and_then(|s| s.output.as_ref())
            && let Some(editor) = self.section_editor(selection.layer)
        {
            let value = format!("{:.3}", output.starts[index]);
            editor
                .boundary
                .update(cx, |input, cx| input.set_value(value, window, cx));
        }
    }
    pub fn begin_section_boundary_drag(
        &mut self,
        layer: crate::layers::LayerId,
        index: usize,
        position: gpui_kit::Point<gpui_kit::Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.import.loading
            || self.layer_processing(layer)
            || !self.finish_cue_rename(false, window, cx)
        {
            return;
        }
        let Some((original, run)) = self
            .layers
            .sections_result(&layer)
            .and_then(|s| s.output.clone().map(|o| (o, s.run)))
        else {
            return;
        };
        if index == 0 || index >= original.starts.len() {
            return;
        }
        self.begin_event_drag(layer, position, gpui_kit::Modifiers::default(), window, cx);
        if let Some(drag) = &mut self.event_drag {
            drag.boundary = Some(BoundaryDrag { index, original });
        }
        self.layers.event = Some(crate::annotations::events::EventSelection::single(
            layer, run, index,
        ));
        self.sync_section_boundary(window, cx);
    }
    pub fn move_section_boundary(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(selection) = self.event_selection().filter(|s| s.count() == 1).cloned() else {
            return;
        };
        let Some(state) = self.layers.sections_result_mut(&selection.layer) else {
            return;
        };
        let Some((_, NumericEditor::Sections(editor))) = self
            .editors
            .numeric
            .as_mut()
            .filter(|(id, _)| *id == selection.layer)
        else {
            return;
        };
        if selection.layer.kind() != crate::layers::LayerKind::Sections
            || self
                .jobs
                .get(&selection.layer)
                .is_some_and(|j| j.token().is_some())
            || self.import.loading
            || self.event_drag.is_some()
        {
            return;
        }
        let index = selection.indices().next().unwrap();
        let rate = self.sources.original_source().map_or(0, |s| s.sample_rate);
        let value = editor.boundary.read(cx).value().trim().parse::<f64>();
        let Some(before) = state.output.clone() else {
            return;
        };
        let result = value
            .map_err(|_| "Enter the boundary time in seconds.")
            .and_then(|time| {
                Arc::make_mut(state.output.as_mut().unwrap()).move_boundary(index, time, rate)
            });
        editor.controls.error = result.err().map(str::to_string);
        if result.is_ok() {
            let changed = state.output.as_ref().unwrap().starts != before.starts;
            state.run += 1;
            let run = state.run;
            if changed {
                self.record_result_edit(selection.layer);
            }
            self.layers.event = Some(crate::annotations::events::EventSelection::single(
                selection.layer,
                run,
                index,
            ));
            self.sync_section_boundary(window, cx);
            self.focus.focus(window, cx);
        }
        self.history_changed(cx);
    }
    pub fn merge_section_previous(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(selection) = self.event_selection().filter(|s| s.count() == 1).cloned() else {
            return;
        };
        let Some(state) = self.layers.sections_result_mut(&selection.layer) else {
            return;
        };
        let Some((_, NumericEditor::Sections(editor))) = self
            .editors
            .numeric
            .as_mut()
            .filter(|(id, _)| *id == selection.layer)
        else {
            return;
        };
        if selection.layer.kind() != crate::layers::LayerKind::Sections
            || self
                .jobs
                .get(&selection.layer)
                .is_some_and(|j| j.token().is_some())
            || self.import.loading
            || self.event_drag.is_some()
        {
            return;
        }
        let index = selection.indices().next().unwrap();
        let Some(output) = state.output.as_mut() else {
            return;
        };
        let result = Arc::make_mut(output).merge_previous(index);
        editor.controls.error = result.err().map(str::to_string);
        if result.is_ok() {
            state.run += 1;
            let run = state.run;
            self.record_result_edit(selection.layer);
            self.layers.event = Some(crate::annotations::events::EventSelection::single(
                selection.layer,
                run,
                index - 1,
            ));
            self.sync_section_boundary(window, cx);
            self.focus.focus(window, cx);
        }
        self.history_changed(cx);
    }
}
