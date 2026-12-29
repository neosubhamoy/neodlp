//! The page with the downloads that are done, some per page.

use super::card::{card, part};
use super::row::row;
use super::state::{Library, Show};
use super::{new_download, nothing, page};
use crate::pages::{WIDE, heading};
use crate::state::AppState;
use crate::ui::alert_dialog::alert_dialog_with;
use crate::ui::button::{Button, ButtonSize, ButtonVariant};
use crate::ui::checkbox::Checkbox;
use crate::ui::dialog::DialogHandle;
use crate::ui::input::{Input, InputEvent, InputState};
use crate::ui::label::{OnChange, label_for};
use crate::ui::tabs::{Tab, Tabs};
use crate::ui::theme::{UiTheme, primitives::text};
use crate::ui::tooltip::{AnchoredTooltip as _, text_tooltip};
use crate::widgets::pagination_bar::pagination_bar;
use crate::widgets::question::question;
use gpui_icons::{LucideIcon, lucide};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, Context, Div, Entity, Subscription, TestSupportExt as _, Window, div, px,
};
use neodlp_core::downloader::repo::DownloadState;
use neodlp_core::logic::library::{
    self, Badge, BadgeKind, Filter, Kind, View, badges, is_completed,
};
use neodlp_core::logic::paginate::Page;
use std::rc::Rc;

fn per_page(view: View) -> usize {
    match view {
        View::List => 10,
        View::Cards => 5,
    }
}

/// Looks like the row of tabs next to it.
fn group(theme: &UiTheme) -> Div {
    div()
        .h(theme.space(9.))
        .p(theme.space(0.75))
        .flex()
        .items_center()
        .rounded(theme.radius.lg)
        .bg(theme.colors.muted)
}

/// The latest first.
fn completed(cx: &App) -> Vec<DownloadState> {
    let downloads = AppState::get(cx).downloads;
    let mut completed: Vec<_> = downloads
        .read(cx)
        .iter()
        .filter(|download| is_completed(download))
        .map(|download| download.state.clone())
        .collect();
    completed.sort_by(|a, b| b.updated_at.cmp(&a.updated_at));
    completed
}

fn id(download: &DownloadState) -> String {
    download.record.download_id.clone()
}

type Remove = Rc<dyn Fn(&str, &mut Window, &mut App)>;

pub struct CompletedPage {
    library: Entity<Library>,
    search: Entity<InputState>,
    /// The downloads that are about to be removed, and whether their files are too.
    removing: Vec<String>,
    delete_files: bool,
    remove_dialog: DialogHandle,
    _subscriptions: [Subscription; 4],
}

