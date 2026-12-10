use super::super::settings::BandId;
use super::{GraphDomain, gain_at};
use crate::{app::workspace::Workspace, layers::LayerId};
use gpui_kit::{Context, Pixels, Point, Window};
use std::time::Duration;
impl Workspace {
    pub(crate) fn hover_eq_band(
        &mut self,
        id: LayerId,
        pointer: Point<Pixels>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self
            .filter_editor(id)
            .is_none_or(|editor| editor.hover_locked(cx))
        {
            return;
        }
        let rate = self.eq_sample_rate(id);
        let Some(settings) = self.layers.eq(id) else {
            return;
        };
        let Some((_, editor)) = self.editors.eq.as_mut().filter(|(owner, _)| *owner == id) else {
            return;
        };
        if !editor.hover_band(settings, rate, pointer, cx) {
            return;
        }
        if editor.popup.is_open() {
            let band = editor.popup.selected();
            if self
                .eq_band_audition
                .is_some_and(|target| Some(target) != band.map(|band| (id, band)))
            {
                self.stop_eq_band_audition();
            }
            self.sync_filter_editor(id, w, cx);
        }
        cx.notify();
    }
}
impl Workspace {
    pub(crate) fn eq_drag_layer(&self) -> Option<LayerId> {
        self.editors
            .eq
            .as_ref()
            .filter(|(_, e)| e.graph_drag.is_some())
            .map(|(id, _)| *id)
    }
    pub(crate) fn arm_eq_creation(
        &mut self,
        id: LayerId,
        position: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.finish_eq_gesture(window, cx);
        let Some(editor) = self.filter_editor(id) else {
            return;
        };
        let Some(settings) = self.layers.eq(id) else {
            return;
        };
        if !editor.creation_hit(settings, position) {
            return;
        }
        let settings = settings.clone();
        self.record_history(cx);
        self.filter_editor_mut(id)
            .unwrap()
            .arm_creation(settings, position, window, cx);
        cx.notify();
    }

