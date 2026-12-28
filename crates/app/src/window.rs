//! The main window: its frame, its title bar and the page inside.

use crate::frame::chosen::ChosenDialog;
use crate::frame::is_narrow;
use crate::frame::logs::LogViewer;
use crate::frame::navbar::navbar;
use crate::frame::sidebar::Sidebar;
use crate::frame::update::UpdateDialog;
use crate::lifecycle;
use crate::pages::downloader::DownloaderPage;
use crate::pages::library::LibraryPage;
use crate::pages::settings::SettingsPage;
use crate::state::{AppState, Page, ToastKind};
use crate::ui::theme::{UiTheme, follow_system};
use crate::ui::toast::{Notice, ToastState};
use gpui_kit::prelude::*;
use gpui_kit::{
    App, Context, CursorStyle, Decorations, Div, Entity, FontWeight, KeyBinding, MouseButton,
    Pixels, ResizeEdge, Rgba, SharedString, Subscription, TestSupportExt as _, Tiling,
    TitlebarOptions, Window, WindowBounds, WindowControlArea, WindowDecorations, WindowOptions,
    div, px, relative, size, svg,
};
use neodlp_core::paths::{APP_ID, APP_NAME};
use std::time::Duration;

gpui_kit::actions!(neodlp, [ToggleSidebar]);

/// The title bar is ours except on macOS.
const OWN_TITLE_BAR: bool = !cfg!(target_os = "macos");
const RESIZE_EDGE: Pixels = px(5.);
const RESIZE_CORNER: Pixels = px(12.);
/// What happened longer ago than this while the window was closed is no longer news.
const RECENT: Duration = Duration::from_secs(10);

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

pub fn bind_keys(cx: &mut App) {
    let toggle_sidebar = if cfg!(target_os = "macos") {
        "cmd-b"
    } else {
        "ctrl-b"
    };
    let context = Some("MainWindow");
    cx.bind_keys([KeyBinding::new(toggle_sidebar, ToggleSidebar, context)]);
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
    logs: Entity<LogViewer>,
    downloader: Entity<DownloaderPage>,
    library: Entity<LibraryPage>,
    settings: Entity<SettingsPage>,
    update: Entity<UpdateDialog>,
    chosen: Entity<ChosenDialog>,
    toasts: Entity<ToastState>,
    /// How many toasts were passed on to `toasts`.
    toasts_seen: usize,
    /// Whether a narrow window shows the sidebar over the page.
    sidebar_over_page: bool,
    _subscriptions: Vec<Subscription>,
}

