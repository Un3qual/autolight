use super::{InputBinding, Layer, LayerId, LayerKind, Placement, SignalType};
use crate::document::selection::EventSelection;
use std::collections::{HashMap, HashSet};

/// Input-binding effect of a successful subtree move.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MoveEffect {
    /// False for both sibling reorders and no-ops; neither changes the input revision.
    pub parent_changed: bool,
}

#[derive(Clone)]
pub struct Layers {
    #[cfg(any(test, feature = "test-support"))]
    pub row_builds: std::cell::Cell<usize>,
    pub(super) items: Vec<super::Record>,
    pub selected: LayerId,
    pub event: Option<EventSelection>,
    next_instance: u64,
    pub(super) annotation_layer: Option<LayerId>,
}
impl Default for Layers {
    fn default() -> Self {
        Self::from_initial([(LayerId::Audio, None), (LayerId::Annotations, None)])
    }
}
impl Layers {
    fn from_initial(headers: impl IntoIterator<Item = (LayerId, Option<LayerId>)>) -> Self {
        Self {
            #[cfg(any(test, feature = "test-support"))]
            row_builds: Default::default(),
            items: headers
                .into_iter()
                .map(|(id, parent)| {
                    super::Record::new(Layer {
                        id,
                        parent,
                        input_revision: 0,
                        color: id.color(),
                        visible: true,
                        collapsed: false,
                        height: None,
                    })
                })
                .collect(),
            selected: LayerId::Annotations,
            event: None,
            next_instance: 1,
            annotation_layer: Some(LayerId::Annotations),
        }
    }

    /// Populated project for processing and layout tests.
    #[cfg(any(test, feature = "test-support"))]
    pub fn with_analysis() -> Self {
        Self::from_initial([
            (LayerId::Audio, None),
            (LayerId::Beats, Some(LayerId::Audio)),
            (LayerId::Downbeats, Some(LayerId::Audio)),
            (LayerId::OnsetStrength, Some(LayerId::Audio)),
            (LayerId::Events, Some(LayerId::OnsetStrength)),
            (LayerId::Energy, Some(LayerId::Audio)),
            (LayerId::Changes, Some(LayerId::Energy)),
            (LayerId::Sections, Some(LayerId::Audio)),
            (LayerId::Annotations, None),
        ])
    }

