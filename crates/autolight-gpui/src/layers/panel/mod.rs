//! Layer rail composition.
pub(crate) const DEFAULT_WIDTH: f32 = 212.0;
mod rail;
mod rows;
pub(crate) use rows::Rows;

pub(crate) use rail::{rail, rail_row};
