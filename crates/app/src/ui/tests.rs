//! What sets our components apart from gpuicn's: the sizes of shadcn's "Vega" style.

use super::button::{Button, ButtonSize};
use super::dialog::{DialogHandle, dialog, dialog_popup};
use super::input::{Input, InputState};
use super::select::{Select, SelectItem, SelectState};
use super::tabs::{Tab, Tabs};
use super::toast::{Notice, ToastState};
use super::toggle::{Toggle, ToggleSize};
use super::toggle_group::{ToggleGroup, ToggleGroupItem};
use gpui_kit::base::TestSupportExt as _;
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{
    AnyElement, App, AppContext as _, Context, Entity, InteractiveElement as _, IntoElement,
    ParentElement as _, Pixels, Render, Size, Styled as _, TestAppContext, VisualTestContext,
    Window, div, px, size,
};
use std::rc::Rc;
use std::time::Duration;

type Build = Rc<dyn Fn(&mut Window, &mut App) -> AnyElement>;

struct Host(Build);

impl Render for Host {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .flex()
            .flex_col()
            .items_start()
            .child((self.0)(window, cx))
    }
}

/// The size `id` gets in an 800 × 600 window.
fn measure(
    cx: &mut TestAppContext,
    id: &'static str,
    build: impl Fn(&mut Window, &mut App) -> AnyElement + 'static,
) -> Size<Pixels> {
    cx.update(crate::theme::init);
    let build: Build = Rc::new(build);
    let window = cx.open_window(size(px(800.), px(600.)), move |_, _| Host(build));
    cx.run_until_parked();
    VisualTestContext::from_window(window.into(), cx).update(|window, cx| {
        window.render_frame(cx);
        window.find(id).bounds().size
    })
}

fn height(
    cx: &mut TestAppContext,
    build: impl Fn(&mut Window, &mut App) -> AnyElement + 'static,
) -> f32 {
    measure(cx, "it", build).height.into()
}

#[gpui_kit::test]
fn button_heights(cx: &mut TestAppContext) {
    for (size, expected) in [
        (ButtonSize::Xs, 24.),
        (ButtonSize::Sm, 32.),
        (ButtonSize::Default, 36.),
        (ButtonSize::Lg, 40.),
    ] {
        let button = move |_: &mut Window, _: &mut App| {
            Button::new("it")
                .size(size)
                .label("Open")
                .into_any_element()
        };
        assert_eq!(height(cx, button), expected, "{size:?}");
    }
    for (size, expected) in [
        (ButtonSize::IconXs, 24.),
        (ButtonSize::IconSm, 32.),
        (ButtonSize::Icon, 36.),
        (ButtonSize::IconLg, 40.),
    ] {
        let measured = measure(cx, "it", move |_, _| {
            Button::new("it").size(size).into_any_element()
        });
        assert_eq!(
            measured,
            gpui_kit::size(px(expected), px(expected)),
            "{size:?}"
        );
    }
}

#[gpui_kit::test]
fn toggle_heights(cx: &mut TestAppContext) {
    for (size, expected) in [
        (ToggleSize::Sm, 32.),
        (ToggleSize::Default, 36.),
        (ToggleSize::Lg, 40.),
    ] {
        let toggle = move |_: &mut Window, _: &mut App| {
            Toggle::new("it").size(size).child("B").into_any_element()
        };
        assert_eq!(height(cx, toggle), expected, "{size:?}");
    }
    let item = |_: &mut Window, _: &mut App| {
        ToggleGroup::new("group")
            .item(ToggleGroupItem::new("it", "a").child("A"))
            .into_any_element()
    };
    assert_eq!(height(cx, item), 36.);
}

#[gpui_kit::test]
fn tabs_fill_their_list(cx: &mut TestAppContext) {
    let tab = |_: &mut Window, _: &mut App| {
        Tabs::new("tabs")
            .selected("a")
            .item(Tab::new("it", "a", "Selective"))
            .into_any_element()
    };
    // 36 px minus 3 px around it, minus one as in the web version.
    assert_eq!(height(cx, tab), 29.);
}

