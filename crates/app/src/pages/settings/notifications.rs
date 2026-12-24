use super::rows::{panel, section, setting_row, settings, subtitle};
use crate::state::AppState;
use crate::ui::theme::UiTheme;
use gpui_kit::prelude::*;
use gpui_kit::{App, Div};

pub fn notifications(cx: &App) -> Div {
    let theme = UiTheme::read(cx);
    let values = settings(cx);
    let flatpak = AppState::get(cx).environment.flatpak;
    let unused = !values.enable_notifications || flatpak;
    panel(
        [section(
            "Desktop Notifications",
            "Enable desktop notifications for app events (updates, download completions, etc.)",
            cx,
        )
        .child(setting_row(
            "enable-notifications",
            "Enable Notifications",
            values.enable_notifications,
            flatpak,
            |s, on| s.enable_notifications = on,
            cx,
        ))
        .child(
            subtitle("Notification Categories", cx)
                .mt(theme.space(5.))
                .mb(theme.space(3.)),
        )
        .child(
            setting_row(
                "update-notification",
                "App Updates",
                values.update_notification,
                unused,
                |s, on| s.update_notification = on,
                cx,
            )
            .mb(theme.space(3.)),
        )
        .child(setting_row(
            "download-completion-notification",
            "Download Completion",
            values.download_completion_notification,
            unused,
            |s, on| s.download_completion_notification = on,
            cx,
        ))],
        cx,
    )
}
