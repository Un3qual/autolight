use crate::app::workspace::Workspace;
pub use autolight_app::processing::inputs::curves::*;

impl Workspace {
    #[cfg(test)]
    pub fn curve_snapshot(
        &self,
        binding: crate::layers::InputBinding,
    ) -> Result<CurveSnapshot, String> {
        #[cfg(test)]
        {
            self.perf.borrow_mut().signal_snapshot_builds += 1;
        }
        self.input_queries().curve_snapshot(binding)
    }
}

#[cfg(test)]
#[path = "../../tests/processing/inputs/curves.rs"]
mod tests;
