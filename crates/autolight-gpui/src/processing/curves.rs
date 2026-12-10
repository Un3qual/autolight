//! Full-scan and cached curve work share one numerical request.
mod workspace;
#[cfg(test)]
pub use crate::document::results::curves::CurveAnalysis;
pub(crate) use autolight_app::processing::curves::Request;
