use super::field::{Access, FormField, Submitted, form_field, form_row};
use super::rows::{panel, section, settings, subtitle, switch_row, watch};
use crate::settings::{save_and_tell, save_then, sync_pot};
use crate::state::AppState;
use crate::ui::button::{Button, ButtonSize, ButtonVariant};
use crate::ui::input::{InputEvent, Textarea, TextareaState};
use crate::ui::theme::{UiTheme, primitives::text};
use crate::widgets::notice::notice;
use gpui_icons::LucideIcon;
use gpui_kit::prelude::*;
use gpui_kit::{App, Context, Div, Entity, SharedString, Subscription, Window, div};
use neodlp_core::downloader::model::DownloadConfig;
use neodlp_core::settings::CustomCommand;

pub struct Commands {
    args: Entity<TextareaState>,
    label: Entity<FormField>,
    resets: usize,
    _subscriptions: Vec<Subscription>,
}

impl Commands {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let app = AppState::get(cx);
        let args = cx.new(|cx| TextareaState::new(window, cx));
        let label = cx.new(|cx| {
            FormField::new(
                "command-label",
                "Label",
                "Enter template label",
                |_| String::new(),
                |_| None,
                window,
                cx,
            )
        });
        let mut subscriptions = watch(cx);
        subscriptions.extend([
            cx.subscribe(&args, |_, _, _: &InputEvent, cx| cx.notify()),
            cx.observe(&label, |_, _, cx| cx.notify()),
            cx.subscribe_in(&label, window, |this, _, _: &Submitted, window, cx| {
                this.add(window, cx)
            }),
            cx.observe_in(&app.settings, window, |this, settings, window, cx| {
                let resets = settings.read(cx).resets();
                if this.resets != resets {
                    this.resets = resets;
                    this.clear(window, cx);
                }
            }),
        ]);
        Self {
            args,
            label,
            resets: app.settings.read(cx).resets(),
            _subscriptions: subscriptions,
        }
    }

    fn clear(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.args
            .update(cx, |args, cx| args.set_value("", window, cx));
        self.label
            .update(cx, |label, cx| label.set_text(String::new(), window, cx));
        cx.notify();
    }

    /// The command that was typed, if it is complete.
    fn typed(&self, cx: &App) -> Option<(String, String)> {
        let label = self.label.read(cx).text(cx);
        let args = self.args.read(cx).value().to_string();
        let complete = !label.is_empty() && !args.is_empty();
        (complete && settings(cx).downloads.use_custom_commands).then_some((label, args))
    }

    fn add(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some((label, args)) = self.typed(cx) {
            // Made once, as saving applies the change again.
            let command = CustomCommand::new(&label, &args);
            save_and_tell(
                move |s| s.downloads.custom_commands.push(command.clone()),
                "Custom Command added",
                format!("Custom Command \"{label}\" added."),
                cx,
            );
            self.clear(window, cx);
        }
    }
}

fn configure(change: impl FnOnce(&mut DownloadConfig), cx: &mut App) {
    let downloader = AppState::get(cx).downloader;
    downloader.update(cx, |downloader, cx| {
        downloader.select(|selection| change(&mut selection.config), cx)
    });
}

fn remove(command: &CustomCommand, cx: &mut App) {
    let id = command.id.clone();
    configure(|config| config.custom_command = None, cx);
    save_and_tell(
        move |s| s.downloads.custom_commands.retain(|c| c.id != id),
        "Custom Command removed",
        format!("Custom Command \"{}\" removed.", command.label),
        cx,
    );
}

/// The text area's own placeholder would stay on one line.
fn args_hint(enabled: bool, theme: &UiTheme) -> Div {
    let color = theme.colors.muted_foreground;
    text::sm(div(), theme)
        .absolute()
        .inset_0()
        .px(theme.space(2.75))
        .py(theme.space(2.25))
        .text_color(if enabled { color } else { color.opacity(0.5) })
        .child(
            "Enter yt-dlp command line arguments (no need to start with 'yt-dlp', already passed \
             args: url, output paths, selected formats, selected subtitles, playlist items etc.)",
        )
}

fn command_card(command: CustomCommand, enabled: bool, cx: &App) -> Div {
    let theme = UiTheme::read(cx);
    div()
        .flex()
        .justify_between()
        .gap(theme.space(2.))
        .p(theme.space(2.))
        .rounded(theme.radius.md)
        .border_1()
        .border_color(theme.colors.border)
        .child(
            div()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(theme.space(1.))
                .child(command.label.clone())
                .child(
                    text::xs(div(), theme)
                        .font_family(theme.fonts.mono.clone())
                        .text_color(theme.colors.muted_foreground)
                        .child(command.args.clone()),
                ),
        )
        .child(
            Button::new(SharedString::from(format!("remove-{}", command.id)))
                .flex_none()
                .variant(ButtonVariant::Destructive)
                .size(ButtonSize::Icon)
                .icon(LucideIcon::Trash)
                .aria_label(format!("Remove {}", command.label))
                .disabled(!enabled)
                .on_click(move |_, _, cx| remove(&command, cx)),
        )
}

impl Render for Commands {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let downloads = settings(cx).downloads.clone();
        let on = downloads.use_custom_commands;
        let toggle = |on, cx: &mut App| {
            configure(|config| *config = DownloadConfig::default(), cx);
            let sync = |saved, cx: &mut App| {
                // They replace PO tokens.
                if saved {
                    sync_pot(cx).detach();
                }
            };
            save_then(move |s| s.downloads.use_custom_commands = on, sync, cx)
        };
        let add = Button::new("add-command")
            .label("Add")
            .disabled(self.typed(cx).is_none())
            .on_click(cx.listener(|this, _, window, cx| this.add(window, cx)));
        let theme = UiTheme::read(cx);
        let access = Access {
            disabled: !on,
            ..Default::default()
        };
        let templates = if downloads.custom_commands.is_empty() {
            text::sm(div(), theme)
                .text_color(theme.colors.muted_foreground)
                .child("NO CUSTOM COMMAND TEMPLATE ADDED YET!")
        } else {
            let cards = downloads.custom_commands.into_iter();
            div()
                .flex()
                .flex_col()
                .gap(theme.space(3.))
                .children(cards.map(|command| command_card(command, on, cx)))
        };
        panel(
            [section(
                "Custom Commands",
                "Run custom yt-dlp commands for your downloads",
                cx,
            )
            .child(
                notice(
                    "commands-warning",
                    LucideIcon::TriangleAlert,
                    "Most Settings will be Disabled!",
                    "This feature is intended for advanced users only. Turning it on will disable \
                     most other settings in the app. Make sure you know what you are doing before \
                     using this feature, otherwise things could break easily.",
                    cx,
                )
                .mb(theme.space(3.)),
            )
            .child(
                switch_row(
                    "use-custom-commands",
                    "Use Custom Commands",
                    on,
                    false,
                    toggle,
                    cx,
                )
                .mb(theme.space(4.)),
            )
            .child(
                div()
                    .relative()
                    .mb(theme.space(3.))
                    .child(
                        Textarea::new(&self.args)
                            .aria_label("Arguments")
                            .disabled(!on)
                            .h(theme.space(26.)),
                    )
                    .when(self.args.read(cx).value().is_empty(), |field| {
                        field.child(args_hint(on, theme))
                    }),
            )
            .child(form_row(
                [form_field(&self.label, None, None, access, cx)],
                add,
                cx,
            ))
            .child(
                subtitle("Custom Command Templates", cx)
                    .mt(theme.space(4.))
                    .mb(theme.space(3.)),
            )
            .child(templates)],
            cx,
        )
    }
}