impl CompletedPage {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let app = AppState::get(cx);
        let search = cx.new(|cx| InputState::new(window, cx).placeholder("Search Library"));
        let query = app.library.read(cx).query().to_owned();
        search.update(cx, |search, cx| search.set_value(query, window, cx));
        Self {
            _subscriptions: [
                cx.observe_in(&app.library, window, |this, library, window, cx| {
                    let query = library.read(cx).query().to_owned();
                    this.search.update(cx, |search, cx| {
                        if search.value() != query {
                            search.set_value(query, window, cx);
                        }
                    });
                    cx.notify();
                }),
                cx.subscribe(&search, |this, search, event: &InputEvent, cx| {
                    if matches!(event, InputEvent::Change) {
                        let query = search.read(cx).value();
                        this.library
                            .update(cx, |library, cx| library.search_for(&query, cx));
                    }
                }),
                cx.observe(&app.downloads, |_, _, cx| cx.notify()),
                cx.observe(&app.settings, |_, _, cx| cx.notify()),
            ],
            library: app.library,
            search,
            removing: Vec::new(),
            delete_files: false,
            remove_dialog: DialogHandle::new(false),
        }
    }

    fn ask_to_remove(&mut self, ids: Vec<String>, window: &mut Window, cx: &mut Context<Self>) {
        self.removing = ids;
        self.delete_files = false;
        self.remove_dialog.open(window, cx);
        cx.notify();
    }

    fn search_field(&self, cx: &App) -> Div {
        let theme = UiTheme::read(cx);
        let library = self.library.clone();
        let input = Input::new(&self.search).aria_label("Search library");
        let icon = lucide(LucideIcon::Search)
            .size(theme.space(4.))
            .text_color(theme.colors.muted_foreground);
        let side = || div().absolute().top_0().h_full().flex().items_center();
        div()
            .relative()
            .w(theme.space(64.))
            .min_w_0()
            .child(input.pl(theme.space(8.5)).pr(theme.space(8.5)))
            .child(side().left(theme.space(2.5)).child(icon))
            .when(!self.library.read(cx).query().is_empty(), |field| {
                field.child(
                    side().right(theme.space(1.)).child(
                        Button::new("clear-library-search")
                            .size(ButtonSize::IconXs)
                            .variant(ButtonVariant::Ghost)
                            .aria_label("Clear search")
                            .icon(LucideIcon::X)
                            .on_click(move |_, _, cx| {
                                library.update(cx, |library, cx| library.search_for("", cx))
                            }),
                    ),
                )
            })
    }

    fn filters(&self, completed: &[DownloadState], cx: &App) -> Tabs {
        const FILTERS: [(Filter, &str, &str, &str); 3] = [
            (Filter::All, "filter-all", "all", "All"),
            (Filter::Video, "filter-video", "video", "Video"),
            (Filter::Audio, "filter-audio", "audio", "Audio"),
        ];
        let current = self.library.read(cx).filter;
        let library = self.library.clone();
        let tabs =
            Tabs::new("completed-filter")
                .aria_label("Type")
                .on_change(move |value, _, cx| {
                    let chosen = FILTERS.into_iter().find(|(_, _, name, _)| *value == *name);
                    if let Some((filter, ..)) = chosen {
                        library.update(cx, |library, cx| library.select_filter(filter, cx));
                    }
                });
        FILTERS
            .into_iter()
            .fold(tabs, |tabs, (filter, id, value, name)| {
                let count = completed.iter().filter(|it| filter.keeps(it)).count();
                let title = match count {
                    0 => name.to_owned(),
                    count => format!("{name} ({count})"),
                };
                tabs.item(Tab::new(id, value, title))
                    .when(filter == current, |tabs| tabs.selected(value))
            })
    }

    fn views(&self, view: View, cx: &App) -> Tabs {
        const VIEWS: [(View, &str, &str, &str, LucideIcon); 2] = [
            (View::List, "view-list", "list", "List", LucideIcon::List),
            (
                View::Cards,
                "view-cards",
                "cards",
                "Cards",
                LucideIcon::LayoutGrid,
            ),
        ];
        let theme = UiTheme::read(cx);
        let library = self.library.clone();
        let tabs = Tabs::new("completed-view")
            .aria_label("View")
            .on_change(move |value, _, cx| {
                let chosen = VIEWS.into_iter().find(|(_, _, name, ..)| *value == *name);
                if let Some((view, ..)) = chosen {
                    library.update(cx, |library, cx| library.select_view(view, cx));
                }
            });
        VIEWS
            .into_iter()
            .fold(tabs, |tabs, (other, id, value, name, icon)| {
                let color = if other == view {
                    theme.colors.foreground
                } else {
                    theme.colors.muted_foreground
                };
                let icon = div()
                    .id(format!("{id}-icon"))
                    .child(lucide(icon).size(theme.space(4.)).text_color(color))
                    .anchored_tooltip(move |_, cx| text_tooltip(name.into(), cx));
                tabs.item(Tab::new(id, value, "").aria_label(name).trailing(icon))
                    .when(other == view, |tabs| tabs.selected(value))
            })
    }

    /// What can be done with the selected downloads, and a box that selects everything that the
    /// filter shows, also on other pages.
    fn selection(&self, shown: &[DownloadState], cx: &mut Context<Self>) -> Vec<AnyElement> {
        if shown.is_empty() {
            return Vec::new();
        }
        let library = self.library.read(cx);
        let all: Vec<_> = shown.iter().map(id).collect();
        let selected: Vec<_> = all
            .iter()
            .filter(|id| library.is_selected(id))
            .cloned()
            .collect();
        let every = selected.len() == all.len();
        let some = !selected.is_empty();
        let text = match selected.len() {
            0 => "Select all".to_string(),
            count => format!("{count} selected"),
        };
        let library = self.library.clone();
        let check: OnChange = Rc::new(move |_, _, cx| {
            library.update(cx, |library, cx| library.select(all.clone(), !every, cx))
        });
        let toggle = check.clone();
        let theme = UiTheme::read(cx);
        let select = group(theme)
            .px(theme.space(2.5))
            .gap(theme.space(2.))
            .child(
                Checkbox::new("select-all")
                    .aria_label("Select all")
                    .checked(every)
                    .indeterminate(some && !every)
                    .on_change(move |on, window, cx| check(on, window, cx)),
            );
        let select = select.child(label_for("select-all", text, every, false, toggle, cx));
        if !some {
            return vec![select.into_any_element()];
        }
        let remove = Button::new("remove-selected")
            .variant(ButtonVariant::Destructive)
            .icon(LucideIcon::Trash2)
            .label("Remove")
            .on_click(cx.listener(move |this, _, window, cx| {
                this.ask_to_remove(selected.clone(), window, cx)
            }));
        // The box stays where it is when the actions appear.
        vec![remove.into_any_element(), select.into_any_element()]
    }

    fn nothing(&self, cx: &App) -> AnyElement {
        let library = self.library.read(cx);
        let query = library.query().trim();
        if !query.is_empty() {
            let kind = match library.filter {
                Filter::All => "downloads",
                Filter::Video => "videos",
                Filter::Audio => "audio files",
            };
            let text = format!("None of your completed {kind} matches \"{query}\".");
            let library = self.library.clone();
            let clear = Button::new("clear-search-results")
                .variant(ButtonVariant::Link)
                .size(ButtonSize::Sm)
                .text_color(UiTheme::read(cx).colors.muted_foreground)
                .label("Clear Search")
                .on_click(move |_, _, cx| {
                    library.update(cx, |library, cx| library.search_for("", cx))
                });
            return nothing(LucideIcon::SearchX, "No Results", text, clear, cx);
        }
        let (title, text) = match self.library.read(cx).filter {
            Filter::All => (
                "No Completed Downloads",
                "You have not completed any downloads yet! Complete downloading something to \
                 see here :)",
            ),
            Filter::Video => (
                "No Completed Videos",
                "None of your completed downloads is a video.",
            ),
            Filter::Audio => (
                "No Completed Audio",
                "None of your completed downloads is an audio file.",
            ),
        };
        nothing(
            LucideIcon::CircleArrowDown,
            title,
            text,
            new_download(cx),
            cx,
        )
    }

    fn list(
        &self,
        shown: &[DownloadState],
        view: View,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let theme = UiTheme::read(cx).clone();
        let list = div().w_full().flex().flex_col().gap(theme.space(2.));
        let page = Page::new(shown.len(), self.library.read(cx).page, per_page(view));
        let this = cx.weak_entity();
        let remove: Remove = Rc::new(move |id, window, cx| {
            let ids = vec![id.to_owned()];
            let _ = this.update(cx, |this, cx| this.ask_to_remove(ids, window, cx));
        });
        let downloads = &shown[page.range.clone()];
        let list = match view {
            View::Cards => list.children(
                downloads
                    .iter()
                    .map(|download| completed_card(download, remove.clone(), window, cx))
                    .collect::<Vec<_>>(),
            ),
            View::List => {
                let rows = downloads.iter().map(|download| {
                    let buttons = buttons(download, View::List, remove.clone(), cx);
                    row(download, select_box(download, cx), buttons, cx)
                });
                list.children(rows.collect::<Vec<_>>())
            }
        };
        let library = self.library.clone();
        list.when(page.last > 1, |list| {
            list.child(pagination_bar(
                &page,
                move |page, _, cx| {
                    library.update(cx, |library, cx| library.select_page(page, cx));
                },
                cx,
            ))
        })
    }

    fn remove_dialog(&self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let delete_files = self.delete_files;
        let check: OnChange = Rc::new(cx.listener(|this, checked: &bool, _, cx| {
            this.delete_files = *checked;
            cx.notify();
        }));
        let toggle = check.clone();
        let (title, text, name) = match self.removing.len() {
            0 | 1 => (
                "Remove from downloads?".to_string(),
                "Are you sure you want to remove this download from the list? You can also delete \
                 the downloaded file by checking the box below. This action cannot be undone.",
                "Delete downloaded file",
            ),
            many => (
                format!("Remove {many} downloads?"),
                "Are you sure you want to remove these downloads from the list? You can also \
                 delete the downloaded files by checking the box below. This action cannot be \
                 undone.",
                "Delete downloaded files",
            ),
        };
        let (library, removing) = (self.library.clone(), self.removing.clone());
        alert_dialog_with(
            "remove-dialog",
            &self.remove_dialog,
            |_, cx| {
                let theme = UiTheme::read(cx);
                question(
                    "remove",
                    title,
                    text,
                    if delete_files { "Delete" } else { "Remove" },
                    Some(LucideIcon::Trash2),
                    Some(
                        div()
                            .mt(theme.space(1.))
                            .flex()
                            .items_center()
                            .gap(theme.space(2.))
                            .child(
                                Checkbox::new("delete-files")
                                    .aria_label(name)
                                    .checked(delete_files)
                                    .on_change(move |on, window, cx| check(on, window, cx)),
                            )
                            .child(label_for(
                                "delete-files",
                                name,
                                delete_files,
                                false,
                                toggle,
                                cx,
                            )),
                    ),
                    cx,
                )
            },
            window,
            cx,
        )
        .on_ok(move |_, _, cx| {
            library.update(cx, |library, cx| {
                library.remove(&removing, delete_files, cx)
            });
            true
        })
    }
}

