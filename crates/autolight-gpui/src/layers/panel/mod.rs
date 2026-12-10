//! Layer rail composition.
mod rail;
mod rows;
pub(crate) use rows::Rows;

pub(crate) use rail::{RAIL_WIDTH, rail, rail_row};
