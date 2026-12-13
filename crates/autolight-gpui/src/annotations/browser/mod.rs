use crate::{
    annotations::cues::{Cue, CueEditor},
    app::workspace::Workspace,
    layers::{LayerId, LayerKind, Layers},
};
use gpui_kit::{
    App, AppContext, Context, Entity, FocusHandle, Focusable, KeyDownEvent, ScrollStrategy,
    UniformListScrollHandle, Window,
    component::input::{InputEvent, InputState},
};
use std::collections::BTreeSet;

mod ui;
pub(crate) const PANEL_WIDTH: f32 = 288.0;
pub(crate) use ui::{panel, toggle};

gpui_kit::actions!(annotation_browser, [ToggleAnnotationBrowser]);

struct Source {
    id: LayerId,
    name: String,
    renamed: bool,
    editor: CueEditor,
}
#[derive(Clone, Copy)]
struct Entry {
    source: usize,
    cue: usize,
    seconds: f64,
}

pub(crate) struct Browser {
    pub open: bool,
    pub source: Option<crate::processing::inputs::audio::SourceKey>,
    pub query: Entity<InputState>,
    focus: FocusHandle,
    scroll: UniformListScrollHandle,
    layer: Option<LayerId>,
    processor: Option<String>,
    pub menu: Option<&'static str>,
    sources: Vec<Source>,
    cache_valid: bool,
    rows: Vec<Entry>,
    #[cfg(test)]
    row_builds: usize,
    processors: BTreeSet<String>,
    applied: (String, Option<LayerId>, Option<String>),
    selection: Option<(LayerId, u64)>,
    selected_row: Option<usize>,
    total: usize,
}

fn processor(cue: &Cue) -> &str {
    cue.provenance.as_ref().map_or("Manual", |p| &p.processor)
}
impl Browser {
    pub fn new(window: &mut Window, cx: &mut Context<Workspace>) -> Self {
        let query = cx.new(|cx| InputState::new(window, cx).placeholder("Search annotations"));
        cx.subscribe_in(&query, window, |v, _, event, w, cx| match event {
            InputEvent::Change => cx.notify(),
            InputEvent::PressEnter { .. } => {
                v.sync_annotation_browser(cx);
                v.open_annotation_row(0, w, cx);
            }
            _ => {}
        })
        .detach();
        Self {
            open: false,
            source: None,
            query,
            focus: cx.focus_handle(),
            scroll: UniformListScrollHandle::new(),
            layer: None,
            processor: None,
            menu: None,
            sources: Vec::new(),
            cache_valid: false,
            rows: Vec::new(),
            #[cfg(test)]
            row_builds: 0,
            processors: BTreeSet::new(),
            applied: Default::default(),
            selection: None,
            selected_row: None,
            total: 0,
        }
    }
    pub fn search_focused(&self, window: &Window, cx: &App) -> bool {
        self.query.read(cx).focus_handle(cx).is_focused(window)
    }
    pub fn reset(&mut self, window: &mut Window, cx: &mut Context<Workspace>) {
        self.layer = None;
        self.processor = None;
        self.menu = None;
        self.sources.clear();
        self.cache_valid = false;
        self.rows = Vec::new();
        self.total = 0;
        self.processors.clear();
        self.selection = None;
        self.selected_row = None;
        self.query.update(cx, |s, cx| s.set_value("", window, cx));
    }
    fn sync(&mut self, layers: &Layers, cx: &App) {
        let current = || {
            layers
                .records()
                .iter()
                .filter_map(|r| r.cues.as_deref().map(|editor| (r, editor)))
        };
        let mut previous = self.sources.iter();
        let same = self.cache_valid
            && current().all(|(r, editor)| {
                previous.next().is_some_and(|old| {
                    r.id == old.id
                        && r.name.as_deref() == old.renamed.then_some(old.name.as_str())
                        && editor.shares_items(&old.editor)
                })
            })
            && previous.next().is_none();
        if !same {
            self.cache_valid = true;
            // Arc snapshots keep identity valid across undo and allocator address reuse.
            self.sources = current()
                .map(|(r, editor)| Source {
                    id: r.id,
                    name: r.name.clone().unwrap_or_else(|| r.id.label()),
                    renamed: r.name.is_some(),
                    editor: editor.fork(),
                })
                .collect();
            self.total = self.sources.iter().map(|s| s.editor.items().len()).sum();
            self.processors = self
                .sources
                .iter()
                .flat_map(|s| s.editor.items())
                .map(|c| processor(c).to_owned())
                .collect();
            if self
                .layer
                .is_some_and(|id| !self.sources.iter().any(|s| s.id == id))
            {
                self.layer = None;
            }
            if self
                .processor
                .as_ref()
                .is_some_and(|p| !self.processors.contains(p))
            {
                self.processor = None;
            }
        }
        let key = (
            self.query.read(cx).value().trim().to_lowercase(),
            self.layer,
            self.processor.clone(),
        );
        let changed = !same || key != self.applied;
        if changed {
            #[cfg(test)]
            {
                self.row_builds += 1;
            }
            let mut rows = Vec::new();
            for (source, s) in self.sources.iter().enumerate() {
                if self.layer.is_some_and(|id| id != s.id) {
                    continue;
                }
                for (cue, c) in s.editor.items().iter().enumerate() {
                    if self.processor.as_ref().is_some_and(|p| p != processor(c))
                        || (!key.0.is_empty() && !c.name.to_lowercase().contains(&key.0))
                    {
                        continue;
                    }
                    rows.push(Entry {
                        source,
                        cue,
                        seconds: s.editor.seconds(c.start_frame),
                    });
                }
            }
            // Stable ties retain layer order, then the cue's original insertion order.
            rows.sort_by(|a, b| a.seconds.total_cmp(&b.seconds));
            self.rows = rows;
            self.applied = key;
            self.scroll.scroll_to_item(0, ScrollStrategy::Top);
        }
        let selection = (layers.selected.kind() == LayerKind::Annotations)
            .then(|| {
                layers
                    .annotation_target()
                    .zip(layers.active_cues()?.selected_id())
            })
            .flatten();
        if changed || self.selection != selection {
            self.selected_row = self.selected_index(selection);
            if let Some(i) = self.selected_row {
                self.scroll.scroll_to_item(i, ScrollStrategy::Nearest);
            }
            self.selection = selection;
        }
    }
    fn target(&self, index: usize) -> Option<(LayerId, u64)> {
        let entry = self.rows.get(index)?;
        let source = self.sources.get(entry.source)?;
        Some((source.id, source.editor.items().get(entry.cue)?.id))
    }
    fn selected_index(&self, selection: Option<(LayerId, u64)>) -> Option<usize> {
        self.rows
            .iter()
            .enumerate()
            .find_map(|(i, _)| (self.target(i) == selection).then_some(i))
    }
    fn neighbor(&self, forward: bool) -> Option<usize> {
        if self.rows.is_empty() {
            return None;
        }
        match self.selected_row {
            Some(i) if forward => (i + 1 < self.rows.len()).then_some(i + 1),
            Some(i) => i.checked_sub(1),
            None => Some(if forward { 0 } else { self.rows.len() - 1 }),
        }
    }
}

