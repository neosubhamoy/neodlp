//! The colour schemes, fonts and corners of the app, and which of them the settings ask for.

use crate::state::AppState;
use crate::ui::app::bundled_fonts;
use crate::ui::theme::{self, Appearance, ThemeMode, UiTheme};
use gpui_kit::{App, px};
use neodlp_core::settings::{ColorScheme, Theme};
use std::borrow::Cow;

const FONT: &str = "Inter";

const FONT_FILES: [&[u8]; 5] = [
    include_bytes!("../assets/fonts/Inter-Regular.ttf"),
    include_bytes!("../assets/fonts/Inter-Italic.ttf"),
    include_bytes!("../assets/fonts/Inter-Medium.ttf"),
    include_bytes!("../assets/fonts/Inter-SemiBold.ttf"),
    include_bytes!("../assets/fonts/Inter-Bold.ttf"),
];

pub const SCHEMES: [ColorScheme; 8] = [
    ColorScheme::Default,
    ColorScheme::Blue,
    ColorScheme::Green,
    ColorScheme::Orange,
    ColorScheme::Red,
    ColorScheme::Rose,
    ColorScheme::Violet,
    ColorScheme::Yellow,
];

fn css(scheme: ColorScheme) -> &'static str {
    match scheme {
        ColorScheme::Default => include_str!("../assets/themes/default.css"),
        ColorScheme::Blue => include_str!("../assets/themes/blue.css"),
        ColorScheme::Green => include_str!("../assets/themes/green.css"),
        ColorScheme::Orange => include_str!("../assets/themes/orange.css"),
        ColorScheme::Red => include_str!("../assets/themes/red.css"),
        ColorScheme::Rose => include_str!("../assets/themes/rose.css"),
        ColorScheme::Violet => include_str!("../assets/themes/violet.css"),
        ColorScheme::Yellow => include_str!("../assets/themes/yellow.css"),
    }
}

/// The light and the dark theme of a scheme.
fn pair(scheme: ColorScheme) -> (UiTheme, UiTheme) {
    let build = |mode| {
        let mut theme =
            UiTheme::from_shadcn_css(css(scheme), mode).expect("the built-in themes are valid");
        theme.fonts.body = FONT.into();
        theme.fonts.heading = FONT.into();
        // gpuicn multiplies the base radius; our Tailwind theme adds to it.
        let base = theme.radius.lg;
        theme.radius.sm = base - px(4.);
        theme.radius.md = base - px(2.);
        theme.radius.xl = base + px(4.);
        theme
    };
    (build(ThemeMode::Light), build(ThemeMode::Dark))
}

/// Loads the fonts and components, and shows the default scheme in the system's light or dark mode.
pub fn init(cx: &mut App) {
    let fonts = FONT_FILES
        .into_iter()
        .map(Cow::Borrowed)
        .chain(bundled_fonts())
        .collect();
    if let Err(e) = cx.text_system().add_fonts(fonts) {
        log::warn!("Could not load the fonts: {e:#}");
    }
    let (light, dark) = pair(ColorScheme::Default);
    // Before `init`, which would otherwise start with a theme of its own.
    UiTheme::set_pair(cx, light, dark);
    theme::init(cx);
}

/// Like [`init`], then follows the settings. Needs [`AppState`].
pub fn install(cx: &mut App) {
    init(cx);
    let settings = AppState::get(cx).settings;
    let mut shown = (Theme::System, ColorScheme::Default);
    cx.observe(&settings, move |settings, cx| {
        let values = &settings.read(cx).values;
        let wanted = (values.theme, values.color_scheme);
        if wanted != shown {
            shown = wanted;
            show(wanted.0, wanted.1, cx);
        }
    })
    .detach();
}

pub fn show(theme: Theme, scheme: ColorScheme, cx: &mut App) {
    let (light, dark) = pair(scheme);
    UiTheme::set_pair(cx, light, dark);
    UiTheme::set_appearance(cx, appearance(theme));
}

