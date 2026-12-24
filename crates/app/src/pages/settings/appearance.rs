use super::rows::{chip, panel, section, settings};
use crate::settings::save;
use crate::theme::SCHEMES;
use crate::ui::theme::{ThemeMode, UiTheme, primitives::text};
use crate::ui::toggle_group::{ToggleGroup, ToggleGroupItem};
use gpui_icons::{LucideIcon, lucide};
use gpui_kit::prelude::*;
use gpui_kit::{App, Div, Rgba, rgb};
use neodlp_core::settings::{ColorScheme, Theme};

const THEMES: [(Theme, &str, &str, LucideIcon); 3] = [
    (Theme::Light, "theme-light", "Light", LucideIcon::Sun),
    (Theme::Dark, "theme-dark", "Dark", LucideIcon::Moon),
    (Theme::System, "theme-system", "System", LucideIcon::Monitor),
];

pub fn appearance(cx: &App) -> Div {
    panel(
        [
            section("Theme", "Choose app interface theme", cx)
                .items_start()
                .child(themes(cx)),
            section("Color Scheme", "Choose app interface color scheme", cx).child(schemes(cx)),
        ],
        cx,
    )
}

fn themes(cx: &App) -> ToggleGroup {
    let theme = UiTheme::read(cx);
    let dark = theme.mode == ThemeMode::Dark;
    let current = settings(cx).theme;
    let transparent = theme.colors.muted.opacity(0.);
    // Chosen and not, in the old app's neutral greys.
    let (fill, on, off) = if dark {
        (rgb(0x404040), rgb(0xF5F5F5), rgb(0xA1A1A1))
    } else {
        (rgb(0xFFFFFF), theme.colors.foreground, rgb(0x737373))
    };
    let group = ToggleGroup::new("theme")
        .aria_label("Theme")
        .joined(false)
        .gap(theme.space(1.))
        .p(theme.space(1.))
        .rounded(theme.radius.lg)
        .bg(theme.colors.muted)
        .value([current_id(current)])
        .on_change(|chosen, _, cx| {
            let chosen = THEMES
                .iter()
                .find(|(_, id, ..)| chosen.first().is_some_and(|value| value == id));
            if let Some((theme, ..)) = chosen {
                save(|settings| settings.theme = *theme, cx)
            }
        });
    THEMES.iter().fold(group, |group, (value, id, name, icon)| {
        let (color, fill) = if *value == current {
            (on, fill)
        } else {
            (off, transparent)
        };
        let item = text::sm(ToggleGroupItem::new(*id, *id), theme)
            .aria_label(*name)
            .h(theme.space(8.))
            .px(theme.space(2.5))
            .gap(theme.space(1.5))
            .bg(fill)
            .text_color(color)
            .child(lucide(*icon).size(theme.space(4.)).text_color(color))
            .child(*name);
        group.item(item)
    })
}

fn current_id(theme: Theme) -> &'static str {
    THEMES
        .iter()
        .find(|(value, ..)| *value == theme)
        .map_or("", |(_, id, ..)| id)
}

fn schemes(cx: &App) -> ToggleGroup {
    let current = settings(cx).color_scheme;
    let dark = UiTheme::read(cx).mode == ThemeMode::Dark;
    let group = ToggleGroup::new("color-scheme")
        .aria_label("Color Scheme")
        .joined(false)
        .flex_wrap()
        .value([name(current)])
        .on_change(|chosen, _, cx| {
            let chosen = SCHEMES
                .iter()
                .find(|scheme| chosen.first().is_some_and(|value| value == name(**scheme)));
            if let Some(scheme) = chosen {
                save(|settings| settings.color_scheme = *scheme, cx)
            }
        });
    SCHEMES.iter().fold(group, |group, scheme| {
        let id = format!("scheme-{}", name(*scheme).to_lowercase());
        let dot = Some(color(*scheme, dark));
        let title = name(*scheme);
        group.item(chip(id, title, title, *scheme == current, dot, cx))
    })
}

fn name(scheme: ColorScheme) -> &'static str {
    match scheme {
        ColorScheme::Default => "Default",
        ColorScheme::Blue => "Blue",
        ColorScheme::Green => "Green",
        ColorScheme::Orange => "Orange",
        ColorScheme::Red => "Red",
        ColorScheme::Rose => "Rose",
        ColorScheme::Violet => "Violet",
        ColorScheme::Yellow => "Yellow",
    }
}

fn color(scheme: ColorScheme, dark: bool) -> Rgba {
    rgb(match scheme {
        ColorScheme::Default if dark => 0xF5F5F5,
        ColorScheme::Default => 0x171717,
        ColorScheme::Blue => 0x2B7FFF,
        ColorScheme::Green => 0x00C950,
        ColorScheme::Orange => 0xFF6900,
        ColorScheme::Red => 0xFB2C36,
        ColorScheme::Rose => 0xFF2056,
        ColorScheme::Violet => 0x8E51FF,
        ColorScheme::Yellow => 0xF0B100,
    })
}
