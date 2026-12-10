//! Chronological snapshot policy over the document, independent of native editing state.
use super::{
    layers::{LayerId, Layers},
    provenance::audio::SourceKey,
};
use autolight_analysis::beat_grid::BeatGrid;
use std::{collections::VecDeque, sync::Arc};

const LIMIT: usize = 100;

#[derive(Clone, Copy, PartialEq)]
pub struct Options {
    pub grid: BeatGrid,
    pub snap_enabled: bool,
    pub default_theme: &'static str,
}
pub struct Snapshot {
    pub layers: Layers,
    pub options: Options,
}
/// Owns the target and previous checkpoint until synchronous application repair finishes.
/// No second document copy is made when moving between the history stacks.
pub struct Step {
    pub target: Snapshot,
    previous: Snapshot,
    redo: bool,
}
#[derive(Default)]
pub struct History {
    #[cfg(any(test, feature = "test-support"))]
    pub option_captures: std::cell::Cell<usize>,
    #[cfg(any(test, feature = "test-support"))]
    pub reconciliations: std::cell::Cell<usize>,
    pending: bool,
    catalog_revision: u64,
    current: Option<Snapshot>,
    undo: VecDeque<Snapshot>,
    redo: Vec<Snapshot>,
    source: Option<SourceKey>,
}
impl History {
    pub fn changed(&mut self) {
        self.pending = true;
    }
    pub fn needs_record(&self, catalog_revision: u64) -> bool {
        self.pending || self.current.is_none() || self.catalog_revision != catalog_revision
    }
    pub fn capture(&self, layers: &Layers, options: Options) -> Snapshot {
        #[cfg(any(test, feature = "test-support"))]
        self.option_captures.set(self.option_captures.get() + 1);
        Snapshot {
            layers: layers.clone(),
            options,
        }
    }
    /// The adapter skips loading imports and supplies whether a native edit is in progress.
    pub fn record(
        &mut self,
        layers: &Layers,
        options: Options,
        source: Option<SourceKey>,
        catalog_revision: u64,
        editing: bool,
    ) {
        if source != self.source {
            self.clear();
            self.source = source;
        }
        if editing {
            return;
        }
        self.pending = false;
        self.catalog_revision = catalog_revision;
        let changed = self
            .current
            .as_ref()
            .is_some_and(|saved| !layers.same_document(&saved.layers) || options != saved.options);
        if changed || self.current.is_none() {
            let next = self.capture(layers, options);
            if let Some(previous) = self.current.replace(next) {
                if self.undo.len() == LIMIT {
                    self.undo.pop_front();
                }
                self.undo.push_back(previous);
                self.redo.clear();
            }
        } else if let Some(saved) = self.current.as_mut() {
            // Automatic completion updates retained handles without a user-visible step.
            saved.layers.refresh_completed_from(layers);
        }
    }
    /// Called after recording any finished edit, before synchronous model restoration.
    pub fn begin_step(&mut self, redo: bool) -> Option<Step> {
        self.current.as_ref()?;
        let target = if redo {
            self.redo.pop()
        } else {
            self.undo.pop_back()
        }?;
        let previous = self.current.take()?;
        Some(Step {
            target,
            previous,
            redo,
        })
    }
    /// Capture after model reconciliation and adapter repair, preserving their completed handles.
    pub fn finish_step(&mut self, step: Step, restored: Snapshot) {
        self.current = Some(restored);
        if step.redo {
            self.undo.push_back(step.previous);
        } else {
            self.redo.push(step.previous);
        }
    }
    pub fn stem_sets(
        &self,
    ) -> impl Iterator<Item = &Arc<autolight_models::stem_separation::StemSet>> {
        self.current
            .iter()
            .chain(&self.undo)
            .chain(&self.redo)
            .flat_map(|s| {
                s.layers
                    .records()
                    .iter()
                    .filter_map(|r| match &r.computation.data {
                        super::results::ResultData::Audio(a) => a.set.as_deref(),
                        _ => None,
                    })
            })
    }
    /// Navigation reveals existing rows without adding a document edit or clearing redo.
    pub fn reveal_layer(&mut self, id: LayerId) {
        if let Some(saved) = self.current.as_mut() {
            saved.layers.reveal(id);
        }
    }
    pub fn step_counts(&self) -> (usize, usize) {
        (self.undo.len(), self.redo.len())
    }
    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }
    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }
    pub fn clear(&mut self) {
        self.current = None;
        self.undo.clear();
        self.redo.clear();
    }
}