fn appearance(theme: Theme) -> Appearance {
    match theme {
        Theme::Dark => Appearance::Dark,
        Theme::Light => Appearance::Light,
        Theme::System => Appearance::System,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backend::Loaded;
    use crate::state::{AppState, Environment};
    use crate::testing::FakeBackend;
    use gpui_kit::{Rgba, TestAppContext, px, rgb};

    const TOKENS: [&str; 31] = [
        "background",
        "foreground",
        "card",
        "card-foreground",
        "popover",
        "popover-foreground",
        "primary",
        "primary-foreground",
        "secondary",
        "secondary-foreground",
        "muted",
        "muted-foreground",
        "accent",
        "accent-foreground",
        "destructive",
        "border",
        "input",
        "ring",
        "chart-1",
        "chart-2",
        "chart-3",
        "chart-4",
        "chart-5",
        "sidebar",
        "sidebar-foreground",
        "sidebar-primary",
        "sidebar-primary-foreground",
        "sidebar-accent",
        "sidebar-accent-foreground",
        "sidebar-border",
        "sidebar-ring",
    ];

    /// A forgotten colour would silently come from gpuicn's own theme.
    #[test]
    fn all_sixteen_themes_define_every_colour() {
        for scheme in SCHEMES {
            let blocks = css(scheme).split('}').collect::<Vec<_>>();
            for (block, selector) in blocks.iter().zip([":root", ".dark"]) {
                assert!(block.contains(selector));
                for token in TOKENS {
                    let count = block.matches(&format!("--{token}:")).count();
                    assert_eq!(count, 1, "{token} in {scheme:?} {selector}");
                }
            }
            pair(scheme);
        }
    }

    fn close(a: Rgba, b: u32) -> bool {
        let b = rgb(b);
        [(a.r, b.r), (a.g, b.g), (a.b, b.b)]
            .iter()
            .all(|(a, b)| (a - b).abs() < 0.006)
    }

    #[test]
    fn the_colours_are_those_of_the_old_app() {
        let (light, dark) = pair(ColorScheme::Default);
        assert!(close(light.colors.background, 0xffffff) && close(light.colors.primary, 0x18181b));
        assert!(close(dark.colors.background, 0x09090b) && close(dark.colors.primary, 0xe4e4e7));
        let (light, dark) = pair(ColorScheme::Rose);
        assert!(
            close(light.colors.primary, 0xec003f),
            "{:?}",
            light.colors.primary
        );
        assert!(
            close(dark.colors.primary, 0xff2056),
            "{:?}",
            dark.colors.primary
        );
    }

    #[test]
    fn corners_follow_our_scale() {
        let radius = pair(ColorScheme::Default).0.radius;
        let near = |a: gpui_kit::Pixels, b: f32| (f32::from(a) - b).abs() < 0.01;
        assert!(
            near(radius.sm, 6.4)
                && near(radius.md, 8.4)
                && near(radius.lg, 10.4)
                && near(radius.xl, 14.4)
        );
        assert!(radius.lg > px(0.));
    }

    #[gpui_kit::test]
    fn a_changed_setting_changes_the_theme(cx: &mut TestAppContext) {
        let app = cx.update(|cx| {
            let app =
                AppState::install(FakeBackend::new(Loaded::default()), Environment::test(), cx);
            install(cx);
            app
        });
        let set = |theme, scheme| {
            cx.update(|cx| {
                app.settings.update(cx, |settings, cx| {
                    settings.values.theme = theme;
                    settings.values.color_scheme = scheme;
                    cx.notify();
                })
            });
            cx.run_until_parked();
            cx.update(|cx| (UiTheme::read(cx).mode, UiTheme::read(cx).colors))
        };
        assert_eq!(
            set(Theme::Dark, ColorScheme::Blue),
            (ThemeMode::Dark, pair(ColorScheme::Blue).1.colors)
        );
        assert_eq!(
            set(Theme::Light, ColorScheme::Blue),
            (ThemeMode::Light, pair(ColorScheme::Blue).0.colors)
        );
        assert_eq!(
            set(Theme::Light, ColorScheme::Red),
            (ThemeMode::Light, pair(ColorScheme::Red).0.colors)
        );
        // The test platform's system appearance is light.
        assert_eq!(set(Theme::System, ColorScheme::Red).0, ThemeMode::Light);
    }
}
