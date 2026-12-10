use crate::{app::workspace::Workspace, layers::LayerId};
use gpui_kit::{
    AppContext, Context, Entity, Window,
    component::input::{InputEvent, InputState},
};

pub struct LayerNameEditor {
    pub input: Entity<InputState>,
    pub target: Option<LayerId>,
    pub error: Option<String>,
}
impl LayerNameEditor {
    pub fn new(window: &mut Window, cx: &mut Context<Workspace>) -> Self {
        let input = cx.new(|cx| InputState::new(window, cx));
        cx.subscribe_in(&input, window, |v, _, event, w, cx| match event {
            InputEvent::PressEnter { .. } => {
                v.finish_layer_rename(true, w, cx);
            }
            InputEvent::Blur if !v.finish_layer_rename(false, w, cx) => {
                v.layer_name.target = None;
                v.layer_name.error = None;
                cx.notify();
            }
            _ => {}
        })
        .detach();
        Self {
            input,
            target: None,
            error: None,
        }
    }
}
impl Workspace {
    pub fn begin_layer_rename(&mut self, id: LayerId, window: &mut Window, cx: &mut Context<Self>) {
        if self.import.loading || !self.finish_layer_rename(false, window, cx) {
            return;
        }
        self.select_layer(id, window, cx);
        if self.layers.selected != id {
            return;
        }
        self.layer_name.target = Some(id);
        self.layer_name.error = None;
        let name = self.layers.name(id);
        self.layer_name.input.update(cx, |s, cx| {
            s.set_value(name, window, cx);
            s.focus(window, cx);
            s.select_all(window, cx);
        });
        cx.notify();
    }
    pub fn finish_layer_rename(
        &mut self,
        focus: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(id) = self.layer_name.target else {
            return true;
        };
        let name = self.layer_name.input.read(cx).value();
        match self.layers.rename(id, &name) {
            Ok(()) => {
                self.layer_name.target = None;
                self.layer_name.error = None;
                if focus {
                    self.focus.focus(window, cx);
                }
                self.history_changed(cx);
                true
            }
            Err(error) => {
                self.layer_name.error = Some(error.into());
                self.history_changed(cx);
                false
            }
        }
    }
}
