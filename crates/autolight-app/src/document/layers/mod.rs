//! Layer headers, authored records and tree operations; runtime effects are adapters.
mod edits;
mod record;
mod tree;
mod types;
pub use record::Record;
pub use tree::{Layers, MoveEffect};
pub use types::{InputBinding, Layer, LayerId, LayerKind, Placement, SignalType};

#[cfg(test)]
#[path = "../../tests/document/layers.rs"]
mod tests;
