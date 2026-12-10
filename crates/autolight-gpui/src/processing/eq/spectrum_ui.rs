use super::spectrum::{Preset, Resolution, Settings};
use crate::{
    app::workspace::Workspace,
    controls::{
        bindings::{Field, Parameters, linear, logarithmic},
        numeric_parameter,
    },
    layers::LayerId,
    timeline::spectrogram::WindowFunction,
};
use gpui_kit::{
    App, Context, IntoElement, SharedString, TestSupportExt, Window,
    assets::IconName,
    component::{
        Selectable, Sizable,
        button::{Button, ButtonGroup, ButtonVariants},
        popover::Popover,
        tooltip::Tooltip,
    },
    div,
    prelude::*,
    px, rgb,
};

pub struct Editor {
    pub open: bool,
    pub parameters: Parameters,
}
fn fields(s: &mut Settings) -> [Field<'_>; 3] {
    [
        logarithmic(
            "attack",
            &mut s.attack_ms,
            f32::from(*Settings::ATTACK_MS.start())..=f32::from(*Settings::ATTACK_MS.end()),
            1.0,
        ),
        logarithmic(
            "release",
            &mut s.release_ms,
            f32::from(*Settings::RELEASE_MS.start())..=f32::from(*Settings::RELEASE_MS.end()),
            1.0,
        ),
        linear(
            "smoothing",
            &mut s.smoothing_millioctaves,
            f32::from(*Settings::SMOOTHING_MILLIOCTAVES.start()) / 1000.0
                ..=f32::from(*Settings::SMOOTHING_MILLIOCTAVES.end()) / 1000.0,
            0.001,
        )
        .units(1000.0),
    ]
}
impl Editor {
    pub fn new(id: LayerId, window: &mut Window, cx: &mut Context<Workspace>) -> Self {
        Self {
            open: false,
            parameters: Parameters::new(
                fields(&mut Settings::default()).into_iter(),
                window,
                cx,
                move |v, key, value, _, cx| v.apply_spectrum_parameter(id, key, value, cx),
                move |v, key, w, cx| {
                    if let Some(mut settings) = v.layers.appearance(id).map(|a| a.spectrum)
                        && let Some(e) = v.filter_editor(id)
                        && let Some(field) =
                            fields(&mut settings).into_iter().find(|f| f.key == key)
                    {
                        e.spectrum.parameters[key].sync_value_in_place(field.get(), w, cx);
                    }
                },
            ),
        }
    }
    pub fn dragging(&self, cx: &App) -> bool {
        self.parameters.dragging(cx)
    }
    pub fn sync(&mut self, mut s: Settings, cx: &mut App) {
        self.parameters.reconfigure(fields(&mut s).into_iter(), cx);
    }
}
impl Workspace {
    fn choose_spectrum(
        &mut self,
        id: LayerId,
        change: impl FnOnce(&mut Settings),
        cx: &mut Context<Self>,
    ) {
        self.record_history(cx);
        let selected = self.layers.selected == id;
        if let Some(mut a) = self.layers.appearance(id).copied() {
            change(&mut a.spectrum);
            let settings = a.spectrum;
            self.layers.set_appearance(id, a);
            if let Some(e) = self.filter_editor_mut(id) {
                e.spectrum.sync(settings, cx);
            }
            if selected {
                self.playback.set_spectrum_settings(settings);
            }
        }
        self.record_history(cx);
        cx.notify();
    }
    fn apply_spectrum_parameter(
        &mut self,
        id: LayerId,
        key: &str,
        value: f32,
        cx: &mut Context<Self>,
    ) {
        let selected = self.layers.selected == id;
        let Some(mut a) = self.layers.appearance(id).copied() else {
            return;
        };
        if let Some(mut field) = fields(&mut a.spectrum).into_iter().find(|f| f.key == key) {
            field.set(value);
        }
        a.spectrum = a.spectrum.resolved();
        self.layers.set_appearance(id, a);
        if selected {
            self.playback.set_spectrum_settings(a.spectrum);
        }
        cx.notify();
    }
}
pub fn selector(view: &Workspace, id: LayerId, cx: &mut Context<Workspace>) -> impl IntoElement {
    let owner = cx.entity();
    let content_owner = owner.clone();
    let open = view.filter_editor(id).is_some_and(|e| e.spectrum.open);
    Popover::new("eq-spectrum-popover")
        .open(open)
        .on_open_change(move |open, _, cx| {
            owner.update(cx, |v, cx| {
                if let Some(e) = v.filter_editor_mut(id) {
                    e.spectrum.open = *open;
                }
                cx.notify();
            })
        })
        .trigger(
            Button::new("eq-spectrum-settings")
                .ghost()
                .small()
                .icon(IconName::SlidersHorizontal)
                .label("Spectrum")
                .selected(open)
                .accessibility_label("Spectrum settings")
                .tooltip("Live spectrum display settings"),
        )
        .content(move |_, _, cx| {
            let v = content_owner.read(cx);
            let settings = v
                .layers.appearance(id)
                .map_or_else(Settings::default, |a| a.spectrum);
            let Some(e) = v.filter_editor(id) else {
                return div().into_any_element();
            };
            let rate = v.eq_sample_rate(id);
            let make_resolution = |resolution: Resolution| {
                let owner = content_owner.clone();
                Button::new(format!("eq-spectrum-resolution-{}", resolution.samples()))
                    .ghost()
                    .small()
                    .compact()
                    .label(resolution.samples().to_string())
                    .selected(settings.resolution == resolution)
                    .on_click(move |_, _, cx| {
                        owner.update(cx, |v, cx| {
                            v.choose_spectrum(id, |s| s.resolution = resolution, cx)
                        })
                    })
            };
            let make_window = |window: WindowFunction| {
                let owner = content_owner.clone();
                let name = format!("{window:?}");
                let tooltip = match window {
                    WindowFunction::Hann => "Balanced peak width and spectral leakage",
                    WindowFunction::Hamming => "Lower nearby sidelobes; nonzero window edges",
                    WindowFunction::Blackman => "Lower distant leakage; wider peaks",
                    WindowFunction::BlackmanHarris => "Strong sidelobe suppression; broader peaks",
                    WindowFunction::FlatTop => "Accurate tone amplitude between bins; broadest peaks",
                    WindowFunction::Rectangular => {
                        "Equal time weighting; narrow peaks with more leakage"
                    }
                };
                Button::new(format!("eq-spectrum-window-{name}"))
                    .ghost()
                    .small()
                    .compact()
                    .flex_1()
                    .label(match window { WindowFunction::BlackmanHarris => "Blackman–Harris".to_owned(), WindowFunction::FlatTop => "Flat Top".to_owned(), _ => name.clone() })
                    .accessibility_label(format!("Spectrum window: {name}"))
                    .selected(settings.window == window)
                    .tooltip(tooltip)
                    .on_click(move |_, _, cx| {
                        owner.update(cx, |v, cx| {
                            v.choose_spectrum(id, |s| s.window = window, cx)
                        })
                    })
            };
            div()
                .w(px(280.0))
                .p(px(10.0))
                .flex()
                .flex_col()
                .gap(px(8.0))
                .on_action(|_: &gpui_kit::base::actions::Confirm, _, cx| cx.stop_propagation())
                .child(ButtonGroup::new("eq-spectrum-presets").secondary().small().compact().children(
                    [Preset::Responsive, Preset::Balanced, Preset::Detailed].map(|preset| {
                        let owner = content_owner.clone();
                        Button::new(format!("eq-spectrum-preset-{preset:?}"))
                            .ghost()
                            .small()
                            .compact()
                            .label(format!("{preset:?}"))
                            .selected(preset.matches(settings))
                            .on_click(move |_, _, cx| {
                                owner.update(cx, |v, cx| v.choose_spectrum(id, |s| preset.apply(s), cx))
                            })
                    }),
                ))
                .child(setting_label(
                    "eq-spectrum-resolution-label",
                    format!("FFT samples · {:.1} ms", settings.resolution.samples() as f64 * 1000.0 / f64::from(rate.max(1))),
                    Some("Longer FFT windows resolve closer frequencies but average more audio"),
                ))
                .child(
                    ButtonGroup::new("eq-spectrum-resolutions")
                        .secondary().small().compact()
                        .children([
                            Resolution::Short, Resolution::Fast, Resolution::Balanced,
                            Resolution::Detailed, Resolution::Maximum,
                        ].map(make_resolution)),
                )
                .child(setting_label("eq-spectrum-window-label", "Window", None))
                .child(div().flex().flex_col().gap(px(2.0)).children(
                    [
                        [WindowFunction::Hann, WindowFunction::Hamming],
                        [WindowFunction::Blackman, WindowFunction::Rectangular],
                        [WindowFunction::BlackmanHarris, WindowFunction::FlatTop],
                    ].into_iter().enumerate().map(|(row, windows)|
                        ButtonGroup::new(format!("eq-spectrum-windows-{row}"))
                            .secondary().small().compact().w_full()
                            .children(windows.map(make_window)),
                    ),
                ))
                .child(div().flex().items_center().gap(px(8.0))
                    .child(setting_label("eq-spectrum-range-label", "Range", Some("Vertical display range in dB; audio is unchanged")))
                    .child(ButtonGroup::new("eq-spectrum-ranges").secondary().small().compact().children([60, 90, 120].map(|range| {
                        let owner = content_owner.clone();
                        Button::new(format!("eq-spectrum-range-{range}"))
                            .label(format!("{range} dB"))
                            .selected(settings.range_db == range)
                            .on_click(move |_, _, cx| owner.update(cx, |v, cx| v.choose_spectrum(id, |s| s.range_db = range, cx)))
                    }))))
                .child(div().flex().items_center().gap(px(8.0))
                    .child(setting_label("eq-spectrum-tilt-label", "Tilt", Some("Display dB per octave, anchored at 1 kHz; audio and hover dB are unchanged")))
                    .child(ButtonGroup::new("eq-spectrum-tilts").secondary().small().compact().children([0, 3, 6, 9].map(|tilt| {
                        let owner = content_owner.clone();
                        Button::new(format!("eq-spectrum-tilt-{tilt}"))
                            .label(format!("{:.1}", f32::from(tilt) * 0.5))
                            .selected(settings.tilt_half_db == tilt)
                            .on_click(move |_, _, cx| owner.update(cx, |v, cx| v.choose_spectrum(id, |s| s.tilt_half_db = tilt, cx)))
                    }))))
                .child(numeric_parameter::control(
                    &e.spectrum.parameters["attack"],
                    "eq-spectrum-attack",
                    "Attack",
                    " ms",
                    false,
                    cx,
                ))
                .child(numeric_parameter::control(
                    &e.spectrum.parameters["release"],
                    "eq-spectrum-release",
                    "Release",
                    " ms",
                    false,
                    cx,
                ))
                .child(numeric_parameter::control(
                    &e.spectrum.parameters["smoothing"],
                    "eq-spectrum-smoothing",
                    "Frequency smoothing",
                    " oct",
                    false,
                    cx,
                ))
                .into_any_element()
        })
}

