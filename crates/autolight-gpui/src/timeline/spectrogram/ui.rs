use crate::{
    app::workspace::Workspace,
    layers::LayerId,
    timeline::spectrogram::{self, Channel, FrequencyScale, Overlap, Palette, WindowFunction},
};
use gpui_kit::{
    Context, IntoElement,
    component::{
        Sizable,
        button::{Button, ButtonVariants},
        popover::Popover,
    },
    div,
    prelude::*,
    px,
};

#[derive(Clone, Copy)]
enum Selector {
    Fft,
    Scale,
    Palette,
    Window,
    Overlap,
    Channel,
}
impl Selector {
    fn key(self) -> &'static str {
        match self {
            Self::Fft => "spectrogram-fft",
            Self::Scale => "spectrogram-scale",
            Self::Palette => "spectrogram-palette",
            Self::Window => "spectrogram-window",
            Self::Overlap => "spectrogram-overlap",
            Self::Channel => "spectrogram-channel",
        }
    }
}

const SCALES: &[(FrequencyScale, &str)] = &[
    (FrequencyScale::Logarithmic, "Logarithmic"),
    (FrequencyScale::Linear, "Linear"),
];
const PALETTES: &[(Palette, &str)] = &[
    (Palette::Inferno, "Inferno"),
    (Palette::Viridis, "Viridis"),
    (Palette::Grayscale, "Grayscale"),
];
const WINDOWS: &[(WindowFunction, &str)] = &[
    (WindowFunction::Hann, "Hann"),
    (WindowFunction::Hamming, "Hamming"),
    (WindowFunction::Blackman, "Blackman"),
    (WindowFunction::Rectangular, "Rectangular"),
    (WindowFunction::BlackmanHarris, "Blackman–Harris"),
    (WindowFunction::FlatTop, "Flat Top"),
];
const OVERLAPS: &[(Overlap, &str)] = &[
    (Overlap::None, "0%"),
    (Overlap::Half, "50%"),
    (Overlap::ThreeQuarters, "75%"),
    (Overlap::SevenEighths, "87.5%"),
];
fn named_choices<T: PartialEq>(value: T, options: &[(T, &str)]) -> (usize, Vec<String>) {
    (
        options.iter().position(|(v, _)| *v == value).unwrap_or(0),
        options.iter().map(|(_, name)| (*name).into()).collect(),
    )
}

fn channel_choices(channels: u16) -> &'static [(Channel, &'static str)] {
    if channels == 2 {
        &[
            (Channel::Combined, "Combined"),
            (Channel::Left, "Left"),
            (Channel::Right, "Right"),
            (Channel::Mid, "Mid"),
            (Channel::Side, "Side"),
        ]
    } else {
        &[(Channel::Combined, "Combined")]
    }
}

