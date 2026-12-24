//! A picture from the web: a skeleton while it loads, a symbol if it doesn't.

use crate::images::{ImageSize, Picture};
use crate::state::AppState;
use crate::ui::skeleton::Skeleton;
use crate::ui::theme::{UiTheme, apply_style};
use gpui_icons::{LucideIcon, lucide};
use gpui_kit::prelude::*;
use gpui_kit::{
    App, ElementId, ObjectFit, Pixels, SharedString, StyleRefinement, TestSupportExt as _, Window,
    div, img, px,
};

/// Fills the width it gets and keeps the shape of a video. A picture of another shape is shown
/// whole.
#[derive(IntoElement)]
pub struct Thumbnail {
    id: ElementId,
    url: SharedString,
    size: ImageSize,
    radius: Option<Pixels>,
    fit: ObjectFit,
    style: StyleRefinement,
}

impl Thumbnail {
    pub fn new(
        id: impl Into<ElementId>,
        url: Option<impl Into<SharedString>>,
        size: ImageSize,
    ) -> Self {
        Self {
            id: id.into(),
            url: url.map(Into::into).unwrap_or_default(),
            size,
            radius: None,
            fit: ObjectFit::Contain,
            style: StyleRefinement::default(),
        }
    }

    /// How round the corners are, instead of a little.
    pub fn radius(mut self, radius: Pixels) -> Self {
        self.radius = Some(radius);
        self
    }

    /// Fills the frame, even if that cuts something off.
    pub fn cover(mut self) -> Self {
        self.fit = ObjectFit::Cover;
        self
    }
}

impl Styled for Thumbnail {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

impl RenderOnce for Thumbnail {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = UiTheme::read(cx).clone();
        let images = AppState::get(cx).images;
        let picture = images.update(cx, |images, cx| images.get(&self.url, self.size, cx));
        let outer = self.radius.unwrap_or(theme.space(1.));
        let radius = outer - px(1.);
        let part = |name: &'static str| ElementId::from((self.id.clone(), name));
        let content = match picture {
            Picture::Loading => Skeleton::new(part("loading"))
                .absolute()
                .size_full()
                .rounded(radius)
                .into_any_element(),
            Picture::Ready(image) => img(image)
                // Its own shape would push it out of the frame otherwise.
                .absolute()
                .size_full()
                .rounded(radius)
                .object_fit(self.fit)
                .id(part("picture"))
                .test_support()
                .into_any_element(),
            Picture::Failed => div()
                .id(part("failed"))
                .test_support()
                .absolute()
                .size_full()
                .rounded(radius)
                .flex()
                .items_center()
                .justify_center()
                .bg(theme.colors.muted)
                .child(
                    lucide(LucideIcon::Image)
                        .size(theme.space(6.))
                        .text_color(theme.colors.foreground),
                )
                .into_any_element(),
        };
        let root = div()
            .id(self.id)
            .test_support()
            .relative()
            .w_full()
            .aspect_ratio(16. / 9.)
            .overflow_hidden()
            .rounded(outer)
            .border_1()
            .border_color(theme.colors.border)
            .child(content);
        apply_style(root, &self.style)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backend::Loaded;
    use crate::state::Environment;
    use crate::testing::FakeBackend;
    use futures::channel::oneshot;
    use gpui_kit::test::TestWindowExt as _;
    use gpui_kit::{Context, TestAppContext, VisualTestContext};
    use std::rc::Rc;

    struct Host;

    impl Render for Host {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div()
                .w(px(160.))
                .child(Thumbnail::new("it", Some("a"), ImageSize::Small))
        }
    }

    fn shown(cx: &mut VisualTestContext) -> &'static str {
        cx.update(|window, _| {
            ["picture", "failed"]
                .into_iter()
                .find(|part| {
                    let id = ElementId::from((ElementId::from("it"), *part));
                    window.try_find(id).is_some()
                })
                .unwrap_or("loading")
        })
    }

    fn open(backend: Rc<FakeBackend>, cx: &mut TestAppContext) -> &mut VisualTestContext {
        cx.update(|cx| {
            crate::theme::init(cx);
            AppState::install(backend, Environment::test(), cx);
        });
        let (_, cx) = cx.add_window_view(|_, _| Host);
        cx.update(|window, cx| window.render_frame(cx));
        cx
    }

    #[gpui_kit::test]
    fn the_picture_replaces_the_skeleton(cx: &mut TestAppContext) {
        let backend = FakeBackend::new(Loaded::default());
        *backend.thumbnail.borrow_mut() = Ok(image::RgbaImage::new(9, 16));
        let (release, hold) = oneshot::channel();
        *backend.hold_thumbnail.borrow_mut() = Some(hold);
        let cx = open(backend, cx);
        assert_eq!(shown(cx), "loading");
        // Nothing else asks for a new frame.
        release.send(()).unwrap();
        cx.run_until_parked();
        assert_eq!(shown(cx), "picture");
        cx.update(|window, _| {
            let frame = window.find("it").bounds();
            assert_eq!(frame.size.height, px(90.));
            let picture = window.find(ElementId::from((ElementId::from("it"), "picture")));
            assert!(picture.bounds().size.height <= frame.size.height);
        });
    }

    #[gpui_kit::test]
    fn a_missing_picture_leaves_a_symbol(cx: &mut TestAppContext) {
        let backend = FakeBackend::new(Loaded::default());
        *backend.thumbnail.borrow_mut() = Err("404".into());
        let cx = open(backend, cx);
        cx.run_until_parked();
        assert_eq!(shown(cx), "failed");
    }
}