impl Workspace {
    pub(crate) fn sync_annotation_browser(&mut self, cx: &App) {
        // Retain the pre-drag Arc until mouse-up so sidebar snapshots do not force
        // a full cue-vector copy on every timeline mouse move.
        if self.cue_gesture_active() {
            return;
        }
        self.annotation_browser.sync(&self.layers, cx);
    }
    pub(crate) fn toggle_annotation_browser(
        &mut self,
        _: &ToggleAnnotationBrowser,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.sources.original_source().is_none() {
            return;
        }
        self.resizing_rail = false;
        self.annotation_browser.open = !self.annotation_browser.open;
        self.annotation_browser.menu = None;
        if self.annotation_browser.open {
            self.sync_annotation_browser(cx);
            self.annotation_browser
                .query
                .update(cx, |q, cx| q.focus(window, cx));
        } else {
            self.annotation_browser.sources.clear();
            self.annotation_browser.cache_valid = false;
            self.annotation_browser.rows = Vec::new();
            self.focus.focus(window, cx);
        }
        cx.notify();
    }
    fn open_annotation_row(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some((layer, id)) = self.annotation_browser.target(index) else {
            return;
        };
        self.open_annotation(layer, id, window, cx);
    }
    fn open_annotation(
        &mut self,
        layer: LayerId,
        id: u64,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.import.loading
            || !self.finish_layer_rename(false, window, cx)
            || !self.finish_cue_rename(false, window, cx)
            || !self.layers.records().iter().any(|l| l.id == layer)
            || !self
                .layers
                .cue(layer)
                .is_some_and(|c| c.items().iter().any(|c| c.id == id))
        {
            return;
        }
        self.select_layer(layer, window, cx);
        self.record_history(cx);
        self.layers.reveal(layer);
        self.history.reveal_layer(layer);
        let Some(editor) = self.layers.cue_mut(layer) else {
            return;
        };
        editor.select(id);
        let Some(cue) = editor.selected() else {
            return;
        };
        let seconds = editor.seconds(cue.start_frame);
        self.follow_playback = false;
        self.viewport.follow(seconds, self.width());
        self.preview_seconds = seconds;
        self.playback.seek(seconds);
        if self.playback.desired().source.is_some() {
            self.monitor_audio(cx);
        }
        self.sync_annotation_browser(cx);
        if let Some(index) = self.annotation_browser.selected_row {
            self.annotation_browser
                .scroll
                .scroll_to_item(index, ScrollStrategy::Nearest);
        }
        self.annotation_browser.focus.focus(window, cx);
        cx.notify();
    }
    fn step_annotation(&mut self, forward: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.sync_annotation_browser(cx);
        if let Some(index) = self.annotation_browser.neighbor(forward) {
            self.open_annotation_row(index, window, cx);
        }
    }
    fn annotation_key(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.annotation_browser.focus.is_focused(window)
            && event.keystroke.modifiers == Default::default()
        {
            match event.keystroke.key.as_str() {
                "up" | "down" => self.step_annotation(event.keystroke.key == "down", window, cx),
                _ => return,
            }
            cx.stop_propagation();
        }
    }
}

#[cfg(test)]
#[path = "../../tests/annotations/annotation_browser.rs"]
mod tests;
