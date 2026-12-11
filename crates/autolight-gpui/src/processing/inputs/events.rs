use crate::{app::workspace::Workspace, layers::InputBinding};
pub use autolight_app::processing::inputs::events::*;

impl Workspace {
    pub fn event_snapshot(&self, binding: InputBinding) -> Result<EventSnapshot, String> {
        self.perf.borrow_mut().signal_snapshot_builds += 1;
        self.input_queries().event_snapshot(binding)
    }
}
