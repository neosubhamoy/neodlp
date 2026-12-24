//! Styled controlled Toggle using GPUI Kit.

use std::rc::Rc;

use gpui_kit::base::Toggle as BaseToggle;
use gpui_kit::{
    AnyElement, App, ElementId, InteractiveElement as _, IntoElement, ParentElement, RenderOnce,
    Rgba, SharedString, Styled, Window, prelude::FluentBuilder as _,
};

use super::theme::{
    UiTheme,
    locale::DirectionalStyled as _,
    primitives::{control, focus},
};

type ChangeHandler = Rc<dyn Fn(&bool, &mut Window, &mut App) + 'static>;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
/// toggle surface styles.
pub enum ToggleVariant {
    #[default]
    /// The default presentation.
    Default,
    /// Draw a border around the toggle.
    Outline,
    /// A toggle on the sidebar: it hovers and presses in the sidebar's own
    /// colors, so it reads on a sidebar darker or lighter than the page.
    Sidebar,
}
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
/// toggle dimensions.
pub enum ToggleSize {
    /// Compact dimensions.
    Sm,
    #[default]
    /// The default presentation.
    Default,
    /// Large dimensions.
    Lg,
}

#[derive(IntoElement)]
/// A controlled button that represents a pressed state.
pub struct Toggle {
    style: gpui_kit::StyleRefinement,
    id: ElementId,
    pressed: bool,
    disabled: bool,
    aria_label: Option<SharedString>,
    variant: ToggleVariant,
    size: ToggleSize,
    children: Vec<AnyElement>,
    on_change: Option<ChangeHandler>,
}

impl Toggle {
    /// Creates a `Toggle` with a stable caller-owned ID.
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            style: gpui_kit::StyleRefinement::default(),
            id: id.into(),
            pressed: false,
            disabled: false,
            aria_label: None,
            variant: ToggleVariant::Default,
            size: ToggleSize::Default,
            children: Vec::new(),
            on_change: None,
        }
    }
    /// Sets the caller-owned pressed state.
    pub fn pressed(mut self, pressed: bool) -> Self {
        self.pressed = pressed;
        self
    }
    /// Disables interaction and applies the disabled appearance.
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }
    /// Sets the accessible name of the control.
    pub fn aria_label(mut self, label: impl Into<SharedString>) -> Self {
        self.aria_label = Some(label.into());
        self
    }
    /// Selects the surface style.
    pub fn variant(mut self, variant: ToggleVariant) -> Self {
        self.variant = variant;
        self
    }
    /// Selects the control dimensions.
    pub fn size(mut self, size: ToggleSize) -> Self {
        self.size = size;
        self
    }
    /// Reports a requested value change; retain the next value in the owning view.
    pub fn on_change(mut self, handler: impl Fn(&bool, &mut Window, &mut App) + 'static) -> Self {
        self.on_change = Some(Rc::new(handler));
        self
    }
}

impl ParentElement for Toggle {
    fn extend(&mut self, children: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(children);
    }
}

/// The fill a toggle takes under the pointer, or `None` when hovering it
/// changes nothing. A pressed sidebar toggle is already in its hover fill, so
/// it keeps its fill and an app's own pressed colors stay put too, as on a
/// selected `SidebarItem`.
fn hover_fill(
    variant: ToggleVariant,
    pressed: bool,
    disabled: bool,
    theme: &UiTheme,
) -> Option<Rgba> {
    if disabled || pressed && variant == ToggleVariant::Sidebar {
        None
    } else if variant == ToggleVariant::Sidebar {
        Some(theme.colors.sidebar_accent)
    } else {
        Some(theme.control().hover)
    }
}

impl RenderOnce for Toggle {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = UiTheme::read(cx).clone();
        let spacing = theme.spacing.unit;
        let variant = self.variant;
        let (height, radius) = match self.size {
            ToggleSize::Sm => (32., theme.radius.md),
            ToggleSize::Default => (36., theme.radius.md),
            ToggleSize::Lg => (40., theme.radius.md),
        };
        let pressed = self.pressed;
        let disabled = self.disabled;
        let base = BaseToggle::new(self.id).pressed(pressed).disabled(disabled);
        let base = base
            .flex_row_in(UiTheme::read(cx).direction)
            .items_center()
            .justify_center()
            .gap(spacing * 1_f32)
            .min_w(spacing * (height / 4.))
            .h(spacing * (height / 4.))
            .px(spacing * 2.5_f32)
            .rounded(radius)
            .map(|base| {
                control::toggle(
                    base,
                    &theme,
                    pressed,
                    disabled,
                    variant == ToggleVariant::Outline,
                )
            })
            .focus_visible({
                let theme = theme.clone();
                move |style| focus::ring(style, &theme)
            })
            .when(variant == ToggleVariant::Sidebar, |base| {
                let colors = theme.colors;
                base.text_color(colors.sidebar_foreground).bg(if pressed {
                    colors.sidebar_accent
                } else {
                    colors.sidebar.opacity(0.)
                })
            })
            .when_some(
                hover_fill(variant, pressed, disabled, &theme),
                |base, fill| base.hover(move |style| style.bg(fill)),
            );
        let mut toggle = super::theme::apply_style(base, &self.style).children(self.children);
        if let Some(label) = self.aria_label {
            toggle = toggle.accessibility_label(label);
        }
        if let Some(handler) = self.on_change {
            toggle = toggle.on_change(move |pressed, _, window, cx| handler(&pressed, window, cx));
        }
        toggle
    }
}

impl gpui_kit::Styled for Toggle {
    fn style(&mut self) -> &mut gpui_kit::StyleRefinement {
        &mut self.style
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pressed_sidebar_toggle_keeps_its_fill_under_the_pointer() {
        let theme = UiTheme::default();
        let sidebar = ToggleVariant::Sidebar;
        assert_eq!(hover_fill(sidebar, true, false, &theme), None);
        assert_eq!(
            hover_fill(sidebar, false, false, &theme),
            Some(theme.colors.sidebar_accent)
        );
        // The other variants hover pressed or not, and no disabled toggle does.
        for variant in [ToggleVariant::Default, ToggleVariant::Outline] {
            for pressed in [false, true] {
                assert_eq!(
                    hover_fill(variant, pressed, false, &theme),
                    Some(theme.control().hover)
                );
            }
        }
        for variant in [ToggleVariant::Default, ToggleVariant::Outline, sidebar] {
            assert_eq!(hover_fill(variant, false, true, &theme), None);
        }
    }
}