pub fn overlays(view: &Workspace, id: LayerId, cx: &mut Context<Workspace>) -> impl IntoElement {
    let s = view
        .layers
        .appearance(id)
        .map_or_else(Settings::default, |a| a.spectrum);
    div().flex().gap(px(3.0)).children(
        [(true, s.show_pre, "Input"), (false, s.show_post, "Output")].map(
            |(pre, selected, label)| {
                Button::new(format!("eq-spectrum-{label}"))
                    .ghost()
                    .small()
                    .compact()
                    .label(label)
                    .text_color(rgb(if pre { 0xd7bc90 } else { 0x98b9ad }))
                    .selected(selected)
                    .tooltip(if pre {
                        "Actual EQ input (listen to this EQ to compare)"
                    } else {
                        "EQ output, or the currently heard audio"
                    })
                    .on_click(cx.listener(move |v, _, _, cx| {
                        v.choose_spectrum(
                            id,
                            |s| {
                                if pre {
                                    s.show_pre = !s.show_pre;
                                } else {
                                    s.show_post = !s.show_post;
                                }
                            },
                            cx,
                        );
                    }))
            },
        ),
    )
}

pub fn inspection(view: &Workspace, id: LayerId, cx: &mut Context<Workspace>) -> impl IntoElement {
    let state = view.filter_editor(id).unwrap().inspection.borrow();
    div()
        .flex()
        .gap(px(2.0))
        .child(
            Button::new("eq-spectrum-freeze")
                .ghost()
                .small()
                .icon(IconName::Pause)
                .selected(state.frozen)
                .tooltip("Freeze spectrum")
                .accessibility_label("Freeze spectrum")
                .on_click(cx.listener(move |v, _, _, cx| {
                    if let Some(e) = v.filter_editor(id) {
                        let mut s = e.inspection.borrow_mut();
                        s.frozen = !s.frozen;
                    }
                    cx.notify();
                })),
        )
        .child(
            Button::new("eq-spectrum-hold")
                .ghost()
                .small()
                .icon(IconName::Pin)
                .selected(state.hold)
                .tooltip("Peak hold")
                .accessibility_label("Peak hold")
                .on_click(cx.listener(move |v, _, _, cx| {
                    if let Some(e) = v.filter_editor(id) {
                        let mut s = e.inspection.borrow_mut();
                        s.hold = !s.hold;
                        s.clear_peaks();
                    }
                    cx.notify();
                })),
        )
        .child(
            Button::new("eq-spectrum-clear")
                .ghost()
                .small()
                .icon(IconName::RotateCcw)
                .tooltip("Clear held peaks")
                .accessibility_label("Clear held peaks")
                .on_click(cx.listener(move |v, _, _, cx| {
                    if let Some(e) = v.filter_editor(id) {
                        e.inspection.borrow_mut().clear_peaks();
                    }
                    cx.notify();
                })),
        )
}

fn setting_label(
    id: &'static str,
    text: impl Into<SharedString>,
    help: Option<&'static str>,
) -> impl IntoElement {
    crate::app::presentation::secondary_text()
        .id(id)
        .test_support()
        .child(text.into())
        .when_some(help, |el, help| {
            el.tooltip(move |w, cx| Tooltip::new(help).build(w, cx))
        })
}
