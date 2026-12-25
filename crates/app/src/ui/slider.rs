//! A slider with one or two thumbs. gpuicn's takes a single value only.

use super::theme::{
    UiTheme, apply_style,
    primitives::{disabled, focus::shadow},
};
use gpui_kit::accesskit::ActionData;
use gpui_kit::{
    AccessibleAction, App, Bounds, ElementId, FocusHandle, InteractiveElement as _, IntoElement,
    MouseButton, MouseMoveEvent, MouseUpEvent, ParentElement as _, Pixels, RenderOnce, Role,
    SharedString, StatefulInteractiveElement as _, StyleRefinement, Styled, Window,
    base::TestSupportExt as _, canvas, div, prelude::FluentBuilder as _, px, relative, white,
};
use std::rc::Rc;

/// Where thumbs may stand.
#[derive(Debug, Clone, Copy)]
struct Span {
    min: f64,
    max: f64,
    step: f64,
    /// Kept between two thumbs.
    gap: f64,
}

impl Span {
    /// `values` with one thumb as close to `target` as it can get.
    fn moved(&self, values: &[f64], thumb: usize, target: f64) -> Vec<f64> {
        let low = match thumb.checked_sub(1) {
            Some(previous) => values[previous] + self.gap,
            None => self.min,
        };
        let high = values
            .get(thumb + 1)
            .map_or(self.max, |next| next - self.gap);
        let snapped = if target >= self.max {
            self.max
        } else {
            self.min + ((target - self.min) / self.step).round() * self.step
        };
        let mut values = values.to_vec();
        values[thumb] = snapped.min(high).max(low);
        values
    }

    fn nearest(&self, values: &[f64], target: f64) -> usize {
        let distance = |index: usize| (values[index] - target).abs();
        let closer = |best: usize, index: usize| {
            let tie = distance(index) == distance(best) && target > values[index];
            if distance(index) < distance(best) || tie {
                index
            } else {
                best
            }
        };
        (1..values.len()).fold(0, closer)
    }

    fn fraction(&self, value: f64) -> f32 {
        if self.max <= self.min {
            return 0.;
        }
        ((value - self.min) / (self.max - self.min)).clamp(0., 1.) as f32
    }
}

struct Retained {
    /// Where the thumbs' centers can be.
    travel: Bounds<Pixels>,
    dragged: Option<usize>,
    focus: Vec<FocusHandle>,
}

type ChangeHandler = Rc<dyn Fn(&[f64], &mut Window, &mut App)>;

/// The owner keeps the values, in rising order, and stores what `on_change` reports.
#[derive(IntoElement)]
pub struct Slider {
    id: ElementId,
    span: Span,
    values: Vec<f64>,
    buffered: Option<f64>,
    disabled: bool,
    label: Option<SharedString>,
    on_change: Option<ChangeHandler>,
    style: StyleRefinement,
}

impl Slider {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            span: Span {
                min: 0.,
                max: 100.,
                step: 1.,
                gap: 0.,
            },
            values: vec![0.],
            buffered: None,
            disabled: false,
            label: None,
            on_change: None,
            style: StyleRefinement::default(),
        }
    }

    pub fn range(mut self, min: f64, max: f64) -> Self {
        (self.span.min, self.span.max) = (min, max);
        self
    }

    pub fn step(mut self, step: f64) -> Self {
        assert!(step > 0.);
        self.span.step = step;
        self
    }

    /// The smallest distance between two thumbs.
    pub fn min_gap(mut self, gap: f64) -> Self {
        self.span.gap = gap;
        self
    }

    pub fn value(self, value: f64) -> Self {
        self.values(vec![value])
    }

    /// One thumb per value.
    pub fn values(mut self, values: Vec<f64>) -> Self {
        assert!(!values.is_empty());
        self.values = values;
        self
    }

    /// Shows more faintly how far a video is loaded.
    pub fn buffered(mut self, value: f64) -> Self {
        self.buffered = Some(value);
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    pub fn aria_label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = Some(label.into());
        self
    }

    pub fn on_change(mut self, handler: impl Fn(&[f64], &mut Window, &mut App) + 'static) -> Self {
        self.on_change = Some(Rc::new(handler));
        self
    }
}

