//! Immutable filter plans and stateful sample processing.

mod plan;
mod processor;

pub use plan::CompiledEq;
pub use processor::Processor;
