//! A text field for a number, with buttons to lower and raise it.

use crate::ui::input::{Input, InputEvent, InputState};
use crate::ui::theme::{
    UiTheme,
    primitives::{control, disabled as disabled_style},
};
use gpui_icons::{LucideIcon, lucide};
use gpui_kit::prelude::*;
use gpui_kit::{
    App, ClickEvent, Context, ElementId, Entity, EventEmitter, Focusable as _, SharedString,
    Subscription, Window, div,
};

/// The user chose another number.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Changed(pub f64);

pub struct NumberInput {
    input: Entity<InputState>,
    label: SharedString,
    value: f64,
    min: f64,
    max: f64,
    disabled: bool,
    invalid: bool,
    _subscription: Subscription,
}

impl EventEmitter<Changed> for NumberInput {}

impl NumberInput {
    /// `label` is its accessible name.
    pub fn new(
        label: impl Into<SharedString>,
        value: f64,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let input = cx.new(|cx| InputState::new(window, cx));
        input.update(cx, |input, cx| {
            input.set_value(value.to_string(), window, cx)
        });
        let subscription = cx.subscribe_in(&input, window, Self::edited);
        Self {
            input,
            label: label.into(),
            value,
            min: 0.,
            max: f64::INFINITY,
            disabled: false,
            invalid: false,
            _subscription: subscription,
        }
    }

    pub fn value(&self) -> f64 {
        self.value
    }

    /// Whether keys go into the text.
    pub fn is_typing(&self, window: &Window, cx: &App) -> bool {
        self.input.focus_handle(cx).is_focused(window)
    }

    /// Doesn't report a change.
    pub fn set_value(&mut self, value: f64, window: &mut Window, cx: &mut Context<Self>) {
        if self.value != value {
            self.value = value;
            self.show_value(window, cx);
        }
    }

    pub fn set_range(&mut self, min: f64, max: f64, cx: &mut Context<Self>) {
        if (self.min, self.max) != (min, max) {
            (self.min, self.max) = (min, max);
            cx.notify();
        }
    }

    pub fn set_disabled(&mut self, disabled: bool, cx: &mut Context<Self>) {
        if self.disabled != disabled {
            self.disabled = disabled;
            cx.notify();
        }
    }

    pub fn set_invalid(&mut self, invalid: bool, cx: &mut Context<Self>) {
        if self.invalid != invalid {
            self.invalid = invalid;
            cx.notify();
        }
    }

    fn show_value(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let text = self.value.to_string();
        self.input.update(cx, |input, cx| {
            if input.value() != text {
                input.set_value(text, window, cx);
            }
        });
        cx.notify();
    }

    fn choose(&mut self, value: f64, cx: &mut Context<Self>) {
        if self.value != value {
            self.value = value;
            cx.emit(Changed(value));
            cx.notify();
        }
    }

    fn edited(
        &mut self,
        input: &Entity<InputState>,
        event: &InputEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let typed = input.read(cx).value().trim().parse::<f64>().ok();
        let typed = typed.filter(|value| value.is_finite());
        match event {
            // A number out of range may be the start of one that isn't, so it can stay for now.
            InputEvent::Change => {
                if let Some(value) = typed.filter(|value| (self.min..=self.max).contains(value)) {
                    self.choose(value, cx);
                }
            }
            InputEvent::Blur | InputEvent::PressEnter { .. } => {
                if let Some(value) = typed {
                    self.choose(value.min(self.max).max(self.min), cx);
                }
                self.show_value(window, cx);
            }
            InputEvent::Focus => {}
        }
    }

    fn step(&mut self, by: f64, window: &mut Window, cx: &mut Context<Self>) {
        self.choose((self.value + by).min(self.max).max(self.min), cx);
        self.show_value(window, cx);
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    Down,
    Up,
}

/// One of the buttons at the end of a number field.
pub fn step_button(
    id: impl Into<ElementId>,
    step: Step,
    blocked: bool,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    theme: &UiTheme,
) -> impl IntoElement {
    let colors = theme.colors;
    let (label, icon) = match step {
        Step::Down => ("Decrement", LucideIcon::Minus),
        Step::Up => ("Increment", LucideIcon::Plus),
    };
    gpui_kit::base::Button::new(id)
        .accessibility_label(label)
        .disabled(blocked)
        .focusable(false)
        .h_full()
        .px(theme.space(2.))
        .flex()
        .items_center()
        .border_l_1()
        .border_color(colors.border)
        .group("step")
        .map(|button| disabled_style::interactive(button, blocked))
        .when(!blocked, |button| {
            button
                .hover(move |style| style.bg(colors.muted))
                .on_click(on_click)
        })
        .child(
            lucide(icon)
                .size(theme.space(3.5))
                .text_color(colors.muted_foreground)
                .when(!blocked, |icon| {
                    icon.group_hover("step", move |style| style.text_color(colors.foreground))
                }),
        )
}

impl Render for NumberInput {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = UiTheme::read(cx).clone();
        let lower = step_button(
            "lower",
            Step::Down,
            self.disabled || self.value <= self.min,
            cx.listener(|this, _, window, cx| this.step(-1., window, cx)),
            &theme,
        );
        let raise = step_button(
            "raise",
            Step::Up,
            self.disabled || self.value >= self.max,
            cx.listener(|this, _, window, cx| this.step(1., window, cx)),
            &theme,
        );
        let input = Input::new(&self.input)
            .aria_label(self.label.clone())
            .bordered(false)
            .disabled(self.disabled);
        control::frame(div(), &theme, self.invalid)
            .w_full()
            .h(theme.space(9.))
            .flex()
            .items_center()
            .overflow_hidden()
            .child(div().flex_1().min_w_0().child(input))
            .child(lower)
            .child(raise)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui_kit::test::TestWindowExt as _;
    use gpui_kit::{TestAppContext, VisualTestContext};
    use std::cell::RefCell;
    use std::rc::Rc;