impl Render for CompletedPage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let view = AppState::get(cx).settings.read(cx).kv.completed_view;
        let mut completed = completed(cx);
        let any = !completed.is_empty();
        let query = self.library.read(cx).query();
        completed.retain(|download| library::matches(download, query));
        let title = div()
            .flex()
            .items_center()
            .justify_between()
            .gap(UiTheme::read(cx).space(4.))
            .child(heading(
                "Library",
                "Find and manage your finished downloads",
                cx,
            ))
            .when(any, |title| title.child(self.search_field(cx)));
        let filter = self.library.read(cx).filter;
        let filters = self.filters(&completed, cx);
        let shown: Vec<_> = completed
            .into_iter()
            .filter(|it| filter.keeps(it))
            .collect();
        let selection = self.selection(&shown, cx);
        let theme = UiTheme::read(cx);
        let right = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(theme.space(2.))
            .children(selection)
            .child(self.views(view, cx));
        let tabs = div()
            .flex()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap(theme.space(2.))
            .child(filters)
            .child(right);
        let mut parts = vec![title, tabs];
        let mut empty = None;
        if shown.is_empty() {
            empty = Some(self.nothing(cx));
        } else {
            parts.push(self.list(&shown, view, window, cx));
        }
        page("completed-page", parts, empty, window, cx).child(self.remove_dialog(window, cx))
    }
}

