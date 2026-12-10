mod features;
pub(crate) mod ui;
use crate::{app::workspace::Workspace, layers::LayerId};
pub use autolight_analysis::energy_detection::methods;
pub(crate) use features::load as load_features;
use gpui_kit::{Context, Window};
use std::sync::atomic::{AtomicBool, Ordering};

#[cfg(test)]
pub use crate::processing::curves::CurveAnalysis as EnergyAnalysis;
fn check_cancel(cancel: &AtomicBool) -> Result<(), String> {
    if cancel.load(Ordering::Relaxed) {
        Err("Energy analysis cancelled.".into())
    } else {
        Ok(())
    }
}

impl Workspace {
    pub fn analyze_energy(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let id = self.layers.selected;
        if id.is_energy() {
            self.analyze_curve(id, Some(window), cx);
        }
    }
    pub fn cancel_energy(&mut self, id: LayerId, cx: &mut Context<Self>) {
        self.cancel_curve(id, cx);
    }
}