struct Fields {
    input: Entity<InputState>,
    select: Entity<SelectState>,
}

impl Render for Fields {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .child(Input::new(&self.input))
            .child(Select::new(&self.select))
    }
}

#[gpui_kit::test]
fn field_heights(cx: &mut TestAppContext) {
    cx.update(crate::theme::init);
    let (fields, cx) = cx.add_window_view(|window, cx| Fields {
        input: cx.new(|cx| InputState::new(window, cx)),
        select: cx.new(|cx| SelectState::new([SelectItem::new("mp4", "MP4")], window, cx)),
    });
    let ids = fields.read_with(cx, |fields, _| {
        (fields.input.entity_id(), fields.select.entity_id())
    });
    cx.update(|window, cx| {
        window.render_frame(cx);
        assert_eq!(window.find(("input", ids.0)).bounds().size.height, px(36.));
        assert_eq!(window.find(("select", ids.1)).bounds().size.height, px(36.));
    });
}

#[gpui_kit::test]
fn dialogs_are_448_wide(cx: &mut TestAppContext) {
    let handle = DialogHandle::new(false);
    let shown = handle.clone();
    cx.update(crate::theme::init);
    let window = cx.open_window(size(px(800.), px(600.)), move |_, _| {
        Host(Rc::new(move |window, cx| {
            let popup = dialog_popup("popup", "Trimmer", cx)
                .child(div().id("it").test_support().h(px(10.)));
            dialog("dialog", &shown, popup, window, cx).into_any_element()
        }))
    });
    VisualTestContext::from_window(window.into(), cx).update(|window, cx| {
        handle.open(window, cx);
        window.render_frame(cx);
        // 24 px and a border on both sides.
        assert_eq!(window.find("it").bounds().size.width, px(398.));
    });
}

#[gpui_kit::test]
fn only_the_front_toast_can_be_closed_until_they_spread_out(cx: &mut TestAppContext) {
    use gpui_kit::test::TestQueryExt as _;
    cx.update(crate::theme::init);
    let (toasts, cx) = cx.add_window_view(|_, cx| ToastState::new(cx));
    toasts.update(cx, |toasts, cx| {
        for id in ["back", "front"] {
            toasts.push(id, Notice::info(id).persistent(), cx);
        }
    });
    let settle = |cx: &mut VisualTestContext| {
        for _ in 0..3 {
            cx.executor().advance_clock(Duration::from_secs(1));
            cx.update(|window, cx| window.render_frame(cx));
        }
        cx.update(|window, _| window.find_all_by_label("Close notification").len())
    };
    assert_eq!(settle(cx), 1);
    let front = cx.update(|window, _| window.find("front").bounds().center());
    cx.simulate_mouse_move(front, None, Default::default());
    assert_eq!(settle(cx), 2);
}

#[gpui_kit::test]
fn toasts_are_356_wide_in_the_bottom_right_corner(cx: &mut TestAppContext) {
    cx.update(crate::theme::init);
    let (toasts, cx) = cx.add_window_view(|_, cx| ToastState::new(cx));
    toasts.update(cx, |toasts, cx| {
        toasts.push("it", Notice::success("Saved").description("All good"), cx)
    });
    // It slides in first.
    for _ in 0..3 {
        cx.executor().advance_clock(Duration::from_secs(1));
        cx.update(|window, cx| window.render_frame(cx));
    }
    cx.update(|window, cx| {
        window.render_frame(cx);
        let toast = window.find("it").bounds();
        let viewport = window.viewport_size();
        assert_eq!(toast.size.width, px(356.));
        assert_eq!(viewport.width - toast.right(), px(24.));
        assert_eq!(viewport.height - toast.bottom(), px(24.));
    });
}
