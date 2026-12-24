use super::rows::{
    chip, choices, enabled, panel, section, setting_row, settings, status, subtitle,
};
use crate::settings::save;
use crate::ui::theme::UiTheme;
use crate::ui::toggle_group::ToggleGroup;
use gpui_kit::prelude::*;
use gpui_kit::{App, Div};
use neodlp_core::logic::sponsorblock::{Action, is_configured};

const CHOICES: [(&str, &str); 3] = [("default", "Default"), ("all", "All"), ("custom", "Custom")];

pub fn sponsorblock(cx: &App) -> Div {
    let theme = UiTheme::read(cx);
    let downloads = &settings(cx).downloads;
    let off = downloads.use_custom_commands;
    let action = Action::current(downloads);
    let summary = format!(
        "(Configured: {}, Mode: {action:?}, Status: {})",
        if is_configured(downloads) {
            "Yes"
        } else {
            "No"
        },
        enabled(downloads.use_sponsorblock && !off)
    );
    let title = |text, cx| subtitle(text, cx).mb(theme.space(3.));
    panel(
        [section(
            "Sponsorblock",
            "Use sponsorblock to remove/mark unwanted segments in videos (sponsorships, intros, \
             outros, etc.)",
            cx,
        )
        .child(
            setting_row(
                "use-sponsorblock",
                "Use Sponsorblock",
                downloads.use_sponsorblock,
                off,
                |s, on| s.downloads.use_sponsorblock = on,
                cx,
            )
            .mb(theme.space(4.)),
        )
        .child(choices(
            "sponsorblock-mode",
            "Sponsorblock Mode",
            &[("remove", "Remove Segments"), ("mark", "Mark Segments")],
            &downloads.sponsorblock_mode,
            !downloads.use_sponsorblock || off,
            |s, mode| s.downloads.sponsorblock_mode = mode,
            cx,
        ))
        .child(title("Sponsorblock Remove Categories", cx).mt(theme.space(5.)))
        .child(choices(
            "sponsorblock-remove",
            "Sponsorblock Remove Categories",
            &CHOICES,
            &downloads.sponsorblock_remove,
            off,
            |s, choice| s.downloads.sponsorblock_remove = choice,
            cx,
        ))
        .child(categories(Action::Remove, cx))
        .child(title("Sponsorblock Mark Categories", cx).mt(theme.space(4.)))
        .child(choices(
            "sponsorblock-mark",
            "Sponsorblock Mark Categories",
            &CHOICES,
            &downloads.sponsorblock_mark,
            off,
            |s, choice| s.downloads.sponsorblock_mark = choice,
            cx,
        ))
        .child(categories(Action::Mark, cx).mb(theme.space(2.)))
        .child(status(summary, cx))],
        cx,
    )
}

/// Shows what the choice stands for. Only a custom one can be changed here.
fn categories(action: Action, cx: &App) -> ToggleGroup {
    let downloads = &settings(cx).downloads;
    let (id, name, choice) = match action {
        Action::Remove => (
            "remove",
            "Removed Categories",
            &downloads.sponsorblock_remove,
        ),
        Action::Mark => ("mark", "Marked Categories", &downloads.sponsorblock_mark),
    };
    let chosen = action.chosen(downloads);
    let group = ToggleGroup::new(format!("{id}-categories"))
        .aria_label(name)
        .multiple(true)
        .joined(false)
        .flex_wrap()
        .mt(UiTheme::read(cx).space(3.))
        .value(chosen.clone())
        .disabled(choice != "custom" || downloads.use_custom_commands)
        .on_change(move |chosen, _, cx| {
            let chosen: Vec<_> = chosen.iter().map(ToString::to_string).collect();
            save(
                move |s| match action {
                    Action::Remove => s.downloads.sponsorblock_remove_categories = chosen.clone(),
                    Action::Mark => s.downloads.sponsorblock_mark_categories = chosen.clone(),
                },
                cx,
            )
        });
    action.categories().fold(group, |group, category| {
        let pressed = chosen.iter().any(|code| code == category.code);
        let id = format!("{id}-{}", category.code);
        group.item(chip(id, category.code, category.label, pressed, None, cx))
    })
}
