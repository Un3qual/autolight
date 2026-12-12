//! Layer rail composition.
mod rail;
mod rows;
pub(crate) use rail::{rail, rail_row};
pub(crate) use rows::Rows;

pub(crate) const DEFAULT_WIDTH: f32 = 212.0;

/// Leave enough room for the timeline while both side panels are open.
pub(crate) fn space_beside_browser(window: &gpui_kit::Window) -> f32 {
    f32::from(window.viewport_size().width) - crate::annotations::browser::PANEL_WIDTH - 480.0
}
