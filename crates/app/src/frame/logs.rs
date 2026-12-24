//! The log viewer: this session's messages, latest on top.

use crate::state::{AppState, LogLine};
use crate::ui::button::{Button, ButtonVariant};
use crate::ui::dialog::{
    DialogHandle, dialog_close, dialog_description, dialog_footer, dialog_header, dialog_popup,
    dialog_title, dialog_with,
};
use crate::ui::theme::UiTheme;
use gpui_icons::LucideIcon;
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, ClipboardItem, Context, FontWeight, ListAlignment, ListOffset, ListState,
    Pixels, Rgba, Subscription, Task, Window, div, list, px, rgb,
};
use jiff::tz::TimeZone;
use neodlp_core::downloader::manager::LogLevel;
use std::time::Duration;

const COPIED: Duration = Duration::from_millis(1500);
const BOX_HEIGHT: Pixels = px(284.);
/// A line takes at least 40 px, so from here on the box has its full height. A virtual list
/// can't tell how high its contents are before it knows its width.
const FILLS_THE_BOX: usize = 8;

pub struct LogViewer {
    dialog: DialogHandle,
    list: ListState,
    /// How many lines the list has been told about, see `Logs::added`.
    seen: usize,
    /// Shows that copying worked until it ends.
    copied: Option<Task<()>>,
    _subscription: Subscription,
}

impl LogViewer {
    pub fn new(cx: &mut Context<Self>) -> Self {
        let logs = AppState::get(cx).logs;
        let subscription = cx.observe(&logs, |this, _, cx| {
            if this.dialog.is_open() {
                cx.notify();
            }
        });
        Self {
            dialog: DialogHandle::new(false),
            list: ListState::new(0, ListAlignment::Top, px(200.)),
            seen: 0,
            copied: None,
            _subscription: subscription,
        }
    }

    pub fn dialog(&self) -> &DialogHandle {
        &self.dialog
    }

    /// Puts new lines on top without moving what the user has scrolled to.
    fn update_list(&mut self, cx: &App) {
        let logs = AppState::get(cx).logs;
        let logs = logs.read(cx);
        let (count, before) = (logs.len(), self.list.item_count());
        let new = logs.added() - self.seen;
        self.seen = logs.added();
        if new > count || count < before {
            self.list.reset(count);
            return;
        }
        if new == 0 {
            return;
        }
        let top = self.list.logical_scroll_top();
        self.list.splice(0..0, new);
        // The oldest ones may have been dropped.
        self.list.splice(count..before + new, 0);
        if top.item_ix == 0 && top.offset_in_item == px(0.) {
            self.list.scroll_to(ListOffset {
                item_ix: 0,
                offset_in_item: px(0.),
            });
        }
    }

    fn copy(&mut self, cx: &mut Context<Self>) {
        let logs = AppState::get(cx).logs;
        let text: Vec<_> = logs.read(cx).iter().map(as_text).collect();
        cx.write_to_clipboard(ClipboardItem::new_string(text.join("\n")));
        self.copied = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(COPIED).await;
            let _ = this.update(cx, |this, cx| {
                this.copied = None;
                cx.notify();
            });
        }));
        cx.notify();
    }
}

fn level_name(level: LogLevel) -> &'static str {
    match level {
        LogLevel::Info => "INFO",
        LogLevel::Warning => "WARNING",
        LogLevel::Error => "ERROR",
        LogLevel::Progress => "PROGRESS",
    }
}

fn time(line: &LogLine, zone: TimeZone) -> String {
    match jiff::Timestamp::try_from(line.time) {
        Ok(time) => time
            .to_zoned_datetime(zone)
            .strftime("%-I:%M:%S %p")
            .to_string(),
        Err(_) => String::new(),
    }
}

fn as_text(line: &LogLine) -> String {
    format!(
        "{} [{}] {}: {}",
        time(line, TimeZone::system()),
        level_name(line.level),
        line.source,
        line.message
    )
}

fn line(index: usize, cx: &App) -> AnyElement {
    let theme = UiTheme::read(cx);
    let logs = AppState::get(cx).logs;
    let Some(line) = logs.read(cx).latest(index) else {
        return div().into_any_element();
    };
    let color: Rgba = match line.level {
        LogLevel::Info => theme.colors.foreground,
        LogLevel::Warning => rgb(0xFE9A00),
        LogLevel::Error => rgb(0xFB2C36),
        LogLevel::Progress => rgb(0x00BC7D),
    };
    div()
        .w_full()
        .pb(theme.space(2.))
        .flex()
        .flex_col()
        .text_size(theme.text(12.))
        .line_height(theme.text(16.))
        .text_color(color)
        .child(
            div()
                .flex()
                .gap(theme.space(1.))
                .child(
                    div()
                        .font_weight(FontWeight::BOLD)
                        .child(time(line, TimeZone::system())),
                )
                .child(format!("[{}]", level_name(line.level)))
                .child(div().italic().child(line.source.clone()))
                .child(":"),
        )
        .child(
            div()
                .w_full()
                .font_family(theme.fonts.mono.clone())
                .child(line.message.clone()),
        )
        .into_any_element()
}

