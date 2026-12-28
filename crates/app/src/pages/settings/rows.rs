//! What the settings are made of. A control shows the current value and saves a new one at once.

use crate::settings::save;
use crate::state::AppState;
use crate::ui::label::{OnChange, label_for};
use crate::ui::radio_group::RadioGroup;
use crate::ui::select::{SelectEvent, SelectItem, SelectState};
use crate::ui::switch::Switch;
use crate::ui::theme::{ThemeMode, UiTheme, primitives::text};
use crate::ui::toggle_group::ToggleGroupItem;
use crate::widgets::notice::radio;
use gpui_kit::prelude::*;
use gpui_kit::{
    App, Context, Div, Entity, FontWeight, Rgba, SharedString, Subscription, TestSupportExt as _,
    Window, div, rgb,
};
use neodlp_core::settings::Settings;
use std::rc::Rc;

/// Puts a new value into the settings.
pub type Set<T> = fn(&mut Settings, T);

pub fn settings(cx: &App) -> &Settings {
    let app = cx.global::<AppState>();
    &app.settings.read(cx).values
}

/// Redraws a view whenever something it may show changes.
pub fn watch<V: 'static>(cx: &mut Context<V>) -> Vec<Subscription> {
    let app = AppState::get(cx);
    vec![
        cx.observe(&app.settings, |_, _, cx| cx.notify()),
        cx.observe(&app.tools, |_, _, cx| cx.notify()),
        cx.observe(&app.downloads, |_, _, cx| cx.notify()),
        cx.observe(&app.settings_view, |_, _, cx| cx.notify()),
    ]
}

/// A setting or a group of them below its name and description.
pub fn section(title: &'static str, description: &'static str, cx: &App) -> Div {
    let theme = UiTheme::read(cx);
    div()
        .flex()
        .flex_col()
        .child(div().font_weight(FontWeight::SEMIBOLD).child(title))
        .child(
            text::xs(div(), theme)
                .mb(theme.space(3.))
                .text_color(theme.colors.muted_foreground)
                .child(description),
        )
}

/// The sections of a tab.
pub fn panel(sections: impl IntoIterator<Item = Div>, cx: &App) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(UiTheme::read(cx).space(4.))
        .children(sections)
}

/// Names a part of a section.
pub fn subtitle(text: &'static str, cx: &App) -> Div {
    text::xs(div(), UiTheme::read(cx))
        .font_weight(FontWeight::MEDIUM)
        .child(text)
}

/// Sums up what is in effect.
pub fn status(text: String, cx: &App) -> Div {
    status_line(cx).child(text)
}

pub fn status_line(cx: &App) -> Div {
    let theme = UiTheme::read(cx);
    text::xs(div(), theme)
        .font_weight(FontWeight::MEDIUM)
        .text_color(theme.colors.muted_foreground)
}

/// What a colour says about a state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    Good,
    Busy,
    Off,
    Bad,
}

impl Tone {
    pub fn color(self, theme: &UiTheme) -> Rgba {
        let dark = theme.mode == ThemeMode::Dark;
        match self {
            Tone::Good => rgb(if dark { 0x00BC7D } else { 0x009966 }),
            Tone::Busy => rgb(if dark { 0xFE9A00 } else { 0xE17100 }),
            Tone::Off => theme.colors.muted_foreground,
            Tone::Bad => theme.colors.destructive,
        }
    }
}

/// Says how a server is doing, below its switch.
pub fn server_line(
    id: &'static str,
    name: &'static str,
    state: &'static str,
    tone: Tone,
    port: Option<u16>,
    cx: &App,
) -> impl IntoElement + use<> {
    let theme = UiTheme::read(cx);
    let subject = format!("{name} is");
    let port = port.map(|port| format!("on Port {port}"));
    let label = [subject.as_str(), state]
        .into_iter()
        .chain(port.as_deref())
        .collect::<Vec<_>>()
        .join(" ");
    status_line(cx)
        .id(id)
        .test_support()
        .aria_label(SharedString::from(label))
        .flex()
        .items_center()
        .gap(theme.space(2.))
        .child(div().child(subject))
        .child(div().underline().text_color(tone.color(theme)).child(state))
        .children(port.map(|port| div().child(port)))
}

pub fn enabled(on: bool) -> &'static str {
    if on { "Enabled" } else { "Disabled" }
}

pub fn switch(
    id: &'static str,
    name: &'static str,
    on: bool,
    disabled: bool,
    set: Set<bool>,
    cx: &App,
) -> Div {
    let switch = Switch::new(id)
        .aria_label(name)
        .checked(on)
        .disabled(disabled)
        .on_change(move |on, _, cx| {
            let on = *on;
            save(move |settings| set(settings, on), cx)
        });
    div().mb(UiTheme::read(cx).space(1.)).child(switch)
}

