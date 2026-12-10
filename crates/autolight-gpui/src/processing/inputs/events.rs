use crate::{app::workspace::Workspace, layers::InputBinding};
pub use autolight_app::processing::inputs::events::*;

impl Workspace {
    #[cfg(test)]
    pub fn event_snapshot(&self, binding: InputBinding) -> Result<EventSnapshot, String> {
        #[cfg(test)]
        {
            self.perf.borrow_mut().signal_snapshot_builds += 1;
        }
        self.input_queries().event_snapshot(binding)
    }
    pub(crate) fn event_parent(&self, binding: InputBinding) -> Result<EventParent<'_>, String> {
        self.input_queries().event_parent(binding)
    }
}
