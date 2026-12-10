//! Logical dependency traversal; primary and secondary inputs share one graph.
use crate::{
    layers::{Layer, LayerId, LayerKind},
    processing::inputs::Queries,
};
use std::collections::{HashMap, HashSet};

impl<'a> Queries<'a> {
    pub(super) fn secondary_input(&self, id: LayerId) -> Option<LayerId> {
        (id.kind() == LayerKind::RegionFilter)
            .then(|| self.layers.detector(id).and_then(|e| e.region_source))
            .flatten()
    }
    pub(crate) fn layer_inputs(&self, layer: &Layer) -> impl Iterator<Item = LayerId> + use<> {
        layer
            .parent
            .into_iter()
            .chain(self.secondary_input(layer.id))
    }
    pub fn direct_dependents(&self, parent: LayerId) -> impl Iterator<Item = LayerId> + use<'a> {
        let queries = *self;
        self.layers
            .records()
            .iter()
            .filter(move |layer| queries.layer_inputs(layer).any(|input| input == parent))
            .map(|l| l.id)
    }
    pub(super) fn dependent_layers(&self, roots: &[LayerId]) -> HashSet<LayerId> {
        if roots.is_empty() {
            return HashSet::new();
        }
        let mut consumers: HashMap<_, Vec<_>> = HashMap::new();
        for layer in self.layers.records() {
            for input in self.layer_inputs(layer) {
                consumers.entry(input).or_default().push(layer.id);
            }
        }
        let mut pending = roots.to_vec();
        let mut visited = HashSet::new();
        while let Some(id) = pending.pop() {
            if visited.insert(id)
                && let Some(children) = consumers.get(&id)
            {
                pending.extend(children);
            }
        }
        visited
    }
    pub fn layer_depends_on(&self, layer: LayerId, target: LayerId) -> bool {
        let mut pending = vec![layer];
        let mut visited = HashSet::new();
        while let Some(id) = pending.pop() {
            if id == target {
                return true;
            }
            if visited.insert(id)
                && let Some(layer) = self.layers.records().iter().find(|l| l.id == id)
            {
                pending.extend(self.layer_inputs(layer));
            }
        }
        false
    }
    pub fn region_dependent_roots(&self, changed: &[LayerId]) -> Vec<LayerId> {
        self.layers
            .records()
            .iter()
            .map(|l| l.id)
            .filter(|&id| {
                self.secondary_input(id)
                    .is_some_and(|source| changed.contains(&source))
            })
            .collect()
    }
}