impl Styled for Slider {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

fn thumb_id(slider: &ElementId, index: usize) -> ElementId {
    ElementId::from((slider.clone(), index.to_string()))
}

/// Moves a thumb and reports it if that changed anything.
type Move = Rc<dyn Fn(usize, f64, &mut Window, &mut App)>;

impl RenderOnce for Slider {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = UiTheme::read(cx).clone();
        let colors = theme.colors;
        let span = self.span;
        let values = self.values;
        let enabled = !self.disabled;
        let thumb = theme.space(4.);

        let count = values.len();
        let retained = window.use_keyed_state(
            ElementId::from((self.id.clone(), "retained")),
            cx,
            |_, _| Retained {
                travel: Bounds::default(),
                dragged: None,
                focus: Vec::new(),
            },
        );
        let handles = retained.update(cx, |retained, cx| {
            retained
                .focus
                .resize_with(count, || cx.focus_handle().tab_stop(true));
            retained.focus.clone()
        });

        let set: Move = {
            let values = values.clone();
            let on_change = self.on_change;
            Rc::new(move |index, target, window, cx| {
                let moved = span.moved(&values, index, target);
                if let Some(on_change) = on_change.as_ref().filter(|_| moved != values) {
                    on_change(&moved, window, cx);
                }
            })
        };
        let value_at = {
            let retained = retained.clone();
            move |x: Pixels, cx: &App| {
                let travel = retained.read(cx).travel;
                let fraction = (x - travel.left()) / travel.size.width.max(px(1.));
                span.min + f64::from(fraction.clamp(0., 1.)) * (span.max - span.min)
            }
        };

        // Follows the pointer wherever it goes while a thumb is held.
        let tracker = canvas(
            {
                let retained = retained.clone();
                move |bounds, _, cx| retained.update(cx, |retained, _| retained.travel = bounds)
            },
            {
                let (retained, set, value_at) = (retained.clone(), set.clone(), value_at.clone());
                move |_, _, window, _| {
                    window.on_mouse_event({
                        let retained = retained.clone();
                        move |event: &MouseMoveEvent, phase, window, cx| {
                            let Some(index) = retained.read(cx).dragged else {
                                return;
                            };
                            if !phase.bubble() {
                                return;
                            }
                            if event.pressed_button != Some(MouseButton::Left) {
                                retained.update(cx, |retained, _| retained.dragged = None);
                                return;
                            }
                            set(index, value_at(event.position.x, cx), window, cx);
                        }
                    });
                    window.on_mouse_event(move |_: &MouseUpEvent, _, _, cx| {
                        retained.update(cx, |retained, _| retained.dragged = None);
                    });
                }
            },
        )
        .absolute()
        .size_full();

        let fractions: Vec<f32> = values.iter().map(|value| span.fraction(*value)).collect();
        let filled = div()
            .absolute()
            .top(theme.space(1.25))
            .h(theme.space(1.5))
            .bg(colors.primary)
            .right(relative(1. - fractions[count - 1]))
            .map(|filled| match count {
                1 => filled.left(-thumb / 2.).rounded_full(),
                _ => filled.left(relative(fractions[0])),
            });

        let buffered = self.buffered.map(|value| {
            let fraction = span.fraction(value);
            div()
                .id(ElementId::from(SharedString::from(format!(
                    "{}-buffered",
                    self.id
                ))))
                .test_support()
                .absolute()
                .top(theme.space(1.25))
                .h(theme.space(1.5))
                .left(-thumb / 2.)
                .right(relative(1. - fraction))
                // Thumbs stop before the end of the bar, but this has to fill it.
                .mr(-thumb / 2. * fraction)
                .rounded_full()
                .bg(colors.primary.opacity(0.35))
        });