    pub fn same_document(&self, other: &Self) -> bool {
        self.items == other.items
    }
    pub(crate) fn restore_document(&mut self, saved: &Self) -> Self {
        let selected = self.selected;
        let annotation_layer = self.annotation_layer;
        let event = self.event.take();
        let next_instance = self.next_instance.max(saved.next_instance);
        let mut restored = saved.clone();
        for layer in &mut restored.items {
            if let Some(c) = &mut layer.cues {
                c.restore_navigation(self.cue(layer.header.id));
            }
        }
        let previous = std::mem::replace(self, restored);
        self.next_instance = next_instance;
        self.annotation_layer = annotation_layer;
        if self.items.iter().any(|l| l.id == selected) {
            self.selected = selected;
        }
        self.event = event;
        previous
    }
    pub fn name(&self, id: LayerId) -> String {
        self.record(id)
            .and_then(|r| r.name.clone())
            .unwrap_or_else(|| id.label())
    }
    pub fn rename(&mut self, id: LayerId, name: &str) -> Result<(), &'static str> {
        let record = self.record_mut(id).ok_or("Layer no longer exists")?;
        let name = name.trim();
        if name.is_empty() || name.chars().any(char::is_control) || name.chars().count() > 120 {
            return Err("Use a name of 1–120 characters on one line");
        }
        if name == id.label() {
            record.name = None;
        } else {
            record.name = Some(name.to_owned());
        }
        Ok(())
    }
    fn allocate_id(&mut self, kind: LayerKind) -> LayerId {
        let id = LayerId::new(kind, self.next_instance);
        self.next_instance += 1;
        id
    }
    fn new_layer(&mut self, kind: LayerKind, parent: Option<LayerId>) -> super::Record {
        let id = self.allocate_id(kind);
        super::Record::new(Layer {
            id,
            parent,
            input_revision: 0,
            color: id.color(),
            visible: true,
            collapsed: false,
            height: None,
        })
    }
    pub fn add(&mut self, kind: LayerKind) -> Result<LayerId, String> {
        let parent = if kind.input_type() == Some(SignalType::Audio) {
            Some(
                self.items
                    .iter()
                    .find(|l| l.id.kind() == LayerKind::Audio)
                    .ok_or("Add an Original audio layer first")?
                    .id,
            )
        } else {
            None
        };
        self.insert(
            kind,
            Placement {
                parent,
                before: None,
            },
        )
        .map_err(str::to_owned)
    }
    fn placement_index(&self, kind: LayerKind, at: Placement) -> Result<usize, &'static str> {
        let parent = at
            .parent
            .map(|id| {
                self.items
                    .iter()
                    .position(|l| l.id == id)
                    .ok_or("Parent layer no longer exists")
            })
            .transpose()?;
        if !kind.accepts_parent(at.parent.map(LayerId::kind)) {
            return Err(kind.parent_error());
        }
        if let Some(before) = at.before {
            let i = self
                .items
                .iter()
                .position(|l| l.id == before)
                .ok_or("Target layer no longer exists")?;
            if self.items[i].parent != at.parent {
                return Err("The insertion target must be a sibling");
            }
            Ok(i)
        } else if let Some(start) = parent {
            Ok(self.subtree_end(start))
        } else {
            Ok(self.items.len())
        }
    }
    pub fn insert(&mut self, kind: LayerKind, at: Placement) -> Result<LayerId, &'static str> {
        let index = self.placement_index(kind, at)?;
        let mut layer = self.new_layer(kind, at.parent);
        // Keep stable job identities independent of the visible name.
        if !self.items.iter().any(|r| r.id.kind() == kind) {
            layer.name = Some(kind.title().into());
        }
        let id = layer.id;
        self.items.insert(index, layer);
        Ok(id)
    }
    fn subtree_range(&self, id: LayerId) -> Option<std::ops::Range<usize>> {
        let start = self.items.iter().position(|l| l.id == id)?;
        Some(start..self.subtree_end(start))
    }
    fn subtree_end(&self, start: usize) -> usize {
        let mut members = HashSet::from([self.items[start].id]);
        let mut end = start + 1;
        while let Some(layer) = self.items.get(end) {
            if !layer.parent.is_some_and(|p| members.contains(&p)) {
                break;
            }
            members.insert(layer.id);
            end += 1;
        }
        end
    }
    pub fn subtree_ids(&self, id: LayerId) -> Vec<LayerId> {
        self.subtree_range(id)
            .map_or_else(Vec::new, |r| self.items[r].iter().map(|l| l.id).collect())
    }
    pub fn binding(&self, id: LayerId) -> Option<InputBinding> {
        Some(self.record(id)?.binding())
    }
    pub fn validate_move(&self, id: LayerId, at: Placement) -> Result<(), &'static str> {
        self.move_indices(id, at).map(|_| ())
    }
    fn move_indices(
        &self,
        id: LayerId,
        at: Placement,
    ) -> Result<(std::ops::Range<usize>, usize), &'static str> {
        let range = self.subtree_range(id).ok_or("Layer no longer exists")?;
        if at
            .parent
            .is_some_and(|p| self.items[range.clone()].iter().any(|l| l.id == p))
        {
            return Err("A layer cannot be placed inside itself or its descendants");
        }
        let target = self.placement_index(id.kind(), at)?;
        if self.items[range.start].parent != at.parent
            && self.items[range.start].input_revision == u64::MAX
        {
            return Err("Layer input revision exhausted");
        }
        Ok((range, target))
    }

    /// Project the drop and reveal its ancestors using only copyable layout data.
    pub fn preview_move(
        &self,
        id: LayerId,
        at: Placement,
    ) -> Result<Vec<(Layer, usize)>, &'static str> {
        let (range, target) = self.move_indices(id, at)?;
        let mut headers: Vec<_> = self.items.iter().map(|r| r.header).collect();
        if headers[range.start].parent != at.parent {
            headers[range.start].parent = at.parent;
            headers[range.start].input_revision += 1;
        }
        rotate_branch(&mut headers, range, target);
        let mut reveal = at.parent;
        for layer in headers.iter_mut().rev() {
            if reveal.is_none() {
                break;
            }
            if Some(layer.id) == reveal {
                layer.visible = true;
                layer.collapsed = false;
                reveal = layer.parent;
            }
        }
        Ok(Self::visible_headers(headers))
    }

    pub fn move_subtree(&mut self, id: LayerId, at: Placement) -> Result<MoveEffect, &'static str> {
        let (range, target) = self.move_indices(id, at)?;
        if at.before == Some(id) {
            return Ok(MoveEffect {
                parent_changed: false,
            });
        }
        let parent_changed = self.items[range.start].parent != at.parent;
        self.items[range.start].header.parent = at.parent;
        if parent_changed {
            self.items[range.start].header.input_revision += 1;
        }
        rotate_branch(&mut self.items, range, target);
        Ok(MoveEffect { parent_changed })
    }
    #[cfg(any(test, feature = "test-support"))]
    pub fn duplicate(&mut self, id: LayerId) -> Option<LayerId> {
        self.duplicate_subtree(id)
            .ok()
            .and_then(|pairs| pairs.first().map(|p| p.1))
    }
    pub fn duplicate_subtree(
        &mut self,
        id: LayerId,
    ) -> Result<Vec<(LayerId, LayerId)>, &'static str> {
        let range = self.subtree_range(id).ok_or("Layer no longer exists")?;
        let mut copies = self.items[range.clone()].to_vec();
        let mut remap = HashMap::new();
        let mut pairs = Vec::with_capacity(copies.len());
        for layer in &mut copies {
            if let Some(cues) = &mut layer.cues {
                **cues = cues.fork();
            }
            let old = layer.id;
            layer.header.id = self.allocate_id(old.kind());
            if layer.name.as_deref() == Some(old.title()) {
                layer.name = None;
            }
            if let Some(parent) = layer.parent.and_then(|p| remap.get(&p).copied()) {
                layer.header.parent = Some(parent);
                // Retained results carry the old binding revision. Keep later moves
                // above it, even if this copy returns to its original parent.
            }
            remap.insert(old, layer.id);
            pairs.push((old, layer.id));
        }
        copies[0].header.visible = true;
        copies[0].header.collapsed = false;
        self.items.splice(range.end..range.end, copies);
        Ok(pairs)
    }
    #[cfg(any(test, feature = "test-support"))]
    pub fn remove(&mut self, id: LayerId) {
        self.remove_subtree(id);
    }
    pub fn remove_subtree(&mut self, id: LayerId) -> Vec<LayerId> {
        let Some(range) = self.subtree_range(id) else {
            return Vec::new();
        };
        let parent = self.items[range.start].parent;
        let next = range.start;
        let removed: Vec<_> = self.items.drain(range).map(|l| l.id).collect();
        if removed.contains(&self.selected) {
            self.selected = parent
                .or_else(|| {
                    self.items
                        .get(next)
                        .or_else(|| self.items.last())
                        .map(|l| l.id)
                })
                .unwrap_or(LayerId::Annotations);
        }
        if self
            .event
            .as_ref()
            .is_some_and(|s| removed.contains(&s.layer))
        {
            self.event = None;
        }
        removed
    }
    pub fn visible_layers(&self) -> Vec<(Layer, usize)> {
        Self::visible_headers(self.items.iter().map(|r| r.header))
    }
    fn visible_headers(headers: impl IntoIterator<Item = Layer>) -> Vec<(Layer, usize)> {
        let mut ancestors: Vec<(LayerId, bool)> = Vec::new();
        let mut visible = Vec::new();
        for layer in headers {
            while ancestors.last().map(|p| p.0) != layer.parent {
                if ancestors.pop().is_none() {
                    break;
                }
            }
            let hidden = ancestors.last().is_some_and(|p| p.1) || !layer.visible;
            if !hidden {
                visible.push((layer, ancestors.len()));
            }
            ancestors.push((layer.id, hidden || layer.collapsed));
        }
        visible
    }
    pub fn expanded(&self, id: LayerId) -> bool {
        self.visible_layers()
            .iter()
            .any(|(l, _)| l.id == id && !l.collapsed)
    }
    pub fn reveal(&mut self, id: LayerId) {
        let mut next = Some(id);
        while let Some(id) = next {
            let Some(layer) = self.items.iter_mut().find(|l| l.id == id) else {
                break;
            };
            layer.header.visible = true;
            layer.header.collapsed = false;
            next = layer.parent;
        }
    }
    #[cfg(any(test, feature = "test-support"))]
    pub fn reveal_annotations(&mut self) {
        self.selected = LayerId::Annotations;
        self.event = None;
        self.reveal(LayerId::Annotations);
    }
    pub fn move_selected(&mut self, direction: isize) {
        let Some(binding) = self.binding(self.selected) else {
            return;
        };
        let siblings: Vec<_> = self
            .items
            .iter()
            .filter(|l| l.parent == binding.parent)
            .map(|l| l.id)
            .collect();
        let Some(index) = siblings.iter().position(|id| *id == self.selected) else {
            return;
        };
        let target = index
            .saturating_add_signed(direction)
            .min(siblings.len() - 1);
        let before = if target <= index {
            Some(siblings[target])
        } else {
            siblings.get(target + 1).copied()
        };
        let _ = self.move_subtree(
            self.selected,
            Placement {
                parent: binding.parent,
                before,
            },
        );
    }
    #[cfg(any(test, feature = "test-support"))]
    pub fn move_before(&mut self, id: LayerId, before: Option<LayerId>) {
        let Some(binding) = self.binding(id) else {
            return;
        };
        let _ = self.move_subtree(
            id,
            Placement {
                parent: binding.parent,
                before,
            },
        );
    }
}

fn rotate_branch<T>(items: &mut [T], range: std::ops::Range<usize>, target: usize) {
    if target >= range.end {
        items[range.start..target].rotate_left(range.len());
    } else if target < range.start {
        items[target..range.end].rotate_right(range.len());
    }
}
