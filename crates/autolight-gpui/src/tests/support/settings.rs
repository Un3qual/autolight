use crate::layers::LayerId;
impl crate::app::workspace::Workspace {
    pub(crate) fn numeric_value(&self, id: LayerId, key: &str, cx: &gpui_kit::App) -> f32 {
        if self.layers.selected == id {
            return self
                .numeric_controls_for(id)
                .expect("selected numeric inspector must be mounted")[key]
                .value(cx);
        }
        let mut settings = self.layers.record(id).unwrap().settings.clone();

        crate::layers::inspector::form::numbers(&mut settings)
            .find(|f| f.key == key)
            .unwrap()
            .get()
    }
}

impl crate::app::workspace::Workspace {
    pub(crate) fn set_numeric_value(
        &mut self,
        id: LayerId,
        key: &str,
        value: f32,
        cx: &mut gpui_kit::App,
    ) {
        if let Some(record) = self.layers.test_record_mut(id) {
            crate::layers::inspector::form::set_numeric(&mut record.settings, key, value);
        }
        self.reconfigure_numeric_controls(id, cx);
    }
}
