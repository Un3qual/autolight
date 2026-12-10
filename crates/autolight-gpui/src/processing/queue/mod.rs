//! Latest-intent scheduling for cached analysis and deferred audio renders.
mod demand;
mod publication;
mod workspace;
pub(crate) use autolight_app::processing::queue::{Basis, Dispatch, Intent, Output, Request};
#[cfg(test)]
#[path = "../../tests/processing/live_analysis/mod.rs"]
mod tests;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Submission {
    LiveEdit,
    ExplicitAnalysis,
}
pub(crate) enum EqSubmission {
    Reused,
    ApplyEdit,
}
