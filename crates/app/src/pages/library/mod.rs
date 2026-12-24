//! Everything that was or is being downloaded.

pub mod card;
pub mod completed;
pub mod incomplete;
pub mod state;

use super::{container_width, heading};
use crate::state::{AppState, Page as AppPage};
use crate::ui::alert_dialog::{alert_dialog_action, alert_dialog_cancel, alert_dialog_with};
use crate::ui::badge::Badge;
use crate::ui::button::{Button, ButtonSize, ButtonVariant};
use crate::ui::checkbox::Checkbox;
use crate::ui::dialog::{DialogHandle, dialog_description, dialog_popup, dialog_title};
use crate::ui::label::label;
use crate::ui::tabs::{Tab as TabItem, Tabs};
use crate::ui::theme::{ThemeMode, UiTheme};
use crate::widgets::empty::empty;
use crate::widgets::pagination_bar::pagination_bar;
use completed::{PER_PAGE, completed, completed_download};
use gpui_icons::{LucideIcon, lucide};
use gpui_kit::prelude::*;
use gpui_kit::{App, Context, Div, Entity, SharedString, Stateful, Subscription, Window, div};
use incomplete::incomplete_download;
use neodlp_core::logic::library::is_completed;
use neodlp_core::logic::paginate::Page;
use state::{Library, Tab};
use std::rc::Rc;

pub struct LibraryPage {
    library: Entity<Library>,
    /// The download that is about to be removed, and whether its files are too.
    removing: Option<String>,
    delete_files: bool,
    remove_dialog: DialogHandle,
    stop_dialog: DialogHandle,
    _subscriptions: [Subscription; 2],
}

impl LibraryPage {
    pub fn new(cx: &mut Context<Self>) -> Self {
        let app = AppState::get(cx);
        Self {
            _subscriptions: [
                cx.observe(&app.library, |_, _, cx| cx.notify()),
                cx.observe(&app.downloads, |_, _, cx| cx.notify()),
            ],
            library: app.library,
            removing: None,
            delete_files: false,
            remove_dialog: DialogHandle::new(false),
            stop_dialog: DialogHandle::new(false),
        }
    }

    fn ask_to_remove(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.removing = Some(id.into());
        self.delete_files = false;
        self.remove_dialog.open(window, cx);
        cx.notify();
    }

    fn tabs(&self, cx: &App) -> Tabs {
        let app = AppState::get(cx);
        let downloads = app.downloads.read(cx);
        let total = downloads.iter().count();
        let completed = downloads
            .iter()
            .filter(|download| is_completed(download))
            .count();
        let title = |name: &str, count: usize| match count {
            0 => name.to_owned(),
            count => format!("{name} ({count})"),
        };
        let ongoing = downloads.ongoing();
        // The badge says more than how many there are.
        let incomplete = match ongoing {
            0 => TabItem::new(
                "tab-incomplete",
                "incomplete",
                title("Incomplete", total - completed),
            ),
            ongoing => TabItem::new("tab-incomplete", "incomplete", "Incomplete")
                .aria_label(format!("Incomplete, {ongoing} ongoing"))
                .trailing(count_badge(ongoing, cx)),
        };
        let library = self.library.clone();
        let tab = self.library.read(cx).tab;
        Tabs::new("library-tabs")
            .aria_label("Downloads")
            .selected(match tab {
                Tab::Completed => "completed",
                Tab::Incomplete => "incomplete",
            })
            .item(TabItem::new(
                "tab-completed",
                "completed",
                title("Completed", completed),
            ))
            .item(incomplete)
            .on_change(move |value, _, cx| {
                let tab = if *value == "completed" {
                    Tab::Completed
                } else {
                    Tab::Incomplete
                };
                library.update(cx, |library, cx| library.select_tab(tab, cx));
            })
    }