/// A switch with its name next to it, which can be clicked as well.
pub fn switch_row(
    id: &'static str,
    name: &'static str,
    on: bool,
    disabled: bool,
    on_change: impl Fn(bool, &mut App) + 'static,
    cx: &App,
) -> Div {
    let on_change: OnChange = Rc::new(move |on, _, cx| on_change(*on, cx));
    let toggle = on_change.clone();
    div()
        .flex()
        .items_center()
        .gap(UiTheme::read(cx).space(2.))
        .child(
            Switch::new(id)
                .aria_label(name)
                .checked(on)
                .disabled(disabled)
                .on_change(move |on, window, cx| on_change(on, window, cx)),
        )
        .child(label_for(id, name, on, disabled, toggle, cx))
}

/// A [`switch_row`] for a setting.
pub fn setting_row(
    id: &'static str,
    name: &'static str,
    on: bool,
    disabled: bool,
    set: Set<bool>,
    cx: &App,
) -> Div {
    let save = move |on, cx: &mut App| save(move |settings| set(settings, on), cx);
    switch_row(id, name, on, disabled, save, cx)
}

/// Radio buttons in a row. The options are values with their names; the ids are `<id>-<value>`.
pub fn choices(
    id: &'static str,
    name: &'static str,
    options: &[(&'static str, &'static str)],
    value: &str,
    disabled: bool,
    set: Set<String>,
    cx: &App,
) -> RadioGroup {
    let group = RadioGroup::new(id)
        .aria_label(name)
        .flex_row()
        .flex_wrap()
        .items_center()
        .gap(UiTheme::read(cx).space(4.))
        .value(value.to_owned())
        .disabled(disabled)
        .on_change(move |value, _, cx| {
            let value = value.to_string();
            save(move |settings| set(settings, value.clone()), cx)
        });
    options.iter().fold(group, |group, (value, name)| {
        let item = radio(format!("{id}-{value}"), value, *name, cx);
        group.item(item.h(UiTheme::read(cx).space(4.)))
    })
}

/// One of several small toggles, with a coloured dot if it stands for a colour.
pub fn chip(
    id: String,
    value: &str,
    name: &'static str,
    pressed: bool,
    dot: Option<Rgba>,
    cx: &App,
) -> ToggleGroupItem {
    let theme = UiTheme::read(cx);
    let primary = theme.colors.primary;
    let (border, fill) = if pressed {
        (primary, primary.opacity(0.1))
    } else {
        (theme.colors.input, primary.opacity(0.))
    };
    ToggleGroupItem::new(SharedString::from(id), value.to_owned())
        .aria_label(name)
        .h(theme.space(8.))
        .border_2()
        .border_color(border)
        .bg(fill)
        .text_size(theme.text(12.))
        .font_weight(FontWeight::MEDIUM)
        .whitespace_nowrap()
        .children(dot.map(|color| {
            div()
                .size(theme.space(3.))
                .rounded_full()
                .border_1()
                .border_color(theme.colors.border)
                .bg(color)
        }))
        .child(name)
}

/// The state of a drop-down for a setting. Keep the subscriptions.
pub fn select<V: 'static>(
    options: &[(&'static str, &'static str)],
    get: fn(&Settings) -> &str,
    set: Set<String>,
    window: &mut Window,
    cx: &mut Context<V>,
) -> (Entity<SelectState>, [Subscription; 2]) {
    let items = options
        .iter()
        .map(|(value, name)| SelectItem::new(*value, *name));
    let select = cx.new(|cx| SelectState::new(items, window, cx));
    let show = move |select: &Entity<SelectState>, window: &mut Window, cx: &mut App| {
        let value = SharedString::from(get(settings(cx)).to_owned());
        select.update(cx, |select, cx| {
            if select.value() != Some(&value) {
                select.set_value(Some(value), window, cx);
            }
        });
    };
    show(&select, window, cx);
    let shown = select.clone();
    let subscriptions = [
        cx.subscribe(&select, move |_, _, SelectEvent::Change(value), cx| {
            if let Some(value) = value.as_ref().map(ToString::to_string) {
                save(move |settings| set(settings, value.clone()), cx)
            }
        }),
        cx.observe_in(
            &AppState::get(cx).settings,
            window,
            move |_, _, window, cx| show(&shown, window, cx),
        ),
    ];
    (select, subscriptions)
}
