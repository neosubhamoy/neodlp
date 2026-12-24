//! A text field for a setting that is checked while typing and saved with a button.

use crate::state::AppState;
use crate::ui::button::Button;
use crate::ui::input::{Input, InputEvent, InputState};
use crate::ui::theme::{
    UiTheme,
    primitives::{control, text},
};
use crate::widgets::number_input::{Step, step_button};
use gpui_kit::prelude::*;
use gpui_kit::{
    App, Context, Div, ElementId, Entity, EventEmitter, SharedString, Subscription,
    TestSupportExt as _, Window, div,
};

/// Enter was pressed.
pub struct Submitted;

pub struct FormField {
    input: Entity<InputState>,
    id: &'static str,
    /// Its accessible name.
    name: &'static str,
    number: bool,
    saved: fn(&App) -> String,
    check: fn(&str) -> Option<String>,
    /// What is saved, and how often the settings were reset.
    known: (String, usize),
    _subscriptions: [Subscription; 3],
}

/// Whether the field can be used.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Access {
    pub disabled: bool,
    pub read_only: bool,
}

impl EventEmitter<Submitted> for FormField {}

impl FormField {
    /// `check` returns what is wrong with a text.
    pub fn new(
        id: &'static str,
        name: &'static str,
        placeholder: &'static str,
        saved: fn(&App) -> String,
        check: fn(&str) -> Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let app = AppState::get(cx);
        let input = cx.new(|cx| InputState::new(window, cx).placeholder(placeholder));
        let text = saved(cx);
        input.update(cx, |input, cx| input.set_value(text.clone(), window, cx));
        let subscriptions = [
            cx.subscribe(&input, |_, _, event: &InputEvent, cx| match event {
                InputEvent::Change => cx.notify(),
                InputEvent::PressEnter { .. } => cx.emit(Submitted),
                _ => {}
            }),
            cx.observe_in(&app.settings, window, |this, _, window, cx| {
                this.sync(window, cx)
            }),
            cx.observe_in(&app.tools, window, |this, _, window, cx| {
                this.sync(window, cx)
            }),
        ];
        Self {
            input,
            id,
            name,
            number: false,
            saved,
            check,
            known: (text, app.settings.read(cx).resets()),
            _subscriptions: subscriptions,
        }
    }

    /// Adds buttons to lower and raise it.
    pub fn number(mut self) -> Self {
        self.number = true;
        self
    }

    /// Shows what is saved after that has changed, or after a reset.
    fn sync(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let resets = AppState::get(cx).settings.read(cx).resets();
        let now = ((self.saved)(cx), resets);
        if now != self.known {
            self.known = now;
            self.set_text(self.known.0.clone(), window, cx);
        }
    }

    pub fn set_text(&mut self, text: String, window: &mut Window, cx: &mut Context<Self>) {
        self.input.update(cx, |input, cx| {
            if input.value() != text {
                input.set_value(text, window, cx);
            }
        });
        cx.notify();
    }

    pub fn text(&self, cx: &App) -> String {
        self.input.read(cx).value().to_string()
    }

    pub fn is_changed(&self, cx: &App) -> bool {
        let text = self.text(cx);
        let same_number = || {
            let (typed, saved) = (text.trim().parse::<f64>(), self.known.0.parse::<f64>());
            typed.is_ok() && typed == saved
        };
        text != self.known.0 && !(self.number && same_number())
    }

    /// What is wrong with what was typed.
    pub fn error(&self, cx: &App) -> Option<String> {
        let check = || (self.check)(&self.text(cx));
        self.is_changed(cx).then(check).flatten()
    }

    /// Whether there is something new to save.
    pub fn can_save(&self, cx: &App) -> bool {
        self.is_changed(cx) && (self.check)(&self.text(cx)).is_none()
    }

    fn step(&mut self, by: f64, window: &mut Window, cx: &mut Context<Self>) {
        let value = self.text(cx).trim().parse::<f64>().unwrap_or(0.);
        self.set_text((value + by).max(0.).to_string(), window, cx);
    }
}

/// The field, a note under it and `error` in red.
pub fn form_field(
    field: &Entity<FormField>,
    note: Option<String>,
    error: Option<String>,
    access: Access,
    cx: &App,
) -> Div {
    let theme = UiTheme::read(cx);
    let state = field.read(cx);
    let (id, blocked) = (state.id, access.disabled || access.read_only);
    let input = Input::new(&state.input)
        .aria_label(state.name)
        .disabled(access.disabled)
        .read_only(access.read_only)
        .invalid(error.is_some());
    let control = if state.number {
        let value = state.text(cx).trim().parse::<f64>().unwrap_or(0.);
        let button = |step: Step, blocked: bool| {
            let (part, by) = match step {
                Step::Down => ("lower", -1.),
                Step::Up => ("raise", 1.),
            };
            let field = field.clone();
            step_button(
                ElementId::from(SharedString::from(format!("{id}-{part}"))),
                step,
                blocked,
                move |_, window, cx| field.update(cx, |field, cx| field.step(by, window, cx)),
                theme,
            )
        };
        control::frame(div(), theme, error.is_some())
            .w_full()
            .h(theme.space(9.))
            .flex()
            .items_center()
            .overflow_hidden()
            .child(div().flex_1().min_w_0().child(input.bordered(false)))
            .child(button(Step::Down, blocked || value <= 0.))
            .child(button(Step::Up, blocked))
    } else {
        div().child(input)
    };
    div()
        .flex_1()
        .min_w_0()
        .flex()
        .flex_col()
        .gap(theme.space(3.))
        .child(control)
        .children(note.map(|note| super::rows::status(note, cx)))
        .children(error.map(|error| error_text(id, error, cx)))
}

pub fn error_text(id: &str, error: String, cx: &App) -> impl IntoElement {
    let theme = UiTheme::read(cx);
    text::sm(div(), theme)
        .id(SharedString::from(format!("{id}-error")))
        .test_support()
        .aria_label(SharedString::from(error.clone()))
        .text_color(theme.colors.destructive)
        .child(error)
}

/// Fields with the button that saves them.
pub fn form_row(fields: impl IntoIterator<Item = Div>, button: Button, cx: &App) -> Div {
    let gap = UiTheme::read(cx).space(4.);
    div()
        .w_full()
        .flex()
        .items_start()
        .gap(gap)
        .children(fields)
        .child(button.flex_none())
}