        let thumbs = handles.iter().enumerate().map(|(index, handle)| {
            let value = values[index];
            let ring = shadow(theme.control().ring);
            let press = retained.clone();
            let keys = set.clone();
            let step_by = |steps: f64| {
                let set = set.clone();
                move |_: Option<&ActionData>, window: &mut Window, cx: &mut App| {
                    set(index, value + steps * span.step, window, cx)
                }
            };
            div()
                .id(thumb_id(&self.id, index))
                .test_support()
                .role(Role::Slider)
                .when_some(self.label.clone(), |thumb, label| thumb.aria_label(label))
                .aria_numeric_value(value)
                .aria_min_numeric_value(span.min)
                .aria_max_numeric_value(span.max)
                .aria_numeric_value_step(span.step)
                .aria_orientation(gpui_kit::Orientation::Horizontal)
                .absolute()
                .top_0()
                .left(relative(fractions[index]))
                .ml(-thumb / 2.)
                .size(thumb)
                .rounded_full()
                .border_1()
                .border_color(colors.primary)
                .bg(white())
                .shadow(theme.shadows.sm.to_vec())
                .when(enabled, |thumb| {
                    thumb
                        .track_focus(handle)
                        .hover({
                            let ring = ring.clone();
                            move |style| style.shadow(ring)
                        })
                        .focus_visible(move |style| style.shadow(ring))
                        .on_mouse_down(MouseButton::Left, move |_, _, cx| {
                            press.update(cx, |retained, _| retained.dragged = Some(index));
                        })
                        .on_key_down(move |event, window, cx| {
                            if event.keystroke.modifiers.modified() {
                                return;
                            }
                            let target = match event.keystroke.key.as_str() {
                                "right" | "up" => value + span.step,
                                "left" | "down" => value - span.step,
                                "pageup" => value + span.step * 10.,
                                "pagedown" => value - span.step * 10.,
                                "home" => span.min,
                                "end" => span.max,
                                _ => return,
                            };
                            keys(index, target, window, cx);
                            cx.stop_propagation();
                        })
                        .on_a11y_action(AccessibleAction::Increment, step_by(1.))
                        .on_a11y_action(AccessibleAction::Decrement, step_by(-1.))
                })
        });
        let thumbs: Vec<_> = thumbs.collect();

        let root = div()
            .id(self.id)
            .test_support()
            .relative()
            .w_full()
            .h(thumb)
            .map(|root| disabled::interactive(root, !enabled))
            .when(enabled, |root| {
                let (retained, values) = (retained.clone(), values.clone());
                root.on_mouse_down(MouseButton::Left, move |event, window, cx| {
                    if retained.read(cx).dragged.is_some() {
                        // A thumb took it, and stays where it is until the pointer moves.
                        return;
                    }
                    let target = value_at(event.position.x, cx);
                    let index = span.nearest(&values, target);
                    retained.update(cx, |retained, cx| {
                        retained.dragged = Some(index);
                        retained.focus[index].focus(window, cx);
                    });
                    set(index, target, window, cx);
                })
            })
            .child(
                div()
                    .absolute()
                    .left_0()
                    .right_0()
                    .top(theme.space(1.25))
                    .h(theme.space(1.5))
                    .rounded_full()
                    .bg(colors.muted),
            )
            .child(
                div()
                    .absolute()
                    .top_0()
                    .bottom_0()
                    .left(thumb / 2.)
                    .right(thumb / 2.)
                    .child(tracker)
                    .children(buffered)
                    .child(filled)
                    .children(thumbs),
            );
        apply_style(root, &self.style)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui_kit::test::TestWindowExt as _;
    use gpui_kit::{Context, Entity, Render, TestAppContext, VisualTestContext, point};

    const SPAN: Span = Span {
        min: 0.,
        max: 100.,
        step: 1.,
        gap: 1.,
    };

    #[test]
    fn a_thumb_stays_on_its_steps_and_inside_the_range() {
        let span = Span {
            min: 1.,
            max: 6.,
            step: 2.,
            gap: 0.,
        };
        assert_eq!(span.moved(&[1.], 0, 2.4), vec![3.]);
        assert_eq!(span.moved(&[1.], 0, 1.9), vec![1.]);
        assert_eq!(span.moved(&[1.], 0, -5.), vec![1.]);
        // The end is reachable although no step lands on it.
        assert_eq!(span.moved(&[1.], 0, 99.), vec![6.]);
    }