fn choices(view: &Workspace, id: LayerId, selector: Selector) -> (usize, Vec<String>) {
    let s = view.layers.appearance(id).unwrap().spectrogram;
    match selector {
        Selector::Fft => (
            spectrogram::FFT_SIZES
                .iter()
                .position(|n| *n == s.compute.fft_size)
                .unwrap_or(3),
            spectrogram::FFT_SIZES
                .iter()
                .map(|n| n.to_string())
                .collect(),
        ),
        Selector::Scale => named_choices(s.display.scale, SCALES),
        Selector::Palette => named_choices(s.display.palette, PALETTES),
        Selector::Window => named_choices(s.compute.window, WINDOWS),
        Selector::Overlap => named_choices(s.compute.overlap, OVERLAPS),
        Selector::Channel => named_choices(
            s.compute.channel,
            channel_choices(view.appearance_format(id).1),
        ),
    }
}
fn apply(
    view: &mut Workspace,
    id: LayerId,
    selector: Selector,
    index: usize,
    w: &mut gpui_kit::Window,
    cx: &mut Context<Workspace>,
) {
    let Some(mut a) = view.layers.appearance(id).copied() else {
        return;
    };
    let s = &mut a.spectrogram;
    match selector {
        Selector::Fft => s.compute.fft_size = spectrogram::FFT_SIZES[index],
        Selector::Scale => s.display.scale = SCALES[index].0,
        Selector::Palette => s.display.palette = PALETTES[index].0,
        Selector::Window => s.compute.window = WINDOWS[index].0,
        Selector::Overlap => s.compute.overlap = OVERLAPS[index].0,
        Selector::Channel => {
            let Some((channel, _)) = channel_choices(view.appearance_format(id).1).get(index)
            else {
                return;
            };
            s.compute.channel = *channel;
        }
    }
    view.set_audio_appearance(id, a, w, cx);
}
fn selector(
    view: &Workspace,
    id: LayerId,
    selection: Selector,
    label: &str,
    cx: &mut Context<Workspace>,
) -> impl IntoElement {
    let key = selection.key();
    let (active, values) = choices(view, id, selection);
    let owner = cx.entity();
    let contents = owner.clone();
    div()
        .flex_1()
        .min_w_0()
        .flex()
        .flex_col()
        .gap(px(2.0))
        .child(crate::app::presentation::secondary_text().child(label.to_owned()))
        .child(
            Popover::new(key)
                .open(view.menus.selector == Some(key))
                .on_open_change(move |open, _, cx| {
                    owner.update(cx, |v, cx| {
                        v.menus
                            .set_selector(id, key, *open && v.layers.appearance(id).is_some());
                        cx.notify();
                    });
                })
                .trigger(
                    Button::new(format!("{key}-button"))
                        .secondary()
                        .small()
                        .w_full()
                        .min_w_0()
                        .label(values[active].clone())
                        .dropdown_caret(true)
                        .key_context("GridControl"),
                )
                .content(move |_, _, cx| {
                    let state = cx.entity();
                    div()
                        .id(format!("{key}-choices"))
                        .w(px(210.0))
                        .max_h(px(280.0))
                        .overflow_y_scroll()
                        .flex()
                        .flex_col()
                        .children(values.iter().enumerate().map(|(i, name)| {
                            crate::layers::menu::choice_button(
                                format!("{key}-{i}"),
                                name.clone(),
                                &contents,
                                &state,
                                move |v, w, cx| apply(v, id, selection, i, w, cx),
                            )
                        }))
                }),
        )
}
pub fn controls(view: &Workspace, id: LayerId, cx: &mut Context<Workspace>) -> impl IntoElement {
    let editor = view.spectrogram_editor(id).unwrap();
    let owner = cx.entity();
    let reset_owner = owner.clone();
    let numbers = |a, key, label, unit, b, key2, label2, unit2| {
        // Thumbs extend eight pixels beyond each end of the track.
        div()
            .flex()
            .px(px(8.0))
            .gap(px(18.0))
            .child(crate::controls::numeric_parameter::control(
                a, key, label, unit, false, cx,
            ))
            .child(crate::controls::numeric_parameter::control(
                b, key2, label2, unit2, false, cx,
            ))
    };
    let frequencies = numbers(
        &editor.parameters["min"],
        "spectrogram-min",
        "Minimum",
        " Hz",
        &editor.parameters["max"],
        "spectrogram-max",
        "Maximum",
        " Hz",
    );
    let levels = numbers(
        &editor.parameters["gain"],
        "spectrogram-gain",
        "Gain",
        " dB",
        &editor.parameters["range"],
        "spectrogram-range",
        "Dynamic range",
        " dB",
    );
    div()
        .key_context("GridControl")
        .flex()
        .flex_col()
        .gap(px(8.0))
        .child(
            div()
                .flex()
                .gap(px(12.0))
                .child(selector(view, id, Selector::Fft, "FFT size", cx))
                .when(editor.advanced, |el| {
                    el.child(selector(view, id, Selector::Channel, "Channels", cx))
                }),
        )
        .child(frequencies)
        .child(levels)
        .child(
            div()
                .flex()
                .gap(px(12.0))
                .child(selector(view, id, Selector::Scale, "Frequency scale", cx))
                .child(selector(view, id, Selector::Palette, "Palette", cx)),
        )
        .child(
            Button::new("spectrogram-advanced")
                .ghost()
                .small()
                .label(if editor.advanced {
                    "▾ Advanced"
                } else {
                    "▸ Advanced"
                })
                .key_context("GridControl")
                .on_click(move |_, _, cx| {
                    owner.update(cx, |v, cx| {
                        if let Some(e) = v.spectrogram_editor_mut(id) {
                            e.advanced = !e.advanced;
                            cx.notify();
                        }
                    });
                }),
        )
        .when(editor.advanced, |panel| {
            panel.child(
                div()
                    .flex()
                    .gap(px(12.0))
                    .child(selector(view, id, Selector::Window, "Window", cx))
                    .child(selector(view, id, Selector::Overlap, "Overlap", cx)),
            )
        })
        .child(
            Button::new("spectrogram-reset")
                .ghost()
                .small()
                .label("Reset spectrogram")
                .key_context("GridControl")
                .on_click(move |_, w, cx| {
                    reset_owner.update(cx, |v, cx| {
                        if let Some(mut a) = v.layers.appearance(id).copied() {
                            a.spectrogram = Default::default();
                            v.set_audio_appearance(id, a, w, cx);
                        }
                    });
                }),
        )
}

#[cfg(test)]
#[path = "../../tests/timeline/spectrogram_ui.rs"]
mod tests;
