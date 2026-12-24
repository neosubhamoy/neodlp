//! The main window: its frame, its title bar and the page inside.

use crate::lifecycle;
use crate::state::{AppState, Page};
use crate::ui::theme::{UiTheme, follow_system};
use gpui_kit::prelude::*;
use gpui_kit::{
    App, Context, CursorStyle, Decorations, Div, Entity, FontWeight, MouseButton, Pixels,
    ResizeEdge, Rgba, SharedString, Subscription, TestSupportExt as _, Tiling, TitlebarOptions,
    Window, WindowBounds, WindowControlArea, WindowDecorations, WindowOptions, div, px, size, svg,
};
use neodlp_core::paths::{APP_ID, APP_NAME};

/// The title bar is ours except on macOS.
const OWN_TITLE_BAR: bool = !cfg!(target_os = "macos");
const RESIZE_EDGE: Pixels = px(5.);
const RESIZE_CORNER: Pixels = px(12.);

/// `bounds` is where the window was before, if it was open already.
pub fn options(bounds: Option<WindowBounds>, cx: &App) -> WindowOptions {
    let initial = if OWN_TITLE_BAR {
        size(px(1080.), px(680.))
    } else {
        size(px(1067.), px(605.))
    };
    // The desktop finds the app's name and icon through this.
    let app_id = if AppState::get(cx).environment.flatpak {
        APP_ID
    } else {
        "neodlp"
    };
    WindowOptions {
        window_bounds: Some(bounds.unwrap_or_else(|| WindowBounds::centered(None, initial, cx))),
        titlebar: Some(TitlebarOptions {
            title: Some(APP_NAME.into()),
            appears_transparent: OWN_TITLE_BAR,
            traffic_light_position: None,
        }),
        window_decorations: Some(WindowDecorations::Client),
        app_id: Some(app_id.into()),
        ..Default::default()
    }
}

/// Shown instead of the app when it can't start, e.g. because the database can't be opened.
pub fn show_startup_error(error: String, cx: &mut App) {
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::centered(None, size(px(480.), px(220.)), cx)),
        titlebar: Some(TitlebarOptions {
            title: Some(APP_NAME.into()),
            ..Default::default()
        }),
        ..Default::default()
    };
    cx.on_window_closed(|cx, _| cx.quit()).detach();
    let opening = cx.open_window(options, |window, cx| {
        follow_system(window, cx).detach();
        cx.new(|_| StartupError(error.into()))
    });
    cx.spawn(async move |cx| {
        if let Err(e) = opening.await {
            log::error!("Could not open the window: {e:#}");
            cx.update(|cx| cx.quit());
        }
    })
    .detach();
}

struct StartupError(SharedString);

impl Render for StartupError {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = UiTheme::read(cx).clone();
        div()
            .size_full()
            .flex()
            .flex_col()
            .gap_2()
            .p_6()
            .bg(theme.colors.background)
            .text_color(theme.colors.foreground)
            .child(
                div()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child("NeoDLP can't start"),
            )
            .child(div().text_sm().child(self.0.clone()))
    }
}

pub struct MainWindow {
    app: AppState,
    /// Pressed on the title bar; the window moves once the pointer does.
    dragging: bool,
    _subscriptions: Vec<Subscription>,
}

impl MainWindow {
    pub fn build(window: &mut Window, cx: &mut App) -> Entity<Self> {
        window.on_window_should_close(cx, |window, cx| {
            lifecycle::before_closing(window, cx);
            true
        });
        cx.new(|cx| {
            let app = AppState::get(cx);
            let subscriptions = vec![
                cx.observe(&app.page, |_, _, cx| cx.notify()),
                cx.observe(&app.settings, |_, _, cx| cx.notify()),
                follow_system(window, cx),
            ];
            Self {
                app,
                dragging: false,
                _subscriptions: subscriptions,
            }
        })
    }

    fn title_bar(
        &self,
        theme: &UiTheme,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let maximized = window.is_maximized();
        let (zoom_icon, zoom_label) = if maximized {
            ("icons/unmaximize.svg", "Unmaximize")
        } else {
            ("icons/maximize.svg", "Maximize")
        };
        div()
            .flex()
            .flex_none()
            .h(px(41.))
            .items_center()
            .border_b_1()
            .border_color(theme.colors.border)
            .child(
                div()
                    .id("titlebar")
                    .flex()
                    .flex_1()
                    .h_full()
                    .items_center()
                    .justify_center()
                    .text_sm()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(theme.colors.primary)
                    .window_control_area(WindowControlArea::Drag)
                    .when(cfg!(target_os = "linux"), |bar| {
                        bar.on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, event: &gpui_kit::MouseDownEvent, window, _| {
                                this.dragging = event.click_count == 1;
                                if event.click_count == 2 {
                                    window.zoom_window();
                                }
                            }),
                        )
                        .on_mouse_up(
                            MouseButton::Left,
                            cx.listener(|this, _, _, _| this.dragging = false),
                        )
                        .on_mouse_move(cx.listener(|this, _, window, _| {
                            if std::mem::take(&mut this.dragging) {
                                window.start_window_move();
                            }
                        }))
                        .on_mouse_down(MouseButton::Right, |event, window, _| {
                            window.show_window_menu(event.position)
                        })
                    })
                    .child(APP_NAME),
            )
            .child(control(
                "titlebar-minimize",
                "Minimize",
                "icons/minimize.svg",
                WindowControlArea::Min,
                theme.colors.muted,
                theme,
                |window, _| window.minimize_window(),
            ))
            .child(control(
                "titlebar-maximize",
                zoom_label,
                zoom_icon,
                WindowControlArea::Max,
                theme.colors.muted,
                theme,
                |window, _| window.zoom_window(),
            ))
            .child(control(
                "titlebar-close",
                "Close",
                "icons/close.svg",
                WindowControlArea::Close,
                theme.colors.destructive,
                theme,
                |window, cx| {
                    lifecycle::before_closing(window, cx);
                    window.remove_window();
                },
            ))
    }
}

