//! Native submission delegates to the same validated borrowed demand as capture.
use crate::{app::workspace::Workspace, layers::LayerId};
pub(super) use autolight_app::processing::queue::demand::Demand;
impl Workspace {
    pub(super) fn live_demand(&self, id: LayerId) -> Result<Option<Demand<'_>>, String> {
        self.input_queries().live_demand(id)
    }
}