impl Render for LogViewer {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.dialog.is_open() {
            self.update_list(cx);
        }
        let logs = AppState::get(cx).logs;
        let count = logs.read(cx).len();
        let empty = count == 0;
        let list_state = self.list.clone();
        let copy_icon = if self.copied.is_some() {
            LucideIcon::Check
        } else {
            LucideIcon::Copy
        };
        let copy = cx.listener(|this, _, _, cx| this.copy(cx));
        dialog_with(
            "logs",
            &self.dialog,
            |_, cx| {
                let theme = UiTheme::read(cx).clone();
                let lines = div()
                    .bg(theme.colors.background)
                    .p(theme.space(2.))
                    .map(|area| {
                        if empty {
                            area.child(
                                div()
                                    .text_size(theme.text(14.))
                                    .line_height(theme.text(20.))
                                    .text_color(theme.colors.muted_foreground)
                                    .child("NO LOGS TO SHOW!"),
                            )
                        } else if count < FILLS_THE_BOX {
                            area.child(
                                div()
                                    .id("log-lines")
                                    .max_h(BOX_HEIGHT)
                                    .overflow_y_scroll()
                                    .children((0..count).map(|index| line(index, cx))),
                            )
                        } else {
                            area.child(
                                list(list_state, |index, _, cx| line(index, cx))
                                    .w_full()
                                    .h(BOX_HEIGHT),
                            )
                        }
                    });
                dialog_popup("logs-popup", "Log Viewer", cx)
                    .max_w(px(600.))
                    .child(
                        dialog_header(cx)
                            .child(dialog_title("logs-title", cx).child("Log Viewer"))
                            .child(
                                dialog_description("logs-description", cx)
                                    .child("Monitor real-time app session logs (latest on top)"),
                            ),
                    )
                    .child(lines)
                    .child(
                        dialog_footer(cx)
                            .child(
                                Button::new("clear-logs")
                                    .variant(ButtonVariant::Destructive)
                                    .disabled(empty)
                                    .icon(LucideIcon::BrushCleaning)
                                    .label("Clear Logs")
                                    .on_click(move |_, _, cx| {
                                        logs.update(cx, |logs, cx| {
                                            logs.clear();
                                            cx.notify();
                                        })
                                    }),
                            )
                            .child(
                                Button::new("copy-logs")
                                    .disabled(empty)
                                    .icon(copy_icon)
                                    .label("Copy Logs")
                                    .on_click(copy),
                            ),
                    )
                    .child(dialog_close("logs-close", cx))
            },
            window,
            cx,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{open_window, settle};
    use gpui_kit::test::TestWindowExt as _;
    use gpui_kit::{TestAppContext, VisualTestContext};
    use std::time::UNIX_EPOCH;

    #[test]
    fn times_are_shown_like_a_clock() {
        let at = |seconds| LogLine {
            time: UNIX_EPOCH + Duration::from_secs(seconds),
            level: LogLevel::Info,
            source: "S".into(),
            message: "m".into(),
        };
        assert_eq!(
            time(&at(9 * 3600 + 5 * 60 + 7), TimeZone::UTC),
            "9:05:07 AM"
        );
        assert_eq!(time(&at(12 * 3600), TimeZone::UTC), "12:00:00 PM");
        assert_eq!(time(&at(16 * 3600 + 36 * 60), TimeZone::UTC), "4:36:00 PM");
    }

    fn log(app: &AppState, message: &str, cx: &mut VisualTestContext) {
        cx.update(|_, cx| app.log(LogLevel::Warning, "YT-DLP", message, cx));
    }

    #[gpui_kit::test]
    fn the_messages_can_be_copied_and_cleared(cx: &mut TestAppContext) {
        let (_, app, cx) = open_window(cx);
        cx.update(|window, cx| window.click("open-logs", cx));
        settle(cx);
        cx.update(|window, cx| window.click("copy-logs", cx));
        assert!(cx.read_from_clipboard().is_none(), "nothing to copy");

        log(&app, "one", cx);
        log(&app, "two", cx);
        settle(cx);
        cx.update(|window, cx| window.click("copy-logs", cx));
        let copied = cx
            .read_from_clipboard()
            .and_then(|item| item.text())
            .unwrap();
        let lines: Vec<_> = copied.lines().collect();
        assert_eq!(lines.len(), 2);
        assert!(lines[0].ends_with("M [WARNING] YT-DLP: one"), "{copied}");

        cx.update(|window, cx| window.click("clear-logs", cx));
        cx.update(|_, cx| assert!(app.logs.read(cx).is_empty()));
    }

    #[gpui_kit::test]
    fn new_messages_come_on_top_without_moving_what_is_being_read(cx: &mut TestAppContext) {
        let (_, app, cx) = open_window(cx);
        let viewer = cx.update(|_, cx| cx.new(LogViewer::new));
        for i in 0..50 {
            log(&app, &i.to_string(), cx);
        }
        let top = |cx: &mut VisualTestContext| {
            viewer.update(cx, |viewer, cx| {
                viewer.update_list(cx);
                (
                    viewer.list.item_count(),
                    viewer.list.logical_scroll_top().item_ix,
                )
            })
        };
        assert_eq!(top(cx), (50, 0));
        log(&app, "new", cx);
        assert_eq!(top(cx), (51, 0));
        viewer.update(cx, |viewer, _| {
            viewer.list.scroll_to(ListOffset {
                item_ix: 10,
                offset_in_item: px(0.),
            })
        });
        log(&app, "newer", cx);
        assert_eq!(top(cx), (52, 11));
        cx.update(|_, cx| app.logs.update(cx, |logs, _| logs.clear()));
        assert_eq!(top(cx).0, 0);
        log(&app, "after", cx);
        assert_eq!(top(cx).0, 1);
    }
}
