use super::field::{Access, FormField, Submitted, form_field, form_row};
use super::rows::{Tone, panel, section, server_line, settings, switch, switch_row, watch};
use super::state::change_pot_port;
use crate::settings::{save_then, sync_pot};
use crate::state::AppState;
use crate::ui::button::Button;
use crate::ui::spinner::Spinner;
use crate::ui::theme::UiTheme;
use gpui_kit::prelude::*;
use gpui_kit::{App, Context, Entity, Subscription, Window};
use neodlp_core::logic::validate::POT_SERVER_PORT;

pub struct Potoken {
    port: Entity<FormField>,
    _subscriptions: Vec<Subscription>,
}

impl Potoken {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let port = cx.new(|cx| {
            FormField::new(
                "pot-port",
                "POT Server Port",
                "Enter port number",
                |cx| settings(cx).downloads.pot_server_port.to_string(),
                |text| POT_SERVER_PORT.check(text).err(),
                window,
                cx,
            )
            .number()
        });
        let mut subscriptions = watch(cx);
        subscriptions.extend([
            cx.observe(&port, |_, _, cx| cx.notify()),
            cx.subscribe(&port, |this, _, _: &Submitted, cx| this.save_port(cx)),
        ]);
        Self {
            port,
            _subscriptions: subscriptions,
        }
    }

    /// The new port, if it can be changed now.
    fn new_port(&self, cx: &App) -> Option<u16> {
        let field = self.port.read(cx);
        let downloads = &settings(cx).downloads;
        let allowed = downloads.use_potoken && !downloads.use_custom_commands && !is_busy(cx);
        let port = POT_SERVER_PORT.check(&field.text(cx)).ok()?;
        (allowed && field.can_save(cx)).then_some(port as u16)
    }

    fn save_port(&self, cx: &mut Context<Self>) {
        if let Some(port) = self.new_port(cx) {
            change_pot_port(port, cx);
        }
    }
}

fn is_busy(cx: &App) -> bool {
    let app = AppState::get(cx);
    app.tools.read(cx).pot.starting || app.settings_view.read(cx).changing_pot_port
}

fn server_state(cx: &App) -> impl IntoElement {
    let pot = &AppState::get(cx).tools.read(cx).pot;
    let (state, tone) = if pot.starting {
        ("Starting", Tone::Busy)
    } else if pot.running {
        ("Running", Tone::Good)
    } else {
        ("Not Running", Tone::Bad)
    };
    let port = pot.running.then(|| settings(cx).downloads.pot_server_port);
    server_line(
        "pot-server-state",
        "NeoDLP POT Server",
        state,
        tone,
        port,
        cx,
    )
}

impl Render for Potoken {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let downloads = settings(cx).downloads.clone();
        let off = downloads.use_custom_commands;
        let busy = is_busy(cx);
        let changing = AppState::get(cx).settings_view.read(cx).changing_pot_port;
        let theme = UiTheme::read(cx).clone();
        let change = Button::new("change-pot-port")
            .disabled(self.new_port(cx).is_none())
            .map(|button| change_label(button, changing, &theme))
            .on_click(cx.listener(|this, _, _, cx| this.save_port(cx)));
        let access = Access {
            disabled: !downloads.use_potoken || busy,
            read_only: off,
        };
        let toggle = |on, cx: &mut App| {
            let sync = |saved, cx: &mut App| {
                if saved {
                    sync_pot(cx).detach();
                }
            };
            save_then(move |s| s.downloads.use_potoken = on, sync, cx)
        };
        panel(
            [
                section(
                    "PO Token",
                    "Generate proof-of-origin token for youtube to make seem your traffic more \
                     legitimate (bypasses some bot-protection checks, sometimes requires cookies)",
                    cx,
                )
                .child(
                    switch_row(
                        "use-potoken",
                        "Use PO Token",
                        downloads.use_potoken,
                        off || busy,
                        toggle,
                        cx,
                    )
                    .mb(theme.space(2.)),
                )
                .child(server_state(cx)),
                section(
                    "Disable Innertube",
                    "Disable the usage of innertube api for potoken generation (falls back to \
                     legacy mode, use only if normal potoken is not working)",
                    cx,
                )
                .child(switch(
                    "disable-innertube",
                    "Disable Innertube",
                    downloads.disable_innertube,
                    off || !downloads.use_potoken,
                    |s, on| s.downloads.disable_innertube = on,
                    cx,
                )),
                section(
                    "POT Server Port",
                    "Change neodlp proof-of-origin token server port",
                    cx,
                )
                .child(form_row(
                    [form_field(
                        &self.port,
                        Some(format!(
                            "(Current: {}) (Default: 4416, Range: 4000-5000)",
                            downloads.pot_server_port
                        )),
                        self.port.read(cx).error(cx),
                        access,
                        cx,
                    )],
                    change,
                    cx,
                )),
            ],
            cx,
        )
    }
}

/// The text of a button that changes a port.
pub fn change_label(button: Button, changing: bool, theme: &UiTheme) -> Button {
    if changing {
        let spinner = Spinner::new("changing").color(theme.colors.primary_foreground);
        button
            .aria_label("Changing")
            .child(spinner)
            .child("Changing")
    } else {
        button.label("Change")
    }
}
