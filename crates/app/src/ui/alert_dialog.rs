//! confirmation dialog using Kit's non-dismissible alert host.
use super::{
    button::ButtonVariant,
    dialog::{
        DialogControl, DialogControlAction, DialogHandle, dialog_backdrop, modal_focus,
        modal_viewport,
    },
    theme::{UiTheme, primitives::dismiss},
};
pub use gpui_kit::base::AlertDialog;
use gpui_kit::{
    App, ElementId, InteractiveElement as _, IntoElement, ParentElement as _, Styled, Window, div,
};

/// Like [`alert_dialog`], but builds the popup only while the dialog is open.
pub fn alert_dialog_with<E: IntoElement>(
    id: impl Into<ElementId>,
    handle: &DialogHandle,
    build: impl FnOnce(&mut Window, &mut App) -> E,
    window: &mut Window,
    cx: &mut App,
) -> AlertDialog {
    let popup = super::dialog::lazy_popup(handle, build, window, cx);
    alert_dialog(id, handle, popup, window, cx)
}

/// Keep this host mounted while closed; validate the action in `.on_ok(...)`.
///
/// The caller builds `popup` on every frame, open or closed; use
/// [`alert_dialog_with`] to build it only while the dialog is open.
pub fn alert_dialog(
    id: impl Into<ElementId>,
    handle: &DialogHandle,
    popup: impl IntoElement,
    window: &mut Window,
    cx: &mut App,
) -> AlertDialog {
    let id = id.into();
    let focus = modal_focus::prepare(id.clone(), handle.is_open(), window, cx);
    let scope = modal_focus::ModalFocus::new(id.clone());
    // Escape cancels, as in shadcn's alert dialog; only a press outside is
    // ignored. Kit's own Escape binding is off so an app's Escape shortcut
    // cannot take it first, as in `dialog`.
    let popup = dismiss::on_escape(scope.trap(div(), true), |window, cx| {
        window.dispatch_action(Box::new(gpui_kit::base::actions::Cancel), cx);
        true
    })
    .id(id.clone())
    .track_focus(&focus)
    .w_full()
    .max_w(UiTheme::read(cx).space(128.))
    .child(scope.boundary(false))
    .child(scope.boundary(true))
    .child(modal_viewport((id, "viewport"), popup, window, cx));
    AlertDialog::new(cx)
        .handle(handle.clone())
        .close_on_escape(false)
        .backdrop(dialog_backdrop(cx))
        .popup(
            div()
                .absolute()
                .inset_0()
                .flex()
                .items_center()
                .justify_center()
                .p(UiTheme::read(cx).space(4.))
                .child(popup),
        )
}
/// Explicit confirm button; the host's callback may veto dismissal.
pub fn alert_dialog_action(id: impl Into<ElementId>) -> DialogControl {
    DialogControl::new(
        id,
        DialogControlAction::Confirm,
        "gpuicn-alert-dialog-action-anchor",
    )
}
/// Cancel button with keyboard and focus behavior from Kit.
pub fn alert_dialog_cancel(id: impl Into<ElementId>) -> DialogControl {
    DialogControl::new(
        id,
        DialogControlAction::Cancel,
        "gpuicn-alert-dialog-cancel-anchor",
    )
    .variant(ButtonVariant::Outline)
}
