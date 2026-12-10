//! Ordinary curve producers sharing scheduling, history and downstream detectors.
pub(crate) mod ui;
use crate::{app::workspace::Workspace, layers::LayerId};
pub use autolight_analysis::signal_descriptors::BalanceBand;
#[cfg(test)]
pub use autolight_analysis::signal_descriptors::BalanceConfig;
use gpui_kit::Context;

pub use crate::document::results::descriptors::Basis;
pub use crate::document::settings::descriptors::Settings;

#[cfg(test)]
#[path = "../../tests/processing/signal_descriptors.rs"]
mod tests;

impl Workspace {
    pub fn analyze_descriptor(&mut self, id: LayerId, cx: &mut Context<Self>) {
        if id.kind().is_descriptor() {
            self.analyze_curve(id, None, cx);
        }
    }
    pub fn cancel_descriptor(&mut self, id: LayerId, cx: &mut Context<Self>) {
        self.cancel_curve(id, cx);
    }
}
