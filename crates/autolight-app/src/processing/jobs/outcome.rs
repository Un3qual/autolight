//! Processing completion vocabulary; diagnostics observes these terminal outcomes.
use serde::Serialize;
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub enum Outcome {
    Published,
    Failed,
    Cancelled,
    Discarded,
}
impl Outcome {
    pub fn completion(published: bool, cancelled: bool) -> Self {
        if cancelled {
            Self::Cancelled
        } else if published {
            Self::Published
        } else {
            Self::Failed
        }
    }
}
