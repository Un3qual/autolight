//! Authoritative worker and queue transitions; native executors remain adapters.
mod outcome;
pub mod state;
pub use outcome::{Disposition, Outcome};
pub use state::{Job, Jobs};
