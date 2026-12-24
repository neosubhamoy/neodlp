//! gpuicn's theme with our versions of the shared styles. gpuicn draws shadcn's compact "Nova"
//! style; the app looks like "Vega", which has medium corners and small shadows on its controls.

pub use gpuicn::theme::*;

pub mod primitives {
    pub use gpuicn::theme::primitives::*;

    /// The barely visible shadow under controls. Only in light mode: GPUI paints a shadow under the
    /// whole element, so it would show through the translucent fill of dark mode.
    pub fn control_shadow<T: gpui_kit::Styled>(element: T, theme: &super::UiTheme) -> T {
        use gpui_kit::{BoxShadow, black, px};
        if theme.mode == super::ThemeMode::Dark {
            return element;
        }
        let shadow = BoxShadow::new(px(0.), px(1.), black().opacity(0.05)).blur_radius(px(2.));
        element.shadow(vec![shadow])
    }

    /// The fill of controls. Opaque in light mode, to hide the shadow under it.
    pub fn control_fill(theme: &super::UiTheme) -> gpui_kit::Rgba {
        match theme.mode {
            super::ThemeMode::Dark => theme.control().background,
            super::ThemeMode::Light => theme.colors.background,
        }
    }

    pub mod control {
        use super::super::UiTheme;
        use super::{control_fill, control_shadow};
        use gpui_kit::{FontWeight, ParentElement, Styled};
        pub use gpuicn::theme::primitives::control::*;

        pub fn frame<T: Styled>(element: T, theme: &UiTheme, invalid: bool) -> T {
            let element = gpuicn::theme::primitives::control::frame(element, theme, invalid);
            control_shadow(element, theme)
                .rounded(theme.radius.md)
                .bg(control_fill(theme))
        }

        pub fn checkbox_box<T: Styled + ParentElement>(
            element: T,
            theme: &UiTheme,
            checked: bool,
            indeterminate: bool,
        ) -> T {
            use gpuicn::theme::primitives::control;
            let element = control::checkbox_box(element, theme, checked, indeterminate);
            unchecked_fill(element, theme, checked || indeterminate)
        }

        pub fn radio_dot<T: Styled + ParentElement>(
            element: T,
            theme: &UiTheme,
            checked: bool,
        ) -> T {
            let element = gpuicn::theme::primitives::control::radio_dot(element, theme, checked);
            unchecked_fill(element, theme, checked)
        }

        fn unchecked_fill<T: Styled>(mut element: T, theme: &UiTheme, checked: bool) -> T {
            if !checked {
                element = element.bg(control_fill(theme));
            }
            control_shadow(element, theme)
        }

        pub fn toggle<T: Styled>(
            element: T,
            theme: &UiTheme,
            pressed: bool,
            disabled: bool,
            outline: bool,
        ) -> T {
            use gpuicn::theme::primitives::control;
            let element = control::toggle(element, theme, pressed, disabled, outline)
                .font_weight(FontWeight::MEDIUM);
            if !outline {
                return element;
            }
            let fill = if pressed {
                theme.control().pressed
            } else {
                theme.colors.background
            };
            // Unlike other controls, an outlined toggle has no fill of its own in dark mode.
            if theme.mode == super::super::ThemeMode::Light {
                control_shadow(element.bg(fill), theme)
            } else {
                element
            }
        }
    }

    pub mod focus {
        use super::super::{UiTheme, apply_style};
        use gpui_kit::{StyleRefinement, Styled};
        pub use gpuicn::theme::primitives::focus::*;

        /// The same ring as around buttons; gpuicn gives fields a thinner one.
        pub fn field_shown<T: Styled>(
            element: T,
            theme: &UiTheme,
            focused: bool,
            invalid: bool,
        ) -> T {
            if !focused {
                return element;
            }
            let ring = ring_for(StyleRefinement::default(), theme, invalid);
            // The ring is painted under the whole field, so the fill has to hide it.
            let fill = theme.opaque(theme.control().background);
            apply_style(element, &ring.bg(fill))
        }
    }

    pub mod surface {
        use super::super::UiTheme;
        use gpui_kit::{BoxShadow, Styled, black, px};
        pub use gpuicn::theme::primitives::surface::*;

        pub fn popover<T: Styled>(element: T, theme: &UiTheme) -> T {
            gpuicn::theme::primitives::surface::popover(element, theme).rounded(theme.radius.md)
        }

        /// The look of `sonner`, which shows the web version's toasts.
        pub fn toast<T: Styled>(element: T, theme: &UiTheme) -> T {
            let shadow = BoxShadow::new(px(0.), px(4.), black().opacity(0.1)).blur_radius(px(12.));
            gpuicn::theme::primitives::surface::toast(element, theme)
                .rounded(theme.radius.lg)
                .shadow(vec![shadow])
        }

        /// Dark on light and light on dark.
        pub fn tooltip<T: Styled>(element: T, theme: &UiTheme) -> T {
            gpuicn::theme::primitives::surface::tooltip(element, theme)
                .border_color(theme.colors.foreground)
                .bg(theme.colors.foreground)
                .text_color(theme.colors.background)
                .shadow(Vec::new())
        }
    }
}