    #[test]
    fn two_thumbs_keep_their_distance() {
        assert_eq!(SPAN.moved(&[10., 20.], 0, 50.), vec![19., 20.]);
        assert_eq!(SPAN.moved(&[10., 20.], 1, 5.), vec![10., 11.]);
        assert_eq!(SPAN.moved(&[10., 20.], 0, 4.), vec![4., 20.]);
    }

    #[test]
    fn the_nearest_thumb_takes_the_press() {
        assert_eq!(SPAN.nearest(&[10., 20.], 12.), 0);
        assert_eq!(SPAN.nearest(&[10., 20.], 18.), 1);
        assert_eq!(SPAN.nearest(&[10.], 90.), 0);
        // Both in one place: the one that can move there.
        assert_eq!(SPAN.nearest(&[10., 10.], 40.), 1);
        assert_eq!(SPAN.nearest(&[10., 10.], 4.), 0);
    }

    #[test]
    fn an_empty_range_draws_at_its_start() {
        let span = Span { max: 0., ..SPAN };
        assert_eq!(span.fraction(0.), 0.);
    }

    struct Host(Vec<f64>, bool);

    impl Render for Host {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            div().w(px(216.)).child(
                Slider::new("trim")
                    .range(0., 100.)
                    .min_gap(1.)
                    .values(self.0.clone())
                    .disabled(self.1)
                    .on_change(cx.listener(|host, values: &[f64], _, cx| {
                        host.0 = values.to_vec();
                        cx.notify();
                    })),
            )
        }
    }

    fn open(cx: &mut TestAppContext, disabled: bool) -> (Entity<Host>, &mut VisualTestContext) {
        cx.update(crate::theme::init);
        cx.add_window_view(|_, _| Host(vec![20., 60.], disabled))
    }

    #[gpui_kit::test]
    fn dragging_moves_one_thumb(cx: &mut TestAppContext) {
        let (host, cx) = open(cx, false);
        cx.update(|window, cx| {
            window.render_frame(cx);
            // Thumbs travel over 200 px, 8 px in from both ends.
            let from = window.find(thumb_id(&"trim".into(), 0)).bounds().center();
            assert_eq!(from.x, px(48.));
            window.drag(from, point(px(88.), from.y + px(40.)), cx);
        });
        assert_eq!(host.read_with(cx, |host, _| host.0.clone()), vec![40., 60.]);
        // Released: moving on changes nothing.
        cx.simulate_mouse_move(point(px(20.), px(10.)), None, Default::default());
        assert_eq!(host.read_with(cx, |host, _| host.0.clone()), vec![40., 60.]);
    }

    #[gpui_kit::test]
    fn keys_move_the_focused_thumb(cx: &mut TestAppContext) {
        let (host, cx) = open(cx, false);
        cx.update(|window, cx| {
            window.render_frame(cx);
            window.click(thumb_id(&"trim".into(), 1), cx);
            window.press("left", cx);
            window.press("left", cx);
        });
        assert_eq!(host.read_with(cx, |host, _| host.0.clone()), vec![20., 58.]);
        cx.update(|window, cx| window.press("end", cx));
        assert_eq!(
            host.read_with(cx, |host, _| host.0.clone()),
            vec![20., 100.]
        );
        cx.update(|window, cx| window.press("home", cx));
        assert_eq!(host.read_with(cx, |host, _| host.0.clone()), vec![20., 21.]);
    }

    #[gpui_kit::test]
    fn a_disabled_slider_stays_put(cx: &mut TestAppContext) {
        let (host, cx) = open(cx, true);
        cx.update(|window, cx| {
            window.render_frame(cx);
            let from = window.find(thumb_id(&"trim".into(), 0)).bounds().center();
            window.drag(from, point(px(88.), from.y), cx);
        });
        assert_eq!(host.read_with(cx, |host, _| host.0.clone()), vec![20., 60.]);
    }
}
