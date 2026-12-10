//! Native history observation and ordered restoration/repair.
mod restore;
mod workspace;
pub use crate::document::history::History;

#[cfg(test)]
#[path = "../../tests/app/document_ownership.rs"]
mod document_ownership_tests;

#[cfg(test)]
#[path = "../../tests/app/architecture_probe.rs"]
mod architecture_probe;
