//! Local EQ interaction state. These methods never schedule work or mutate the document.
use super::super::{
    graph::{GraphDomain, band_y},
    settings::{Band, BandId, EqSettings},
};
use super::Editor;
use gpui_kit::{App, Pixels, Point, Window, px};

pub struct Drag {
    pub band: Option<Band>,
    pub origin: Point<Pixels>,
    pub q_position: Pixels,
    pub start: EqSettings,
}

impl Editor {
    pub fn hover_band(
        &mut self,
        settings: &EqSettings,
        rate: u32,
        pointer: Point<Pixels>,
        cx: &App,
    ) -> bool {
        if self.hover_locked(cx) {
            return false;
        }
        let Some(bounds) = self.graph_bounds.get() else {
            return false;
        };
        let Ok(domain) = GraphDomain::new(rate) else {
            return false;
        };
        let x = f32::from(pointer.x - bounds.left());
        let y = f32::from(pointer.y - bounds.top());
        let popup_size = self.popup.size.get().unwrap_or_default();
        if self.popup.is_open()
            && self.popup.position.get().is_some_and(|(_, left, top)| {
                x >= left - 6.0
                    && x <= left + f32::from(popup_size.width) + 6.0
                    && y >= top - 6.0
                    && y <= top + f32::from(popup_size.height) + 6.0
            })
        {
            return false;
        }
        let nearest = settings
            .bands
            .iter()
            .map(|band| {
                let hx = domain.x_at(f64::from(band.frequency_hz())) * f32::from(bounds.size.width);
                let hy = band_y(*band) * f32::from(bounds.size.height);
                (band.id, (x - hx).hypot(y - hy))
            })
            .filter(|(_, distance)| *distance <= 24.0)
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(id, _)| id);
        if let Some(band) = nearest {
            if self.popup.selected() != Some(band) || !self.popup.is_open() {
                self.popup.hover(band);
                return true;
            }
        } else if self.popup.is_open()
            && self.popup.position.get().is_some_and(|(_, left, top)| {
                settings
                    .bands
                    .iter()
                    .find(|b| Some(b.id) == self.popup.selected())
                    .is_some_and(|band| {
                        super::super::popup::hover_corridor(
                            (x, y),
                            (
                                domain.x_at(f64::from(band.frequency_hz()))
                                    * f32::from(bounds.size.width),
                                band_y(*band) * f32::from(bounds.size.height),
                            ),
                            (left, top),
                            popup_size,
                        )
                    })
            })
        {
            // Keep controls reachable across the gap; nearby handles still take precedence.
        } else if self.popup.is_open() {
            self.popup.hide();
            return true;
        }
        false
    }
    pub fn creation_hit(&self, settings: &EqSettings, position: Point<Pixels>) -> bool {
        let Some(bounds) = self.graph_bounds.get() else {
            return false;
        };
        if settings.bands.len() >= super::super::settings::MAX_BANDS {
            return false;
        }
        let x = (f32::from(position.x - bounds.left()) / f32::from(bounds.size.width).max(1.0))
            .clamp(0.0, 1.0);
        let cache = self.graph_cache.borrow();
        let Some(curves) = cache.as_ref().map(|c| &c.curves.combined) else {
            return false;
        };
        let i = curves
            .partition_point(|&(sample_x, _)| sample_x < x)
            .clamp(1, curves.len() - 1);
        let (x0, y0) = curves[i - 1];
        let (x1, y1) = curves[i];
        let y = y0 + (y1 - y0) * (x - x0) / (x1 - x0);
        if f32::from(position.y - (bounds.top() + bounds.size.height * y)).abs() > 8.0 {
            return false;
        }
        true
    }
    pub fn arm_creation(
        &mut self,
        settings: EqSettings,
        position: Point<Pixels>,
        window: &mut Window,
        cx: &mut App,
    ) {
        self.graph_focus.focus(window, cx);
        self.popup.close_menus();
        self.graph_drag = Some(Drag {
            band: None,
            origin: position,
            q_position: position.y,
            start: settings,
        });
    }
    pub fn begin_drag(
        &mut self,
        settings: EqSettings,
        band: Band,
        position: Point<Pixels>,
        window: &mut Window,
        cx: &mut App,
    ) -> bool {
        if self.graph_bounds.get().is_none() {
            return false;
        }
        self.graph_focus.focus(window, cx);
        self.popup.grab(band);
        self.graph_drag = Some(Drag {
            band: Some(band),
            origin: position,
            q_position: position.y,
            start: settings,
        });
        true
    }
    pub fn created_band(&mut self, band: Band) {
        self.graph_drag.as_mut().expect("armed creation").band = Some(band);
        self.popup.grab(band);
    }
    pub fn drag_band(
        &mut self,
        settings: &EqSettings,
        position: Point<Pixels>,
        rate: u32,
    ) -> Option<Band> {
        let bounds = self.graph_bounds.get()?;
        let drag = self.graph_drag.as_ref()?;
        let start = drag.band?;
        let mut band = settings.bands.iter().find(|b| b.id == start.id).copied()?;
        band.frequency_millihz = start.frequency_millihz;
        band.gain_millidb = start.gain_millidb;
        let delta = position - drag.origin;
        let q_delta = position.y - drag.q_position;
        let Ok(domain) = GraphDomain::new(rate) else {
            return None;
        };
        // Relative logarithmic movement also preserves exact values outside the viewport.
        if delta.x != px(0.0) {
            let dx =
                f64::from(f32::from(delta.x)) / f64::from(f32::from(bounds.size.width).max(1.0));
            band.frequency_millihz = (band.frequency_millihz as f64
                * (domain.max_hz / domain.min_hz).powf(dx))
            .round() as u64;
        }
        if band.kind.has_gain() && delta.y != px(0.0) {
            band.gain_millidb = (band.gain_db() * 1000.0
                - f32::from(delta.y) * (Band::GAIN_SPAN_DB * 1000.0)
                    / f32::from(bounds.size.height).max(1.0))
            .round() as i32;
        }
        if !band.kind.has_gain() && band.has_adjustable_q() && q_delta != px(0.0) {
            let change =
                -f64::from(f32::from(q_delta)) / f64::from(f32::from(bounds.size.height).max(1.0));
            let scale = if band.kind.is_cut() {
                // Match the cutoff handle's 20 log10(Q) height to the 48 dB plot.
                10.0_f64.powf(change * f64::from(Band::GAIN_SPAN_DB) / 20.0)
            } else {
                (f64::from(*Band::Q_MILLI.end()) / f64::from(*Band::Q_MILLI.start())).powf(change)
            };
            band.q_milli = (f64::from(band.q_milli) * scale).round().clamp(
                f64::from(*Band::Q_MILLI.start()),
                f64::from(*Band::Q_MILLI.end()),
            ) as u32;
        }
        // Incremental Q movement preserves wheel edits and responds immediately
        // when reversing at a limit; frequency and gain retain their exact origins.
        self.graph_drag.as_mut()?.q_position = position.y;
        Some(band)
    }
    pub fn wheel_band(
        &mut self,
        settings: &EqSettings,
        band_id: BandId,
        delta: f32,
    ) -> Option<Band> {
        if !delta.is_finite()
            || delta == 0.0
            || self.graph_drag.as_ref().is_some_and(|d| d.band.is_none())
        {
            return None;
        }
        let mut band = settings.bands.iter().find(|b| b.id == band_id).copied()?;
        let dragging = self.graph_dragging();
        if !dragging {
            self.wheel_start = Some(settings.clone());
        }
        if !dragging || self.popup.selected() != Some(band_id) {
            self.wheel_slope_remainder = 0.0;
        }
        self.popup.wheel_select(band_id);
        self.wheel_generation = self.wheel_generation.wrapping_add(1);
        if band.kind.is_cut() {
            // Retain small trackpad movements; one wheel notch advances one pole.
            self.wheel_slope_remainder =
                (self.wheel_slope_remainder - delta / 16.0).clamp(-17.0, 17.0);
            let steps = self.wheel_slope_remainder.trunc();
            self.wheel_slope_remainder -= steps;
            let value = (band.rolloff.control_value() + steps * 6.0)
                .clamp(6.0, super::super::Rolloff::MAX_CONTROL);
            band.rolloff = super::super::Rolloff::from_control_value(value);
            if (value == 6.0 && self.wheel_slope_remainder < 0.0)
                || (value == super::super::Rolloff::MAX_CONTROL && self.wheel_slope_remainder > 0.0)
            {
                self.wheel_slope_remainder = 0.0;
            }
        } else {
            band.q_milli = (f64::from(band.q_milli) * (-f64::from(delta) * 0.006).exp())
                .round()
                .clamp(
                    f64::from(*Band::Q_MILLI.start()),
                    f64::from(*Band::Q_MILLI.end()),
                ) as u32;
        }
        Some(band)
    }
    pub fn finish_gesture(&mut self) -> Option<bool> {
        if !self.graph_dragging() {
            return None;
        }
        let changed = self.graph_drag.as_ref().is_none_or(|d| d.band.is_some());
        self.retire_gesture();
        Some(changed)
    }
    pub fn cancel_gesture(&mut self) -> Option<EqSettings> {
        if !self.graph_dragging() {
            return None;
        }
        let start = self
            .graph_drag
            .take()
            .map(|d| d.start)
            .or_else(|| self.wheel_start.take());
        self.retire_gesture();
        start
    }
    fn retire_gesture(&mut self) {
        self.graph_drag = None;
        self.popup.anchor = None;
        self.wheel_start = None;
        self.wheel_slope_remainder = 0.0;
        self.wheel_generation = self.wheel_generation.wrapping_add(1);
    }
    pub fn abandon_gesture(&mut self) {
        self.graph_drag = None;
        self.wheel_start = None;
        self.wheel_generation = self.wheel_generation.wrapping_add(1);
    }
}