    pub(crate) fn begin_eq_drag(
        &mut self,
        id: LayerId,
        band: BandId,
        position: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.finish_eq_gesture(window, cx);
        let Some(settings) = self.layers.eq(id).cloned() else {
            return;
        };
        let Some(b) = settings.bands.iter().find(|b| b.id == band) else {
            return;
        };
        let band_start = *b;
        if self
            .eq_band_audition
            .is_some_and(|target| target != (id, band))
        {
            self.stop_eq_band_audition();
        }
        let Some(editor) = self.filter_editor_mut(id) else {
            return;
        };
        if !editor.begin_drag(settings, band_start, position, window, cx) {
            return;
        }
        self.sync_filter_editor(id, window, cx);
        cx.notify();
    }
    pub(crate) fn move_eq_drag(
        &mut self,
        position: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(id) = self.eq_drag_layer() else {
            return;
        };
        let pending = self
            .filter_editor(id)
            .unwrap()
            .graph_drag
            .as_ref()
            .and_then(|d| d.band.is_none().then_some(d.origin));
        if let Some(origin) = pending {
            let delta = position - origin;
            if f32::from(delta.x).hypot(f32::from(delta.y)) < 4.0 {
                return;
            }
            let rate = self.eq_sample_rate(id);
            let Ok(domain) = GraphDomain::new(rate) else {
                return;
            };
            let Some(bounds) = self.filter_editor(id).unwrap().graph_bounds.get() else {
                return;
            };
            let x = f32::from(origin.x - bounds.left()) / f32::from(bounds.size.width).max(1.0);
            let mut settings = self.layers.eq(id).unwrap().clone();
            let Ok(_) = settings.add_band(creation_kind(x), domain.frequency_at(x) as f32, rate)
            else {
                return;
            };
            let editor = self.filter_editor_mut(id).unwrap();
            editor.created_band(*settings.bands.last().unwrap());
            let _ = self.request_frequency_filter(id, settings, false, cx);
        }
        let rate = self.eq_sample_rate(id);
        let Some(settings) = self.layers.eq(id) else {
            return;
        };
        let Some((_, editor)) = self.editors.eq.as_mut().filter(|(owner, _)| *owner == id) else {
            return;
        };
        let Some(band) = editor.drag_band(settings, position, rate) else {
            return;
        };
        if self.layers.eq(id).is_some_and(|s| s.bands.contains(&band)) {
            return;
        }
        let started = std::time::Instant::now();
        let _ = self.edit_eq_band(id, band, false, window, cx);
        self.perf.borrow_mut().input(started.elapsed());
        cx.notify();
    }
    pub(crate) fn finish_eq_gesture(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some((id, editor)) = self.editors.eq.as_mut() else {
            return;
        };
        let Some(changed) = editor.finish_gesture() else {
            return;
        };
        let id = *id;
        if changed && let Some(settings) = self.layers.eq(id).cloned() {
            let _ = self.request_frequency_filter(id, settings, true, cx);
        }
        self.sync_filter_editor(id, window, cx);
        self.record_history(cx);
        cx.notify();
    }
    pub(crate) fn cancel_eq_gesture(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some((id, editor)) = self.editors.eq.as_mut() else {
            return;
        };
        let Some(settings) = editor.cancel_gesture() else {
            return;
        };
        let id = *id;
        let _ = self.request_frequency_filter(id, settings, true, cx);
        self.sync_filter_editor(id, window, cx);
        cx.notify();
    }
    pub(crate) fn add_eq_band_at(
        &mut self,
        id: LayerId,
        position: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(bounds) = self.filter_editor(id).and_then(|e| e.graph_bounds.get()) else {
            return;
        };
        let rate = self.eq_sample_rate(id);
        let Ok(domain) = GraphDomain::new(rate) else {
            return;
        };
        if let Some(mut settings) = self.layers.eq(id).cloned() {
            let x = f32::from(position.x - bounds.left()) / f32::from(bounds.size.width).max(1.0);
            let y = f32::from(position.y - bounds.top()) / f32::from(bounds.size.height).max(1.0);
            if let Ok(band) =
                settings.add_band(creation_kind(x), domain.frequency_at(x) as f32, rate)
            {
                if creation_kind(x).has_gain() {
                    settings.bands.last_mut().unwrap().gain_millidb =
                        (gain_at(y) * 1000.0).round() as i32;
                }
                let _ = self.request_frequency_filter(id, settings, true, cx);
                self.select_eq_band(id, band, window, cx);
            }
        }
    }
    pub(crate) fn wheel_eq_band(
        &mut self,
        id: LayerId,
        band_id: BandId,
        delta: f32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(settings) = self.layers.eq(id) else {
            return;
        };
        let Some((_, editor)) = self.editors.eq.as_mut().filter(|(owner, _)| *owner == id) else {
            return;
        };
        let Some(band) = editor.wheel_band(settings, band_id, delta) else {
            return;
        };
        let generation = editor.wheel_generation;
        let pointer_dragging = editor.graph_drag.is_some();
        let _ = self.edit_eq_band(id, band, false, window, cx);
        // Wheel idle commits must not steal an active pointer capture.
        if pointer_dragging {
            cx.notify();
            return;
        }
        cx.spawn_in(window, async move |view, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(200))
                .await;
            let _ = view.update_in(cx, |v, w, cx| {
                if v.filter_editor(id)
                    .is_some_and(|e| e.wheel_generation == generation)
                {
                    v.finish_eq_gesture(w, cx);
                }
            });
        })
        .detach();
        cx.notify();
    }
}

pub(crate) fn creation_kind(x: f32) -> super::super::settings::BandKind {
    use super::super::settings::BandKind;
    if x <= 0.04 {
        BandKind::HighPass
    } else if x < 0.22 {
        BandKind::LowShelf
    } else if x >= 0.96 {
        BandKind::LowPass
    } else if x > 0.78 {
        BandKind::HighShelf
    } else {
        BandKind::Bell
    }
}