    fn completed(&self, window: &Window, cx: &mut Context<Self>) -> Div {
        let gap = UiTheme::read(cx).space(2.);
        let list = div().w_full().flex().flex_col().gap(gap);
        let downloads = completed(cx);
        if downloads.is_empty() {
            return list.child(nothing(
                LucideIcon::CircleArrowDown,
                "No Completed Downloads",
                "You have not completed any downloads yet! Complete downloading something to see \
                 here :)",
                cx,
            ));
        }
        let page = Page::new(downloads.len(), self.library.read(cx).page, PER_PAGE);
        let this = cx.weak_entity();
        let remove: Rc<dyn Fn(&str, &mut Window, &mut App)> = Rc::new(move |id, window, cx| {
            let _ = this.update(cx, |this, cx| this.ask_to_remove(id, window, cx));
        });
        let shown = downloads[page.range.clone()]
            .iter()
            .map(|download| completed_download(download, remove.clone(), window, cx))
            .collect::<Vec<_>>();
        let library = self.library.clone();
        list.children(shown).when(page.last > 1, |list| {
            list.child(pagination_bar(
                &page,
                move |page, _, cx| {
                    library.update(cx, |library, cx| library.select_page(page, cx));
                },
                cx,
            ))
        })
    }

    fn incomplete(&self, cx: &mut Context<Self>) -> Div {
        let gap = UiTheme::read(cx).space(2.);
        let list = div().w_full().flex().flex_col().gap(gap);
        let downloads = AppState::get(cx).downloads;
        let shown: Vec<_> = downloads
            .read(cx)
            .iter()
            .filter(|download| !is_completed(download))
            .cloned()
            .collect();
        if shown.is_empty() {
            return list.child(nothing(
                LucideIcon::CircleCheck,
                "No Incomplete Downloads",
                "You have all caught up! Sit back and relax or just spin up a new download to see \
                 here :)",
                cx,
            ));
        }
        let shown = shown
            .iter()
            .map(|download| incomplete_download(download, cx))
            .collect::<Vec<_>>();
        list.children(shown)
    }

    fn stop_button(&self, cx: &App) -> Button {
        let ongoing = AppState::get(cx).downloads.read(cx).ongoing();
        let dialog = self.stop_dialog.clone();
        Button::new("stop-all")
            .variant(ButtonVariant::Destructive)
            .size(ButtonSize::Sm)
            .disabled(ongoing == 0)
            .icon(LucideIcon::Square)
            .label("Stop")
            .on_click(move |_, window, cx| dialog.open(window, cx))
    }

    fn stop_dialog(&self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let library = self.library.clone();
        alert_dialog_with(
            "stop-dialog",
            &self.stop_dialog,
            |_, cx| {
                question(
                    "stop",
                    "Stop all ongoing downloads?",
                    "Are you sure you want to stop all ongoing downloads? This will pause all \
                     downloads including the download queue.",
                    "Stop",
                    None,
                    None,
                    cx,
                )
            },
            window,
            cx,
        )
        .on_ok(move |_, _, cx| {
            library.update(cx, |library, cx| library.stop_all(cx));
            true
        })
    }

