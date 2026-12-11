use super::{Basis, Request};
use crate::layers::LayerId;
use std::sync::Arc;
impl Basis {
    pub fn is_current(&self, v: &crate::processing::inputs::Queries<'_>, id: LayerId) -> bool {
        match self {
            Self::Eq { settings, .. } => v.layers.eq(id) == Some(settings),
            Self::Curve(crate::processing::curves::Request::Energy { features, .. }) => v
                .layers
                .curve_result(&id)
                .and_then(|s| s.output.as_ref())
                .and_then(|o| o.energy())
                .is_some_and(|e| Arc::ptr_eq(features, &e.features)),
            Self::Events { .. } | Self::Curve(_) => true,
            Self::Sections { analysis, .. } => v
                .layers
                .sections_result(&id)
                .and_then(|s| s.output.as_ref())
                .is_some_and(|o| Arc::ptr_eq(analysis.scores.profile(), o.scores.profile())),
        }
    }
}
impl Request {
    pub fn matches_applied(
        &self,
        view: &crate::processing::inputs::Queries<'_>,
        id: LayerId,
    ) -> bool {
        view.computation_current(id)
            && view.computation_recipe(id).is_ok_and(|r| {
                view.layers
                    .record(id)
                    .is_some_and(|node| node.computation.data.matches_recipe(id, &r))
            })
            && view
                .layers
                .record(id)
                .and_then(|r| r.computation.origin.as_ref())
                .is_some_and(|o| {
                    self.origin
                        .as_ref()
                        .is_none_or(|wanted| wanted.equivalent(o))
                })
    }
}
