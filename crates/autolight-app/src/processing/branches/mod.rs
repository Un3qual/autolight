//! Semantic branch edits over the authored tree, completed results and runtime leases.
mod duplicate;
mod placement;
pub use duplicate::{duplicate_branch, install_layer};

#[cfg(test)]
#[path = "../../tests/processing/branches.rs"]
mod tests;
