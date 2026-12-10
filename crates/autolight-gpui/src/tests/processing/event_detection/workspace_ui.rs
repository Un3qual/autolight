//! Mounted event-pipeline editors, timeline interaction and heard-clock integration.
//! Workspace attaches these suites to retain access to its private transport seam.
#[path = "beat_filter/ui.rs"]
mod beat_filter;
#[path = "changes/ui.rs"]
mod changes;
#[path = "events/ui.rs"]
mod events;
#[path = "regions/ui.rs"]
pub(crate) mod regions;