fn control(
    id: &'static str,
    label: &'static str,
    icon: &'static str,
    area: WindowControlArea,
    hover: Rgba,
    theme: &UiTheme,
    action: impl Fn(&mut Window, &mut App) + 'static,
) -> impl IntoElement {
    div()
        .id(id)
        .test_support()
        .aria_label(SharedString::from(label))
        .flex()
        .h_full()
        .px_4()
        .items_center()
        .hover(move |style| style.bg(hover))
        // Windows presses these itself, which also gives it the snap layouts menu.
        .window_control_area(area)
        .when(!cfg!(windows), |button| {
            button.on_click(move |_, window, cx| action(window, cx))
        })
        .child(
            svg()
                .path(icon)
                .size_4()
                .text_color(theme.colors.foreground),
        )
}

/// The invisible strips along the edges that resize a window without a system frame. `tiling`
/// tells which edges touch the screen or another window.
fn resize_edges(tiling: Tiling) -> Vec<Div> {
    let strip = |edge: ResizeEdge, cursor: CursorStyle| {
        div()
            .absolute()
            .cursor(cursor)
            .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                cx.stop_propagation();
                window.start_window_resize(edge);
            })
    };
    let mut strips = Vec::new();
    let (top, bottom, left, right) = (!tiling.top, !tiling.bottom, !tiling.left, !tiling.right);
    if top {
        strips.push(
            strip(ResizeEdge::Top, CursorStyle::ResizeUpDown)
                .top_0()
                .left_0()
                .right_0()
                .h(RESIZE_EDGE),
        );
    }
    if bottom {
        strips.push(
            strip(ResizeEdge::Bottom, CursorStyle::ResizeUpDown)
                .bottom_0()
                .left_0()
                .right_0()
                .h(RESIZE_EDGE),
        );
    }
    if left {
        strips.push(
            strip(ResizeEdge::Left, CursorStyle::ResizeLeftRight)
                .left_0()
                .top_0()
                .bottom_0()
                .w(RESIZE_EDGE),
        );
    }
    if right {
        strips.push(
            strip(ResizeEdge::Right, CursorStyle::ResizeLeftRight)
                .right_0()
                .top_0()
                .bottom_0()
                .w(RESIZE_EDGE),
        );
    }
    // After the edges, so that the corners win where they overlap.
    let corner = |edge, cursor| strip(edge, cursor).size(RESIZE_CORNER);
    if top && left {
        strips.push(
            corner(ResizeEdge::TopLeft, CursorStyle::ResizeUpLeftDownRight)
                .top_0()
                .left_0(),
        );
    }
    if top && right {
        strips.push(
            corner(ResizeEdge::TopRight, CursorStyle::ResizeUpRightDownLeft)
                .top_0()
                .right_0(),
        );
    }
    if bottom && left {
        strips.push(
            corner(ResizeEdge::BottomLeft, CursorStyle::ResizeUpRightDownLeft)
                .bottom_0()
                .left_0(),
        );
    }
    if bottom && right {
        strips.push(
            corner(ResizeEdge::BottomRight, CursorStyle::ResizeUpLeftDownRight)
                .bottom_0()
                .right_0(),
        );
    }
    strips
}

impl Render for MainWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = UiTheme::read(cx).clone();
        let decorations = window.window_decorations();
        // Some Linux window managers insist on drawing the frame; a second title bar would be silly.
        let own_title_bar = OWN_TITLE_BAR
            && (!cfg!(target_os = "linux") || matches!(decorations, Decorations::Client { .. }));
        let page = match self.app.page.read(cx) {
            Page::Downloader => "Downloader",
            Page::Library => "Library",
            Page::Settings => "Settings",
        };
        div()
            .relative()
            .flex()
            .flex_col()
            .size_full()
            .bg(theme.colors.background)
            .text_color(theme.colors.foreground)
            .font_family(theme.fonts.body.clone())
            .when(own_title_bar, |frame| {
                frame.child(self.title_bar(&theme, window, cx))
            })
            // The pages arrive with the design system.
            .child(
                div()
                    .flex()
                    .flex_1()
                    .items_center()
                    .justify_center()
                    .child(page),
            )
            .when_some(
                match decorations {
                    Decorations::Client { tiling }
                        if !window.is_maximized() && !window.is_fullscreen() =>
                    {
                        Some(tiling)
                    }
                    _ => None,
                },
                |frame, tiling| frame.children(resize_edges(tiling)),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_free_edges_can_be_dragged() {
        assert_eq!(resize_edges(Tiling::default()).len(), 8);
        assert_eq!(resize_edges(Tiling::tiled()).len(), 0);
        // Snapped to the left half of the screen.
        let snapped = Tiling {
            top: true,
            bottom: true,
            left: true,
            right: false,
        };
        assert_eq!(resize_edges(snapped).len(), 1);
    }
}