fn select_box(download: &DownloadState, cx: &App) -> AnyElement {
    let library = AppState::get(cx).library;
    let id = id(download);
    let selected = library.read(cx).is_selected(&id);
    Checkbox::new(part("select", download))
        .aria_label(format!("Select {}", library::title(download)))
        .checked(selected)
        .on_change(move |on, _, cx| {
            library.update(cx, |library, cx| library.select([id.clone()], *on, cx))
        })
        .into_any_element()
}

fn completed_card(
    download: &DownloadState,
    remove: Remove,
    window: &Window,
    cx: &mut App,
) -> AnyElement {
    let theme = UiTheme::read(cx);
    let [channel, host] = library::origin(download);
    let primary = theme.colors.primary;
    let origin = muted(cx)
        .flex()
        .flex_wrap()
        .gap(theme.space(1.))
        .child(channel.to_owned())
        .child(div().text_color(primary).child("•"))
        .child(host.to_owned());
    let mut details = div()
        .child(text::sm(div(), theme).child(library::title(download).to_owned()))
        .child(origin)
        .child(numbers(download, cx));
    if window.viewport_size().width >= WIDE {
        let badges = badges(download);
        let badges = badges.into_iter().enumerate();
        details = details.child(
            text::xs(div(), theme)
                .mt(theme.space(1.))
                .flex()
                .flex_wrap()
                .items_center()
                .gap(theme.space(2.))
                .children(badges.map(|(index, badge)| badge_box(badge, index, cx))),
        );
    }
    let buttons = buttons(download, View::Cards, remove, cx);
    card(
        download,
        Some(select_box(download, cx)),
        details,
        buttons,
        cx,
    )
}

fn muted(cx: &App) -> Div {
    let theme = UiTheme::read(cx);
    text::xs(div(), theme).text_color(theme.colors.muted_foreground)
}

