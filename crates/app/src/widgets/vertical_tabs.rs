//! Tabs below each other, each with an icon.

use crate::ui::theme::{
    RovingFocus, ThemeMode, UiTheme,
    primitives::{focus, text},
};
use gpui_icons::{LucideIcon, lucide};
use gpui_kit::prelude::*;
use gpui_kit::{App, Axis, ElementId, FontWeight, Orientation, Role, SharedString, Window, div};
use std::rc::Rc;

type SelectHandler<T> = Rc<dyn Fn(T, &mut Window, &mut App)>;

#[derive(Debug, Clone, Copy)]
pub struct VerticalTab<T> {
    pub id: &'static str,
    pub value: T,
    pub title: &'static str,
    pub icon: LucideIcon,
}

#[derive(IntoElement)]
pub struct VerticalTabs<T: Copy + PartialEq + 'static> {
    id: &'static str,
    label: &'static str,
    tabs: Vec<VerticalTab<T>>,
    selected: T,
    on_select: SelectHandler<T>,
}

impl<T: Copy + PartialEq + 'static> VerticalTabs<T> {
    pub fn new(
        id: &'static str,
        label: &'static str,
        tabs: impl IntoIterator<Item = VerticalTab<T>>,
        selected: T,
        on_select: impl Fn(T, &mut Window, &mut App) + 'static,
    ) -> Self {
        Self {
            id,
            label,
            tabs: tabs.into_iter().collect(),
            selected,
            on_select: Rc::new(on_select),
        }
    }
}

impl<T: Copy + PartialEq + 'static> RenderOnce for VerticalTabs<T> {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = UiTheme::read(cx).clone();
        let colors = theme.colors;
        let dark = theme.mode == ThemeMode::Dark;
        let ids: Vec<_> = self
            .tabs
            .iter()
            .map(|tab| (ElementId::from(tab.id), false))
            .collect();
        let selected = self.tabs.iter().position(|tab| tab.value == self.selected);
        let roving = RovingFocus::new(self.id.into(), &ids, selected, window, cx);
        let count = self.tabs.len();
        let values: Vec<_> = self.tabs.iter().map(|tab| tab.value).collect();
        let tabs = self.tabs.into_iter().enumerate().map(|(index, tab)| {
            let active = Some(index) == selected;
            let color = match (active, dark) {
                (true, _) => colors.foreground,
                (false, true) => colors.muted_foreground,
                (false, false) => colors.foreground.opacity(0.6),
            };
            let group = SharedString::from(tab.id);
            let ring = theme.clone();
            let on_select = self.on_select.clone();
            let focus = roving.handles[index].clone();
            gpui_kit::base::Tab::new(tab.id)
                .accessibility_label(tab.title)
                .selected(active)
                .set_position(index + 1, count)
                .when_some(roving.handles[index].as_ref(), |tab, handle| {
                    tab.track_focus(handle)
                })
                .group(group.clone())
                .flex()
                .items_center()
                .justify_start()
                .gap(theme.space(2.))
                .h(theme.space(8.5))
                .px(theme.space(3.))
                .rounded(theme.radius.md)
                .border_1()
                .border_color(colors.background.opacity(0.))
                .map(|tab| text::control(tab, &theme, theme.text(14.)))
                .font_weight(FontWeight::MEDIUM)
                .text_color(color)
                .cursor_pointer()
                .hover(move |style| style.text_color(colors.foreground))
                .when(active, |tab| {
                    if dark {
                        tab.bg(colors.input.opacity(0.3)).border_color(colors.input)
                    } else {
                        tab.bg(colors.background).shadow(theme.shadows.sm.to_vec())
                    }
                })
                .focus_visible(move |style| focus::ring(style, &ring))
                .on_click(move |_, window, cx| {
                    // The base tab only does so within its own kind of list.
                    if let Some(focus) = &focus {
                        focus.focus(window, cx);
                    }
                    on_select(tab.value, window, cx)
                })
                .child(
                    lucide(tab.icon)
                        .size(theme.space(4.))
                        .text_color(color)
                        .group_hover(group, move |style| style.text_color(colors.foreground)),
                )
                .child(tab.title)
        });
        let tabs: Vec<_> = tabs.collect();
        let on_select = self.on_select.clone();
        div()
            .id(self.id)
            .role(Role::TabList)
            .aria_orientation(Orientation::Vertical)
            .aria_label(self.label)
            .flex()
            .flex_none()
            .flex_col()
            .gap(theme.space(1.))
            .w(theme.space(45.))
            .on_key_down(move |event, window, cx| {
                if let Some(index) = roving.key(event, Some(Axis::Vertical), window, cx) {
                    on_select(values[index], window, cx);
                }
            })
            .children(tabs)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui_kit::test::TestWindowExt as _;
    use gpui_kit::{Context, TestAppContext};

    struct Host(u8);

    impl Render for Host {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let tab = |id, value| VerticalTab {
                id,
                value,
                title: id,
                icon: LucideIcon::Info,
            };
            let host = cx.entity();
            VerticalTabs::new(
                "tabs",
                "Tabs",
                [tab("one", 1), tab("two", 2), tab("three", 3)],
                self.0,
                move |value, _, cx| {
                    host.update(cx, |host, cx| {
                        host.0 = value;
                        cx.notify();
                    })
                },
            )
        }
    }

    #[gpui_kit::test]
    fn they_are_selected_by_pointer_and_arrows(cx: &mut TestAppContext) {
        cx.update(crate::theme::init);
        let (host, cx) = cx.add_window_view(|_, _| Host(1));
        cx.update(|window, cx| {
            window.render_frame(cx);
            window.click("two", cx);
            window.render_frame(cx);
        });
        assert_eq!(host.read_with(cx, |host, _| host.0), 2);
        cx.simulate_keystrokes("down");
        assert_eq!(host.read_with(cx, |host, _| host.0), 3);
        cx.update(|window, cx| window.render_frame(cx));
        cx.simulate_keystrokes("down");
        assert_eq!(host.read_with(cx, |host, _| host.0), 1, "it goes around");
    }
}
