use crate::{
    app::workspace::Workspace,
    layers::{LayerId, Placement},
};
use gpui_kit::Context;

use crate::processing::graph::invalidation::AuditionInvalidation;

impl Workspace {
    pub fn reparent_layer(
        &mut self,
        id: LayerId,
        at: Placement,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        self.validate_layer_move(id, at)?;
        if self.layers.move_subtree(id, at)?.parent_changed {
            self.invalidate_branch(id, true, cx);
            self.refresh_all_filters(cx);
        }
        self.history_changed(cx);
        Ok(())
    }
    pub fn validate_layer_move(&self, id: LayerId, at: Placement) -> Result<(), String> {
        self.input_queries().validate_layer_move(id, at)
    }
    pub fn invalidate_branch(&mut self, root: LayerId, include_root: bool, cx: &mut Context<Self>) {
        self.invalidate_branch_with_policy(root, include_root, AuditionInvalidation::Fallback, cx);
    }
    pub(crate) fn invalidate_branch_with_policy(
        &mut self,
        root: LayerId,
        include_root: bool,
        policy: AuditionInvalidation,
        cx: &mut Context<Self>,
    ) {
        self.history.changed();
        let ids = self.layers.subtree_ids(root);
        let primary = &ids[usize::from(!include_root)..];
        let secondary = self.input_queries().region_dependent_roots(primary);
        self.invalidate_inputs(primary, &secondary, true, policy, cx);
    }
}
