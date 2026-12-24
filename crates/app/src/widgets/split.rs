//! Two panes side by side with a line between them that can be moved.

use crate::ui::theme::UiTheme;
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, DragMoveEvent, ElementId, Empty, KeyDownEvent, Orientation, Role,
    SharedString, TestSupportExt as _, Window, div, px, relative,
};
use std::ops::RangeInclusive;
use std::rc::Rc;

/// Neither pane can be made to disappear.
const SHARES: RangeInclusive<f32> = 0.2..=0.8;
const KEY_STEP: f32 = 0.02;

type ShareHandler = Rc<dyn Fn(f32, &mut Window, &mut App)>;

/// The owner keeps the first pane's share of the width, from 0 to 1.
#[derive(IntoElement)]
pub struct Split {
    id: SharedString,
    share: f32,
    first: AnyElement,
    second: AnyElement,
    on_move: ShareHandler,
}

impl Split {
    pub fn new(
        id: impl Into<SharedString>,
        share: f32,
        first: impl IntoElement,
        second: impl IntoElement,
        on_move: impl Fn(f32, &mut Window, &mut App) + 'static,
    ) -> Self {
        Self {
            id: id.into(),
            share,
            first: first.into_any_element(),
            second: second.into_any_element(),
            on_move: Rc::new(on_move),
        }
    }
}

struct Moving;

fn within_limits(share: f32) -> f32 {
    share.clamp(*SHARES.start(), *SHARES.end())
}

impl RenderOnce for Split {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = UiTheme::read(cx).clone();
        let colors = theme.colors;
        let share = self.share;
        let by_key = self.on_move.clone();
        let handle = div()
            .id(ElementId::from((
                ElementId::from(self.id.clone()),
                "handle",
            )))
            .test_support()
            .role(Role::Splitter)
            .aria_label("Resize the panels")
            .aria_orientation(Orientation::Vertical)
            .aria_numeric_value(f64::from(share * 100.))
            .tab_index(0)
            .absolute()
            .top_0()
            .left(px(-4.))
            .w(px(9.))
            .h_full()
            .flex()
            .items_center()
            .justify_center()
            .cursor_col_resize()
            .focus_visible(move |style| style.bg(colors.ring.opacity(0.5)))
            .on_drag(Moving, |_, _, _, cx| cx.new(|_| Empty))
            .on_key_down(move |event: &KeyDownEvent, window, cx| {
                let step = match event.keystroke.key.as_str() {
                    "left" => -KEY_STEP,
                    "right" => KEY_STEP,
                    _ => return,
                };
                cx.stop_propagation();
                by_key(within_limits(share + step), window, cx);
            })
            .child(
                div()
                    .w(px(4.))
                    .h(theme.space(6.))
                    .rounded(theme.radius.lg)
                    .bg(colors.border),
            );
        div()
            .id(ElementId::from(self.id))
            .test_support()
            .w_full()
            .flex()
            .on_drag_move(move |event: &DragMoveEvent<Moving>, window, cx| {
                let bounds = event.bounds;
                if bounds.size.width > px(0.) {
                    let share = (event.event.position.x - bounds.left()) / bounds.size.width;
                    (self.on_move)(within_limits(share), window, cx);
                }
            })
            .child(
                div()
                    .flex_none()
                    .w(relative(share))
                    .min_w_0()
                    .child(self.first),
            )
            .child(
                div()
                    .relative()
                    .flex_none()
                    .w(px(1.))
                    .bg(colors.border)
                    .child(handle),
            )
            .child(div().flex_1().min_w_0().child(self.second))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui_kit::test::TestWindowExt as _;
    use gpui_kit::{Context, TestAppContext, point, size};

    struct Panes(f32);

    impl Render for Panes {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let moved = cx.processor(|this: &mut Self, share, _, cx| {
                this.0 = share;
                cx.notify();
            });
            let pane = |id: &'static str| div().id(id).test_support().h(px(100.));
            Split::new(
                "split",
                self.0,
                pane("first"),
                pane("second"),
                move |share, window, cx| moved(share, window, cx),
            )
        }
    }

    #[gpui_kit::test]
    fn the_line_follows_the_pointer_and_the_arrow_keys(cx: &mut TestAppContext) {
        cx.update(crate::theme::init);
        let (panes, cx) = cx.add_window_view(|_, _| Panes(0.35));
        cx.simulate_resize(size(px(1000.), px(400.)));
        cx.run_until_parked();
        cx.update(|window, cx| {
            window.render_frame(cx);
            assert_eq!(window.find("first").bounds().size.width, px(350.));
            assert_eq!(window.find("second").bounds().size.width, px(649.));
            window.drag(point(px(350.), px(50.)), point(px(600.), px(60.)), cx);
        });
        panes.read_with(cx, |panes, _| assert!((panes.0 - 0.6).abs() < 0.001));
        cx.update(|window, cx| window.drag(point(px(600.), px(50.)), point(px(999.), px(50.)), cx));
        panes.read_with(cx, |panes, _| assert_eq!(panes.0, 0.8));
        cx.update(|window, cx| window.press("tab", cx));
        cx.simulate_keystrokes("left");
        panes.read_with(cx, |panes, _| assert!((panes.0 - 0.78).abs() < 0.001));
    }
}