fn numbers(download: &DownloadState, cx: &App) -> Div {
    let theme = UiTheme::read(cx);
    let number = |icon: LucideIcon, text: String| {
        muted(cx)
            .flex()
            .items_center()
            .gap(theme.space(2.))
            .child(
                lucide(icon)
                    .flex_none()
                    .size(theme.space(4.))
                    .text_color(theme.colors.muted_foreground),
            )
            .child(text)
    };
    let line = || div().w(px(1.)).h(theme.space(4.)).bg(theme.colors.border);
    let length = match Kind::of(download) {
        Kind::Playlist => LucideIcon::ListVideo,
        _ => LucideIcon::Clock,
    };
    let file = match Kind::of_file(download) {
        Kind::Audio => LucideIcon::FileHeadphone,
        Kind::Unknown => LucideIcon::FileQuestionMark,
        Kind::Video | Kind::Playlist => LucideIcon::FileVideoCamera,
    };
    div()
        .mt(theme.space(1.))
        .flex()
        .flex_wrap()
        .items_center()
        .gap(theme.space(3.))
        .child(number(length, library::length(download)))
        .child(line())
        .child(number(file, library::file_size(download)))
        .child(line())
        .child(number(LucideIcon::AudioLines, library::bitrate(download)))
}

fn badge_box(badge: Badge, index: usize, cx: &App) -> AnyElement {
    let theme = UiTheme::read(cx);
    let icon = match badge.kind {
        BadgeKind::Playlist => Some(LucideIcon::ListVideo),
        BadgeKind::Trimmed => Some(LucideIcon::Scissors),
        BadgeKind::Plain => None,
    };
    div()
        .id(("badge", index))
        .test_support()
        .aria_label(badge.text.clone())
        .px(theme.space(2.))
        .py(theme.space(1.))
        .flex()
        .items_center()
        .gap(theme.space(2.))
        .rounded(theme.space(1.))
        .border_1()
        .border_color(theme.colors.border)
        .children(icon.map(|icon| {
            lucide(icon)
                .size(theme.space(4.))
                .text_color(theme.colors.foreground)
        }))
        .child(badge.text)
        .when_some(badge.details, |badge, details| {
            badge.anchored_tooltip(move |_, cx| text_tooltip(details.clone().into(), cx))
        })
        .into_any_element()
}

/// With names on a card. In the list only the first has one, the others are icons.
fn buttons(download: &DownloadState, view: View, remove: Remove, cx: &App) -> Div {
    let app = AppState::get(cx);
    let button = |name: &str, label: &'static str, icon, variant| {
        let button = Button::new(part(name, download)).icon(icon);
        match view {
            View::Cards => button.size(ButtonSize::Sm).variant(variant).label(label),
            View::List => button
                .size(ButtonSize::IconSm)
                .variant(variant)
                .aria_label(label),
        }
    };
    let named = |button: Button, label: &'static str| match view {
        View::Cards => button.into_any_element(),
        View::List => button
            .anchored_tooltip(move |_, cx| text_tooltip(label.into(), cx))
            .into_any_element(),
    };
    let id = &download.record.download_id;
    let library = |act: fn(&mut Library, &str, &mut Context<Library>)| {
        let (library, id) = (app.library.clone(), id.clone());
        move |_: &gpui_kit::ClickEvent, _: &mut Window, cx: &mut App| {
            library.update(cx, |library, cx| act(library, &id, cx))
        }
    };
    let open = Button::new(part("open", download))
        .size(ButtonSize::Sm)
        .icon(LucideIcon::Play)
        .label("Open")
        .on_click(library(|library, id, cx| library.show(id, Show::File, cx)));
    let reveal = button(
        "reveal",
        "Reveal",
        LucideIcon::FolderInput,
        ButtonVariant::Outline,
    )
    .on_click(library(|library, id, cx| {
        library.show(id, Show::Folder, cx)
    }));
    let search = button(
        "search",
        "Search",
        LucideIcon::Search,
        ButtonVariant::Outline,
    )
    .on_click(library(|library, id, cx| library.search(id, cx)));
    let removed = id.clone();
    let remove = button(
        "remove",
        "Remove",
        LucideIcon::Trash2,
        ButtonVariant::Destructive,
    )
    .on_click(move |_, window, cx| remove(&removed, window, cx));
    div()
        .child(open)
        // A sandboxed app can't reach the file manager.
        .when(!app.environment.flatpak, |buttons| {
            buttons.child(named(reveal, "Reveal"))
        })
        .child(named(search, "Search"))
        .child(named(remove, "Remove"))
}

#[cfg(test)]
mod tests {
    use crate::state::{AppState, Page, ToastKind};
    use crate::testing::{FakeBackend, download, open_completed, settle, type_over};
    use gpui_kit::test::{TestQueryExt as _, TestWindowExt as _};
    use gpui_kit::{SharedString, TestAppContext, VisualTestContext, px, size};
    use neodlp_core::downloader::repo::DownloadState;

