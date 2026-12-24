//! A primary button whose content gives way to another while the pointer is over it.

use crate::ui::theme::{UiTheme, primitives::focus, transition_value};
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, App, ElementId, Pixels, Window, div, px};
use std::rc::Rc;
use std::time::Duration;

const DISTANCE: Pixels = px(240.);
const DURATION: Duration = Duration::from_millis(500);

type ClickHandler = Rc<dyn Fn(&mut Window, &mut App)>;

#[derive(IntoElement)]
pub struct SlidingButton {
    id: ElementId,
    on_click: ClickHandler,
    hovered_content: AnyElement,
    children: Vec<AnyElement>,
}

impl SlidingButton {
    /// `hovered_content` comes in from the left.
    pub fn new(
        id: impl Into<ElementId>,
        hovered_content: impl IntoElement,
        on_click: impl Fn(&mut Window, &mut App) + 'static,
    ) -> Self {
        Self {
            id: id.into(),
            on_click: Rc::new(on_click),
            hovered_content: hovered_content.into_any_element(),
            children: Vec::new(),
        }
    }
}

impl ParentElement for SlidingButton {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

impl RenderOnce for SlidingButton {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = UiTheme::read(cx).clone();
        let part = |name: &'static str| ElementId::from((self.id.clone(), name));
        let hovered = window.use_keyed_state(part("hovered"), cx, |_, _| false);
        let target = if *hovered.read(cx) { 1. } else { 0. };
        let progress = transition_value(part("slide"), target, DURATION, window, cx);
        let ring = theme.clone();
        let on_click = self.on_click;
        gpui_kit::base::Button::new(self.id)
            .relative()
            .overflow_hidden()
            .px(theme.space(4.))
            .py(theme.space(2.))
            .rounded(theme.radius.md)
            .border_1()
            .border_color(theme.colors.primary)
            .bg(theme.colors.primary)
            .text_color(theme.colors.primary_foreground)
            .cursor_pointer()
            .focus_visible(move |style| focus::ring(style, &ring))
            .on_hover(move |inside, _, cx| {
                hovered.update(cx, |hovered, cx| {
                    *hovered = *inside;
                    cx.notify();
                })
            })
            .on_click(move |_, window, cx| on_click(window, cx))
            .child(
                div()
                    .relative()
                    .left(DISTANCE * progress)
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .children(self.children),
            )
            .child(
                div()
                    .absolute()
                    .top_0()
                    .bottom_0()
                    .w_full()
                    .left(-DISTANCE * (1. - progress))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(self.hovered_content),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui_kit::test::TestWindowExt as _;
    use gpui_kit::{Context, TestAppContext, TestSupportExt as _, VisualTestContext, point};

    struct Host(usize);

    impl Render for Host {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let host = cx.entity();
            let part = |id: &'static str| {
                div()
                    .id(id)
                    .test_support()
                    .w(px(100.))
                    .h(px(20.))
                    .into_any_element()
            };
            div().flex().child(
                SlidingButton::new("it", part("after"), move |_, cx| {
                    host.update(cx, |host, _| host.0 += 1)
                })
                .child(part("before")),
            )
        }
    }

    fn left(cx: &mut VisualTestContext, id: &'static str) -> Pixels {
        cx.update(|window, cx| {
            window.render_frame(cx);
            window.find(id).bounds().left()
        })
    }

    #[gpui_kit::test]
    fn hovering_swaps_the_contents(cx: &mut TestAppContext) {
        cx.update(crate::theme::init);
        let (host, cx) = cx.add_window_view(|_, _| Host(0));
        let (before, after) = (left(cx, "before"), left(cx, "after"));
        assert_eq!(before - after, DISTANCE);

        cx.simulate_mouse_move(point(px(20.), px(10.)), None, Default::default());
        left(cx, "before");
        // Two frames: the first one after the wait starts from the new time.
        for _ in 0..2 {
            cx.executor().advance_clock(DURATION);
            left(cx, "before");
        }
        assert_eq!(left(cx, "after"), before);
        assert_eq!(left(cx, "before"), before + DISTANCE);

        cx.update(|window, cx| window.click("it", cx));
        assert_eq!(host.read_with(cx, |host, _| host.0), 1);
    }
}
