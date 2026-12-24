use super::rows::{panel, section, setting_row, settings, subtitle};
use crate::ui::theme::UiTheme;
use gpui_kit::prelude::*;
use gpui_kit::{App, Div};

pub fn debug(cx: &App) -> Div {
    let theme = UiTheme::read(cx);
    let downloads = &settings(cx).downloads;
    panel(
        [section(
            "Debug Mode",
            "Enable debug mode for troubleshooting issues (get debug logs, download ids, and more)",
            cx,
        )
        .child(setting_row(
            "debug-mode",
            "Enable Debug Mode",
            downloads.debug_mode,
            false,
            |s, on| s.downloads.debug_mode = on,
            cx,
        ))
        .child(
            subtitle("Logging Options", cx)
                .mt(theme.space(5.))
                .mb(theme.space(3.)),
        )
        .child(
            setting_row(
                "log-verbose",
                "Verbose Logging",
                downloads.log_verbose,
                !downloads.debug_mode,
                |s, on| s.downloads.log_verbose = on,
                cx,
            )
            .mb(theme.space(3.)),
        )
        .child(setting_row(
            "log-progress",
            "Log Progress",
            downloads.log_progress,
            !downloads.debug_mode,
            |s, on| s.downloads.log_progress = on,
            cx,
        ))],
        cx,
    )
}