    fn completed(id: &str) -> DownloadState {
        let mut download = download(id, "completed");
        download.url = format!("https://example.com/{id}");
        download.record.filepath = Some(format!("/downloads/{id}.mp4"));
        download
    }

    fn click(id: impl Into<SharedString>, cx: &mut VisualTestContext) {
        let id = id.into();
        cx.update(|window, cx| window.click(id, cx));
        settle(cx);
    }

    fn has(id: impl Into<SharedString>, cx: &mut VisualTestContext) -> bool {
        let id = id.into();
        cx.update(|window, _| window.try_find(id).is_some())
    }

    fn last_toast(app: &AppState, cx: &mut VisualTestContext) -> (ToastKind, String, String) {
        cx.update(|_, cx| {
            let toast = app.toasts.read(cx).iter().last().unwrap().clone();
            (toast.kind, toast.title.into(), toast.description.into())
        })
    }

    #[gpui_kit::test]
    fn the_latest_come_first_five_at_a_time(cx: &mut TestAppContext) {
        let downloads = (1..=7).map(|i| DownloadState {
            updated_at: Some(format!("2026-12-24 10:00:0{i}")),
            ..completed(&i.to_string())
        });
        let mut downloads: Vec<_> = downloads.collect();
        downloads.push(download("8", "paused"));
        let (app, _, cx) = open_completed(downloads, cx);
        click("view-cards", cx);
        cx.update(|window, _| {
            window.find_by_label("All (7)");
        });
        assert!(has("download-7", cx) && has("download-3", cx));
        assert!(!has("download-2", cx) && !has("download-8", cx));
        click("page-2", cx);
        assert!(has("download-2", cx) && has("download-1", cx) && !has("download-3", cx));

        // The last page may go away.
        cx.update(|_, cx| {
            app.downloads.update(cx, |downloads, cx| {
                for id in ["1", "2"] {
                    downloads.apply(crate::state::Change::Removed(id.into()));
                }
                cx.notify();
            })
        });
        settle(cx);
        assert!(has("download-7", cx) && !has("page-1", cx));
    }

    #[gpui_kit::test]
    fn files_are_opened_and_revealed_if_they_exist(cx: &mut TestAppContext) {
        let (app, backend, cx) = open_completed(vec![completed("a")], cx);
        click("open-a", cx);
        assert_eq!(last_toast(&app, cx).1, "Opening file");
        click("reveal-a", cx);
        assert_eq!(last_toast(&app, cx).1, "Revealing file");
        backend.file_exists.set(false);
        click("open-a", cx);
        assert_eq!(
            last_toast(&app, cx),
            (
                ToastKind::Info,
                "File unavailable".into(),
                "The file you are trying to open does not exist.".into()
            )
        );
        let shown = backend.calls();
        let shown: Vec<_> = shown
            .iter()
            .filter(|call| call.starts_with("show"))
            .collect();
        assert_eq!(
            shown,
            ["show File /downloads/a.mp4", "show Folder /downloads/a.mp4"]
        );
    }

    #[gpui_kit::test]
    fn searching_again_goes_to_the_downloader(cx: &mut TestAppContext) {
        let (app, backend, cx) = open_completed(vec![completed("a")], cx);
        click("search-a", cx);
        cx.update(|_, cx| assert_eq!(*app.page.read(cx), Page::Downloader));
        cx.update(|_, cx| {
            let mut toasts = app.toasts.read(cx).iter();
            assert!(toasts.any(|toast| toast.title == "Initiating Video Search"));
        });
        let search = "fetch_metadata https://example.com/a".to_string();
        assert!(backend.calls().contains(&search));
    }

    fn removals(backend: &FakeBackend) -> Vec<String> {
        let calls = backend.calls().into_iter();
        calls.filter(|call| call.starts_with("remove")).collect()
    }

    #[gpui_kit::test]
    fn removing_asks_first_and_keeps_the_file(cx: &mut TestAppContext) {
        let (app, backend, cx) = open_completed(vec![completed("a")], cx);
        click("remove-a", cx);
        click("delete-files", cx);
        click("remove-no", cx);
        assert!(removals(&backend).is_empty());

        // The answer to the last question isn't remembered: it would delete a file.
        click("remove-a", cx);
        click("remove-yes", cx);
        assert_eq!(removals(&backend), ["remove_download a delete=false"]);
        assert_eq!(
            last_toast(&app, cx),
            (
                ToastKind::Success,
                "Removed from downloads".into(),
                "The download for \"Video a\" has been removed successfully.".into()
            )
        );
    }

