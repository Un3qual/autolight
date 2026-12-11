//! Authoritative worker and queue transitions; native executors remain adapters.
mod outcome;
mod publication;
pub use publication::{Completion, Output};
pub mod state;
pub use outcome::{Disposition, Outcome};
pub use state::{Job, Jobs};