    type Reported = Rc<RefCell<Vec<f64>>>;

    fn open(cx: &mut TestAppContext) -> (Entity<NumberInput>, Reported, &mut VisualTestContext) {
        cx.update(crate::theme::init);
        let (field, cx) = cx.add_window_view(|window, cx| {
            let mut field = NumberInput::new("Start", 5., window, cx);
            field.set_range(3., 12., cx);
            field
        });
        let reported = Reported::default();
        cx.update(|window, cx| {
            let reported = reported.clone();
            cx.subscribe(&field, move |_, Changed(value), _| {
                reported.borrow_mut().push(*value)
            })
            .detach();
            window.render_frame(cx);
        });
        (field, reported, cx)
    }

    fn text(field: &Entity<NumberInput>, cx: &mut VisualTestContext) -> String {
        field.read_with(cx, |field, cx| field.input.read(cx).value().to_string())
    }

    fn type_over(field: &Entity<NumberInput>, new: &str, cx: &mut VisualTestContext) {
        let input = field.read_with(cx, |field, _| field.input.clone());
        cx.update(|window, cx| {
            input.focus_handle(cx).focus(window, cx);
            window.render_frame(cx);
        });
        cx.simulate_keystrokes("secondary-a");
        cx.simulate_input(new);
        cx.run_until_parked();
    }

    #[gpui_kit::test]
    fn the_buttons_stop_at_the_ends(cx: &mut TestAppContext) {
        let (field, reported, cx) = open(cx);
        for id in ["lower", "lower", "lower", "raise"] {
            cx.update(|window, cx| {
                window.render_frame(cx);
                window.click(id, cx);
            });
        }
        assert_eq!(*reported.borrow(), [4., 3., 4.]);
        assert_eq!(text(&field, cx), "4");
    }

    #[gpui_kit::test]
    fn typing_reports_only_numbers_in_range(cx: &mut TestAppContext) {
        let (field, reported, cx) = open(cx);
        // The 1 on its own is too small.
        type_over(&field, "11", cx);
        assert_eq!(*reported.borrow(), [11.]);
        type_over(&field, "99", cx);
        assert_eq!(*reported.borrow(), [11., 9.]);
        cx.simulate_keystrokes("enter");
        cx.run_until_parked();
        assert_eq!(*reported.borrow(), [11., 9., 12.]);
        assert_eq!(text(&field, cx), "12");
    }

    #[gpui_kit::test]
    fn leaving_nonsense_brings_the_number_back(cx: &mut TestAppContext) {
        let (field, reported, cx) = open(cx);
        type_over(&field, "abc", cx);
        cx.simulate_keystrokes("enter");
        cx.run_until_parked();
        assert_eq!(text(&field, cx), "5");
        assert!(reported.borrow().is_empty());
    }

    #[gpui_kit::test]
    fn a_new_value_from_outside_is_shown_but_not_reported(cx: &mut TestAppContext) {
        let (field, reported, cx) = open(cx);
        cx.update(|window, cx| {
            field.update(cx, |field, cx| field.set_value(7., window, cx));
        });
        cx.run_until_parked();
        assert_eq!(text(&field, cx), "7");
        assert!(reported.borrow().is_empty());
    }

    #[gpui_kit::test]
    fn a_disabled_field_ignores_its_buttons(cx: &mut TestAppContext) {
        let (field, reported, cx) = open(cx);
        cx.update(|window, cx| {
            field.update(cx, |field, cx| field.set_disabled(true, cx));
            window.render_frame(cx);
            window.click("raise", cx);
        });
        assert!(reported.borrow().is_empty());
    }
}
