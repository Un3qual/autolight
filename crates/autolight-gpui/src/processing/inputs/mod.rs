//! Resolve audio, curve, event and secondary-region inputs and verify their provenance.
pub(crate) mod audio;
pub(crate) mod branches;
#[cfg(test)]
pub(crate) mod curves;
#[cfg(test)]
pub(crate) mod events;
pub(crate) mod listening;
pub(crate) mod regions;
mod resolve;

pub(crate) use autolight_app::processing::inputs::Queries;
