use super::EventSelection;
use crate::{app::workspace::Workspace, layers::LayerId};

impl Workspace {
    pub fn event_selection(&self) -> Option<&EventSelection> {
        let selection = self.layers.event.as_ref()?;
        if selection.layer.is_event_processor()
            && (self.layer_processing(selection.layer) || self.input_stale(selection.layer))
        {
            return None;
        }
        let (events, run) = self.layers.event_data(selection.layer)?;
        (run == selection.run
            && selection
                .ranges
                .last()
                .is_some_and(|r| r.end <= events.len())
            && selection.layer == self.layers.selected)
            .then_some(selection)
    }
    pub fn selected_event(&self) -> Option<(LayerId, f64)> {
        let s = self.event_selection()?;
        if s.count() != 1 {
            return None;
        }
        let index = s.indices().next()?;
        Some((
            s.layer,
            f64::from(self.layers.event_data(s.layer)?.0[index]),
        ))
    }
}