    #[gpui_kit::test]
    fn the_file_can_be_deleted_too(cx: &mut TestAppContext) {
        let (app, backend, cx) = open_completed(vec![completed("a")], cx);
        *backend.answer.borrow_mut() = Err("in use".into());
        for expected in ["Failed to delete download", "Deleted from downloads"] {
            click("remove-a", cx);
            click("delete-files", cx);
            click("remove-yes", cx);
            assert_eq!(last_toast(&app, cx).1, expected);
            *backend.answer.borrow_mut() = Ok(());
        }
        assert_eq!(removals(&backend), ["remove_download a delete=true"; 2]);
    }

    #[gpui_kit::test]
    fn the_name_of_the_box_checks_it_too(cx: &mut TestAppContext) {
        let (_, backend, cx) = open_completed(vec![completed("a")], cx);
        for (clicks, delete) in [(1, true), (2, false)] {
            click("remove-a", cx);
            for _ in 0..clicks {
                click("delete-files-label", cx);
            }
            click("remove-yes", cx);
            let expected = format!("remove_download a delete={delete}");
            assert_eq!(removals(&backend).last(), Some(&expected));
        }
    }

    #[gpui_kit::test]
    fn badges_need_a_wide_window(cx: &mut TestAppContext) {
        let mut video = completed("a");
        video.record.vcodec = Some("av01".into());
        let (_, _, cx) = open_completed(vec![video], cx);
        click("view-cards", cx);
        assert!(cx.update(|window, _| window.try_find(("badge", 0usize)).is_none()));
        cx.simulate_resize(size(px(1400.), px(900.)));
        settle(cx);
        cx.update(|window, _| {
            window.find_by_label("AV01");
        });
    }

    #[gpui_kit::test]
    fn an_empty_library_leads_to_the_downloader(cx: &mut TestAppContext) {
        let (app, _, cx) = open_completed(Vec::new(), cx);
        click("new-download", cx);
        cx.update(|_, cx| assert_eq!(*app.page.read(cx), Page::Downloader));
    }

    fn of_type(id: &str, filetype: &str) -> DownloadState {
        let mut download = completed(id);
        download.record.filetype = Some(filetype.into());
        download
    }

    #[gpui_kit::test]
    fn a_list_of_ten_unless_cards_are_wanted(cx: &mut TestAppContext) {
        let downloads = (1..=11).map(|i| completed(&i.to_string())).collect();
        let (_, backend, cx) = open_completed(downloads, cx);
        let shown = |cx: &mut VisualTestContext| {
            (1..=11)
                .filter(|i| has(format!("download-{i}"), cx))
                .count()
        };
        let height = |cx: &mut VisualTestContext| {
            let first = (1..=11).find(|i| has(format!("download-{i}"), cx)).unwrap();
            cx.update(|window, _| {
                let id = SharedString::from(format!("download-{first}"));
                window.find(id).bounds().size.height
            })
        };
        assert_eq!(shown(cx), 10);
        assert!(height(cx) < px(60.));
        click("view-cards", cx);
        assert_eq!(shown(cx), 5);
        assert!(height(cx) > px(100.));
        assert_eq!(backend.calls().last().unwrap(), "update_kv view=Cards");
    }

    #[gpui_kit::test]
    fn videos_and_audio_can_be_shown_alone(cx: &mut TestAppContext) {
        let downloads = vec![
            of_type("v", "video+audio"),
            of_type("a", "audio"),
            completed("?"),
        ];
        let (_, _, cx) = open_completed(downloads, cx);
        for (filter, expected) in [
            ("filter-audio", [false, true, false]),
            ("filter-video", [true, false, false]),
            ("filter-all", [true, true, true]),
        ] {
            click(filter, cx);
            let shown = ["download-v", "download-a", "download-?"].map(|id| has(id, cx));
            assert_eq!(shown, expected, "{filter}");
        }
    }

    #[gpui_kit::test]
    fn a_filter_may_leave_nothing(cx: &mut TestAppContext) {
        let (_, _, cx) = open_completed(vec![of_type("v", "video")], cx);
        click("filter-audio", cx);
        assert!(has("new-download", cx) && !has("select-all", cx));
    }

