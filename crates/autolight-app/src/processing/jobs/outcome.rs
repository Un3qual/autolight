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
/// A successful stem inference can be accepted before its selected audio is ready.
/// This is a return value, never a second stored job state.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Disposition {
    Finished(Outcome),
    Continuing,
}
impl From<Outcome> for Disposition {
    fn from(outcome: Outcome) -> Self {
        Self::Finished(outcome)
    }
}
impl Disposition {
    /// Preserve existing telemetry: accepted inference is a successful stage,
    /// even when a separate cached mix must finish before source publication.
    pub fn outcome(self) -> Outcome {
        match self {
            Self::Finished(outcome) => outcome,
            Self::Continuing => Outcome::Published,
        }
    }
}
