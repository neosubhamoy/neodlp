use super::field::{Access, FormField, Submitted, form_field, form_row};
use super::potoken::change_label;
use super::rows::{section, settings, watch};
use super::state::change_extension_port;
use crate::state::AppState;
use crate::ui::button::Button;
use crate::ui::theme::UiTheme;
use gpui_kit::prelude::*;
use gpui_kit::{App, Context, Entity, Subscription, Window};
use neodlp_core::logic::validate::WEBSOCKET_PORT;

/// Of the server the browser extension connects to.
pub struct Port {
    port: Entity<FormField>,
    _subscriptions: Vec<Subscription>,
}

/// The server knows better than the settings, which only follow it.
fn current(cx: &App) -> u16 {
    let server = &AppState::get(cx).tools.read(cx).extension_server;
    let saved = settings(cx).websocket_port;
    server.as_ref().map_or(saved, |status| status.port)
}

impl Port {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let port = cx.new(|cx| {
            FormField::new(
                "extension-port",
                "Websocket Port",
                "Enter websocket port",
                |cx| current(cx).to_string(),
                |text| WEBSOCKET_PORT.check(text).err(),
                window,
                cx,
            )
            .number()
        });
        let mut subscriptions = watch(cx);
        subscriptions.extend([
            cx.observe(&port, |_, _, cx| cx.notify()),
            cx.subscribe(&port, |this, _, _: &Submitted, cx| this.save(cx)),
        ]);
        Self {
            port,
            _subscriptions: subscriptions,
        }
    }

    /// The new port, if it can be changed now.
    fn new_port(&self, cx: &App) -> Option<u16> {
        let view = AppState::get(cx).settings_view;
        let view = view.read(cx);
        let busy = view.changing_extension_port || view.server_action.is_some();
        let field = self.port.read(cx);
        let port = WEBSOCKET_PORT.check(&field.text(cx)).ok()?;
        (!busy && field.can_save(cx)).then_some(port as u16)
    }

    fn save(&self, cx: &mut Context<Self>) {
        if let Some(port) = self.new_port(cx) {
            change_extension_port(port, cx);
        }
    }
}

impl Render for Port {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let view = AppState::get(cx).settings_view;
        let changing = view.read(cx).changing_extension_port;
        let theme = UiTheme::read(cx).clone();
        let change = Button::new("change-extension-port")
            .disabled(self.new_port(cx).is_none())
            .map(|button| change_label(button, changing, &theme))
            .on_click(cx.listener(|this, _, _, cx| this.save(cx)));
        let access = Access {
            disabled: changing,
            ..Default::default()
        };
        section(
            "Websocket Port",
            "Change extension websocket server port",
            cx,
        )
        .child(form_row(
            [form_field(
                &self.port,
                Some(format!(
                    "(Current: {}) (Default: 53511, Range: 50000-60000)",
                    current(cx)
                )),
                self.port.read(cx).error(cx),
                access,
                cx,
            )],
            change,
            cx,
        ))
    }
}