    #[gpui_kit::test]
    fn searching_narrows_the_list(cx: &mut TestAppContext) {
        let mut downloads: Vec<_> = (1..=11).map(|i| of_type(&i.to_string(), "video")).collect();
        downloads.push(of_type("song", "audio"));
        downloads[11].title = "Ein Käse Lied".into();
        let (app, _, cx) = open_completed(downloads, cx);
        click("page-2", cx);
        click("select-all", cx);
        type_over("Search library", "lied KÄSE", cx);
        assert!(has("download-song", cx) && !has("download-1", cx));
        assert!(!has("remove-selected", cx), "the selection starts over");
        click("filter-video", cx);
        cx.update(|window, _| {
            window.find_by_label("Search library");
        });
        assert!(has("nothing", cx) && !has("new-download", cx));
        click("clear-search-results", cx);
        assert!(has("download-1", cx) || has("download-11", cx));
        cx.update(|_, cx| assert_eq!(app.library.read(cx).query(), ""));
        type_over("Search library", "x", cx);
        click("clear-library-search", cx);
        cx.update(|window, _| {
            let field = window.find_by_label("Search library");
            assert_eq!(field.value().unwrap_or_default().to_string(), "");
        });
    }

    #[gpui_kit::test]
    fn several_can_be_removed_at_once(cx: &mut TestAppContext) {
        let downloads = ["a", "b", "c"].map(completed).into();
        let (app, backend, cx) = open_completed(downloads, cx);
        assert!(!has("remove-selected", cx));
        click("select-a", cx);
        click("select-c", cx);
        click("view-cards", cx);
        click("select-b", cx);
        click("select-b", cx);
        click("remove-selected", cx);
        cx.update(|window, _| {
            window.find_by_label("Delete downloaded files");
        });
        click("delete-files", cx);
        click("remove-yes", cx);
        let mut removed = removals(&backend);
        removed.sort();
        assert_eq!(
            removed,
            [
                "remove_download a delete=true",
                "remove_download c delete=true"
            ]
        );
        assert_eq!(
            last_toast(&app, cx).2,
            "2 downloads have been deleted successfully."
        );
        assert!(!has("remove-selected", cx), "nothing is selected any more");
    }

    #[gpui_kit::test]
    fn the_box_and_the_actions_are_beside_the_views(cx: &mut TestAppContext) {
        let (_, _, cx) = open_completed(["a", "b"].map(completed).into(), cx);
        let place = |id: &'static str, cx: &mut VisualTestContext| {
            cx.update(|window, _| window.find(id).bounds())
        };
        let before = place("select-all", cx);
        click("select-a", cx);
        let [remove, all, list] =
            ["remove-selected", "select-all", "view-list"].map(|id| place(id, cx));
        assert!(remove.right() < all.left() && all.right() < list.left());
        assert!((remove.center().y - list.center().y).abs() <= px(1.));
        assert!((all.center().y - list.center().y).abs() <= px(1.));
        assert!((all.left() - before.left()).abs() < px(12.));
        assert_eq!(
            remove.size.height,
            px(36.),
            "a normal button, as high as the groups"
        );
    }

    #[gpui_kit::test]
    fn all_means_what_the_filter_shows(cx: &mut TestAppContext) {
        let mut downloads = vec![of_type("v", "video")];
        downloads.extend((1..=12).map(|i| of_type(&i.to_string(), "audio")));
        let (_, backend, cx) = open_completed(downloads, cx);
        click("select-v", cx);
        click("filter-audio", cx);
        assert!(!has("remove-selected", cx), "the video is out of sight");
        click("select-all", cx);
        click("select-all", cx);
        assert!(!has("remove-selected", cx));
        click("select-all-label", cx);
        click("remove-selected", cx);
        click("remove-yes", cx);
        let removed = removals(&backend);
        assert_eq!(removed.len(), 12, "also those on the next page");
        assert!(!removed.contains(&"remove_download v delete=false".into()));
    }

    #[gpui_kit::test]
    fn what_could_not_be_removed_stays_selected(cx: &mut TestAppContext) {
        let (app, backend, cx) = open_completed(["a", "b"].map(completed).into(), cx);
        *backend.answer.borrow_mut() = Err("in use".into());
        click("select-all", cx);
        click("remove-selected", cx);
        click("remove-yes", cx);
        assert_eq!(last_toast(&app, cx).1, "Failed to remove download");
        assert!(has("remove-selected", cx));
    }
}