    fn remove_dialog(&self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let delete_files = self.delete_files;
        let check = cx.listener(|this, checked: &bool, _, cx| {
            this.delete_files = *checked;
            cx.notify();
        });
        let (library, removing) = (self.library.clone(), self.removing.clone());
        alert_dialog_with(
            "remove-dialog",
            &self.remove_dialog,
            |_, cx| {
                let theme = UiTheme::read(cx).clone();
                let red = theme.colors.destructive;
                let tint = if theme.mode == ThemeMode::Dark {
                    0.2
                } else {
                    0.1
                };
                let icon = div()
                    .size(theme.space(16.))
                    .mb(theme.space(2.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(theme.radius.md)
                    .bg(red.opacity(tint))
                    .child(
                        lucide(LucideIcon::Trash2)
                            .size(theme.space(8.))
                            .text_color(red),
                    );
                question(
                    "remove",
                    "Remove from library?",
                    "Are you sure you want to remove this download from the library? You can also \
                     delete the downloaded file by checking the box below. This action cannot be \
                     undone.",
                    if delete_files { "Delete" } else { "Remove" },
                    Some(icon),
                    Some(
                        div()
                            .mt(theme.space(1.))
                            .flex()
                            .items_center()
                            .gap(theme.space(2.))
                            .child(
                                Checkbox::new("delete-files")
                                    .aria_label("Delete downloaded file")
                                    .checked(delete_files)
                                    .on_change(check),
                            )
                            .child(label("Delete downloaded file", cx)),
                    ),
                    cx,
                )
            },
            window,
            cx,
        )
        .on_ok(move |_, _, cx| {
            if let Some(id) = &removing {
                library.update(cx, |library, cx| library.remove(id, delete_files, cx));
            }
            true
        })
    }
}

/// A small dialog with everything centered. Its buttons are `<id>-no` and `<id>-yes`.
fn question(
    id: &'static str,
    title: &'static str,
    text: &'static str,
    yes: &'static str,
    icon: Option<Div>,
    extra: Option<Div>,
    cx: &App,
) -> Stateful<Div> {
    let theme = UiTheme::read(cx);
    let part = |name: &str| SharedString::from(format!("{id}-{name}"));
    dialog_popup(part("popup"), title, cx)
        .max_w(theme.space(80.))
        .child(
            div()
                .flex()
                .flex_col()
                .items_center()
                .gap(theme.space(1.5))
                .text_center()
                .children(icon)
                .child(
                    dialog_title(part("title"), cx)
                        .text_size(theme.text(18.))
                        .line_height(theme.text(28.))
                        .child(title),
                )
                .child(dialog_description(part("description"), cx).child(text))
                .children(extra),
        )
        .child(
            div()
                .flex()
                .gap(theme.space(2.))
                .child(alert_dialog_cancel(part("no")).flex_1().child("Cancel"))
                .child(
                    alert_dialog_action(part("yes"))
                        .variant(ButtonVariant::Destructive)
                        .flex_1()
                        .child(yes),
                ),
        )
}

fn count_badge(count: usize, cx: &App) -> Badge {
    let theme = UiTheme::read(cx);
    Badge::new(count.to_string())
        .h(theme.space(4.))
        .min_w(theme.space(4.))
        .px(theme.space(1.))
        .ml(theme.space(1.5))
        .mt(theme.space(0.5))
        .rounded_full()
}

/// An empty list, with a way to the page that fills it.
fn nothing(icon: LucideIcon, title: &'static str, text: &'static str, cx: &App) -> Div {
    let theme = UiTheme::read(cx);
    let page = AppState::get(cx).page;
    empty(icon, title, text, cx).mt(theme.space(10.)).child(
        Button::new("new-download")
            .variant(ButtonVariant::Link)
            .size(ButtonSize::Sm)
            .text_color(theme.colors.muted_foreground)
            .label("Spin Up a New Download")
            .icon_end(LucideIcon::ArrowUpRight)
            .on_click(move |_, _, cx| {
                page.update(cx, |page, cx| {
                    *page = AppPage::Downloader;
                    cx.notify();
                })
            }),
    )
}

impl Render for LibraryPage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let list = match self.library.read(cx).tab {
            Tab::Completed => self.completed(window, cx),
            Tab::Incomplete => self.incomplete(cx),
        };
        let theme = UiTheme::read(cx).clone();
        div()
            .id("library-page")
            .size_full()
            .overflow_y_scroll()
            .child(
                div()
                    .mx_auto()
                    .w_full()
                    .max_w(container_width(window))
                    .p(theme.space(4.))
                    .flex()
                    .flex_col()
                    .gap(theme.space(6.))
                    .child(heading(
                        "Library",
                        "Manage all your downloads in one place",
                        cx,
                    ))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(self.tabs(cx))
                            .child(self.stop_button(cx)),
                    )
                    .child(list),
            )
            .child(self.remove_dialog(window, cx))
            .child(self.stop_dialog(window, cx))
    }
}
