//! Logical dependency traversal; primary and secondary inputs share one graph.
use crate::{
    document::settings::Settings,
    layers::{LayerId, LayerKind, Record},
    processing::inputs::Queries,
};
use std::collections::{HashMap, HashSet};

impl Record {
    pub(super) fn secondary_input(&self) -> Option<LayerId> {
        match &self.settings {
            Settings::Detector(c) if self.id.kind() == LayerKind::RegionFilter => c.region_source,
            _ => None,
        }
    }
    pub(super) fn layer_inputs(&self) -> impl Iterator<Item = LayerId> + use<> {
        self.parent.into_iter().chain(self.secondary_input())
    }
}
impl<'a> Queries<'a> {
    pub fn direct_dependents(&self, parent: LayerId) -> impl Iterator<Item = LayerId> + use<'a> {
        self.layers
            .records()
            .iter()
            .filter(move |layer| layer.layer_inputs().any(|input| input == parent))
            .map(|l| l.id)
    }
    pub(super) fn dependent_layers(&self, roots: &[LayerId]) -> HashSet<LayerId> {
        if roots.is_empty() {
            return HashSet::new();
        }
        let mut consumers: HashMap<_, Vec<_>> = HashMap::new();
        for layer in self.layers.records() {
            for input in layer.layer_inputs() {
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
                && let Some(layer) = self.layers.record(id)
            {
                pending.extend(layer.layer_inputs());
            }
        }
        false
    }
    pub fn region_dependent_roots(&self, changed: &[LayerId]) -> Vec<LayerId> {
        self.layers
            .records()
            .iter()
            .filter(|record| {
                record
                    .secondary_input()
                    .is_some_and(|source| changed.contains(&source))
            })
            .map(|r| r.id)
            .collect()
    }
}