impl MainWindow {
    pub fn build(window: &mut Window, cx: &mut App) -> Entity<Self> {
        window.on_window_should_close(cx, |window, cx| {
            lifecycle::before_closing(window, cx);
            true
        });
        cx.new(|cx| Self::new(window, cx))
    }

    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let app = AppState::get(cx);
        let subscriptions = vec![
            cx.observe(&app.page, |this, _, cx| {
                this.sidebar_over_page = false;
                cx.notify();
            }),
            cx.observe(&app.settings, |_, _, cx| cx.notify()),
            cx.observe(&app.sidebar, |_, _, cx| cx.notify()),
            cx.observe(&app.downloads, |_, _, cx| cx.notify()),
            cx.observe(&app.tools, |_, _, cx| cx.notify()),
            cx.observe(&app.toasts, |this, _, cx| this.show_toasts(cx)),
            follow_system(window, cx),
        ];
        let mut this = Self {
            app,
            dragging: false,
            logs: cx.new(LogViewer::new),
            downloader: cx.new(|cx| DownloaderPage::new(window, cx)),
            library: cx.new(LibraryPage::new),
            settings: cx.new(|cx| SettingsPage::new(window, cx)),
            update: cx.new(|cx| UpdateDialog::new(window, cx)),
            chosen: cx.new(|cx| ChosenDialog::new(window, cx)),
            toasts: cx.new(ToastState::new),
            toasts_seen: 0,
            sidebar_over_page: false,
            _subscriptions: subscriptions,
        };
        this.show_toasts(cx);
        this
    }

    /// Shows the toasts that this window hasn't shown yet.
    fn show_toasts(&mut self, cx: &mut Context<Self>) {
        let now = cx.background_executor().now();
        let toasts = self.app.toasts.read(cx);
        let new: Vec<_> = toasts
            .since(self.toasts_seen)
            .filter(|(_, toast)| now.duration_since(toast.time) < RECENT)
            .map(|(number, toast)| (number, toast.clone()))
            .collect();
        self.toasts_seen = toasts.added();
        self.toasts.update(cx, |shown, cx| {
            for (number, toast) in new {
                let notice = match toast.kind {
                    ToastKind::Success => Notice::success(toast.title),
                    ToastKind::Error => Notice::error(toast.title),
                    ToastKind::Info => Notice::info(toast.title),
                };
                shown.push(
                    format!("toast-{number}"),
                    notice.description(toast.description),
                    cx,
                );
            }
        });
    }

    fn toggle_sidebar(&mut self, window: &Window, cx: &mut Context<Self>) {
        if is_narrow(window) {
            self.sidebar_over_page = !self.sidebar_over_page;
            cx.notify();
        } else {
            self.app.sidebar.update(cx, |sidebar, cx| {
                sidebar.open = !sidebar.open;
                cx.notify();
            });
        }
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

    fn page(&self, page: Page) -> Div {
        let content = div().relative().flex_1().min_h_0().w_full();
        match page {
            Page::Settings => content.child(self.settings.clone()),
            Page::Downloader => content.child(self.downloader.clone()),
            Page::Library => content.child(self.library.clone()),
        }
    }

    fn sidebar_over_page(&self, theme: &UiTheme, cx: &mut Context<Self>) -> Div {
        div()
            .absolute()
            .inset_0()
            .flex()
            .occlude()
            .bg(theme.colors.overlay)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    this.sidebar_over_page = false;
                    cx.notify();
                }),
            )
            .child(
                div()
                    .h_full()
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .child(Sidebar::new().always_open()),
            )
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
        let page = *self.app.page.read(cx);
        let narrow = is_narrow(window);
        let toggle = cx.listener(|this, _: &(), window, cx| this.toggle_sidebar(window, cx));
        div()
            .relative()
            .flex()
            .size_full()
            .overflow_hidden()
            .bg(theme.colors.background)
            .text_color(theme.colors.foreground)
            .font_family(theme.fonts.body.clone())
            .line_height(relative(1.5))
            .key_context("MainWindow")
            .on_action(
                cx.listener(|this, _: &ToggleSidebar, window, cx| this.toggle_sidebar(window, cx)),
            )
            .when(!narrow, |frame| frame.child(Sidebar::new()))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .when(own_title_bar, |column| {
                        column.child(self.title_bar(&theme, window, cx))
                    })
                    .child(navbar(
                        page,
                        self.logs.read(cx).dialog(),
                        move |window, cx| toggle(&(), window, cx),
                        cx,
                    ))
                    .child(self.page(page)),
            )
            .when(narrow && self.sidebar_over_page, |frame| {
                frame.child(self.sidebar_over_page(&theme, cx))
            })
            .child(self.logs.clone())
            .child(self.update.clone())
            .child(self.chosen.clone())
            .child(self.toasts.clone())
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
    use crate::testing::{open_window, settle};
    use gpui_kit::{TestAppContext, VisualTestContext};

    #[gpui_kit::test]
    fn toasts_are_shown_once_and_old_ones_not_at_all(cx: &mut TestAppContext) {
        let (window, app, cx) = open_window(cx);
        let shown = |cx: &mut VisualTestContext, number: usize| {
            settle(cx);
            window.read_with(cx, |window, cx| {
                window.toasts.read(cx).contains(&format!("toast-{number}"))
            })
        };
        cx.update(|_, cx| app.toast(ToastKind::Info, "First", "", cx));
        assert!(shown(cx, 0));
        cx.update(|_, cx| app.toast(ToastKind::Info, "Second", "", cx));
        assert!(shown(cx, 1));

        // As if the window was closed meanwhile.
        let reopen = |cx: &mut VisualTestContext| {
            cx.update(|window, cx| {
                let again = cx.new(|cx| MainWindow::new(window, cx));
                again.read(cx).toasts.read(cx).is_empty()
            })
        };
        assert!(!reopen(cx));
        cx.executor().advance_clock(RECENT);
        assert!(reopen(cx));
    }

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
