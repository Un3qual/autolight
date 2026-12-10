//! Native graph adapters; all logical policy belongs to autolight-app.
use crate::{app::workspace::Workspace, layers::LayerId};
use std::sync::Arc;
mod workspace;
pub(crate) use autolight_app::processing::graph::{
    Change, Origin, Recipe, invalidation, reconcile, restore,
};
impl Workspace {
    pub(crate) fn computation_recipe(&self, id: LayerId) -> Result<Recipe, String> {
        self.input_queries().computation_recipe(id)
    }
    pub(crate) fn computation_origin(&self, id: LayerId) -> Result<Arc<Origin>, String> {
        self.input_queries().computation_origin(id)
    }
    pub(crate) fn begin_job_for_input(
        &mut self,
        id: LayerId,
        input: &crate::processing::inputs::audio::InputSnapshot,
    ) -> Option<Arc<std::sync::atomic::AtomicBool>> {
        self.begin_at_origin(id, self.input_queries().origin_for_input(id, input))
    }
    #[cfg(test)]
    pub(crate) fn begin_job(&mut self, id: LayerId) -> Option<Arc<std::sync::atomic::AtomicBool>> {
        self.begin_at_origin(id, self.computation_origin(id))
    }
    fn begin_at_origin(
        &mut self,
        id: LayerId,
        origin: Result<Arc<Origin>, String>,
    ) -> Option<Arc<std::sync::atomic::AtomicBool>> {
        let origin = match origin {
            Ok(origin) => origin,
            Err(error) => {
                self.jobs.get_mut(&id)?.message = Some(error);
                return None;
            }
        };
        self.jobs.begin(id, origin, self.import.revision)
    }
    /// Request scope changes even when importing its replacement song fails.
    pub(crate) fn job_inputs_current(&self, id: LayerId) -> bool {
        #[cfg(test)]
        {
            self.perf.borrow_mut().completion_input_checks += 1;
        }
        self.input_queries()
            .job_inputs_current(id, self.import.revision)
    }

    #[cfg(test)]
    pub(crate) fn computation_current(&self, id: LayerId) -> bool {
        self.input_queries().computation_current(id)
    }
    /// Checks the captured graph iteratively; shared secondary branches are visited once.
    pub(crate) fn origin_inputs_current(&self, id: LayerId, origin: &Origin) -> bool {
        self.input_queries().origin_inputs_current(id, origin)
    }
}
