//! The few colours the window frame needs, from the default colour scheme. The full themes replace
//! this together with the design system.

use gpui_kit::{Hsla, WindowAppearance, rgb, rgba};
use neodlp_core::settings::Theme;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Palette {
    pub background: Hsla,
    pub foreground: Hsla,
    pub primary: Hsla,
    pub muted: Hsla,
    pub destructive: Hsla,
    pub border: Hsla,
}

impl Palette {
    pub fn new(theme: Theme, system: WindowAppearance) -> Self {
        let dark = match theme {
            Theme::Dark => true,
            Theme::Light => false,
            Theme::System => matches!(
                system,
                WindowAppearance::Dark | WindowAppearance::VibrantDark
            ),
        };
        if dark { Self::dark() } else { Self::light() }
    }

    fn light() -> Self {
        Self {
            background: rgb(0xffffff).into(),
            foreground: rgb(0x09090b).into(),
            primary: rgb(0x18181b).into(),
            muted: rgb(0xf4f4f5).into(),
            destructive: rgb(0xe7000b).into(),
            border: rgb(0xe4e4e7).into(),
        }
    }

    fn dark() -> Self {
        Self {
            background: rgb(0x09090b).into(),
            foreground: rgb(0xfafafa).into(),
            primary: rgb(0xe4e4e7).into(),
            muted: rgb(0x27272a).into(),
            destructive: rgb(0xff6467).into(),
            border: rgba(0xffffff1a).into(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_system_decides_only_when_asked() {
        let of = |theme, system| Palette::new(theme, system);
        assert_eq!(of(Theme::System, WindowAppearance::Dark), Palette::dark());
        assert_eq!(of(Theme::System, WindowAppearance::Light), Palette::light());
        assert_eq!(of(Theme::Light, WindowAppearance::Dark), Palette::light());
        assert_eq!(of(Theme::Dark, WindowAppearance::Light), Palette::dark());
    }
}
