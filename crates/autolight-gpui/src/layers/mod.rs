pub(crate) mod activity;
pub(crate) mod drag;
pub(crate) mod edit;
pub(crate) mod inspector;
mod layout;
pub(crate) mod lifecycle;
pub(crate) mod menu;
pub(crate) mod name;
pub(crate) mod panel;
pub(crate) mod row_chrome;
pub(crate) mod scroll;
mod selection;
pub(crate) mod settings;

pub use crate::document::layers::Layers;
pub use crate::document::layers::{InputBinding, Layer, LayerId, LayerKind, Placement, SignalType};
pub(crate) use layout::LayerLayout;
pub(crate) use layout::RULER_HEIGHT;
pub use layout::{Row, visible_events};

#[cfg(test)]
#[path = "../tests/layers/layers.rs"]
mod tests;
