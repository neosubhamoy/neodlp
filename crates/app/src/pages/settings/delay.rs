use super::field::{Access, FormField, Submitted, form_field, form_row};
use super::rows::{
    choices, panel, section, setting_row, settings, status, subtitle, switch, watch,
};
use crate::settings::save_and_tell;
use crate::ui::button::Button;
use crate::ui::theme::UiTheme;
use gpui_kit::prelude::*;
use gpui_kit::{App, Context, Entity, Subscription, Window};
use neodlp_core::logic::validate::{
    MAX_SLEEP_INTERVAL, MIN_SLEEP_INTERVAL, REQUEST_SLEEP_INTERVAL, sleep_intervals,
};
use neodlp_core::settings::DownloadSettings;

pub struct Delay {
    min: Entity<FormField>,
    max: Entity<FormField>,
    request: Entity<FormField>,
    _subscriptions: Vec<Subscription>,
}

impl Delay {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let min = cx.new(|cx| {
            FormField::new(
                "min-sleep-interval",
                "Minimum Sleep Interval",
                "Min sleep",
                |cx| settings(cx).downloads.min_sleep_interval.to_string(),
                |text| MIN_SLEEP_INTERVAL.check(text).err(),
                window,
                cx,
            )
            .number()
        });
        let max = cx.new(|cx| {
            FormField::new(
                "max-sleep-interval",
                "Maximum Sleep Interval",
                "Max sleep",
                |cx| settings(cx).downloads.max_sleep_interval.to_string(),
                |text| MAX_SLEEP_INTERVAL.check(text).err(),
                window,
                cx,
            )
            .number()
        });
        let request = cx.new(|cx| {
            FormField::new(
                "request-sleep-interval",
                "Request Sleep Interval",
                "Request sleep",
                |cx| settings(cx).downloads.request_sleep_interval.to_string(),
                |text| REQUEST_SLEEP_INTERVAL.check(text).err(),
                window,
                cx,
            )
            .number()
        });
        let mut subscriptions = watch(cx);
        for field in [&min, &max] {
            subscriptions.push(cx.observe(field, |_, _, cx| cx.notify()));
            subscriptions
                .push(cx.subscribe(field, |this, _, _: &Submitted, cx| this.save_intervals(cx)));
        }
        subscriptions.extend([
            cx.observe(&request, |_, _, cx| cx.notify()),
            cx.subscribe(&request, |this, _, _: &Submitted, cx| this.save_request(cx)),
        ]);
        Self {
            min,
            max,
            request,
            _subscriptions: subscriptions,
        }
    }

    /// The new intervals, or what is wrong with each of them. Both are `None` if nothing changed.
    fn intervals(&self, cx: &App) -> Result<Option<(u32, u32)>, [Option<String>; 2]> {
        let (min, max) = (self.min.read(cx), self.max.read(cx));
        if !min.is_changed(cx) && !max.is_changed(cx) {
            return Ok(None);
        }
        match sleep_intervals(&min.text(cx), &max.text(cx)) {
            Ok(intervals) => Ok(Some(intervals)),
            Err(errors) => Err([errors.min, errors.max]),
        }
    }

    fn save_intervals(&self, cx: &mut Context<Self>) {
        if let Ok(Some((min, max))) = self.intervals(cx) {
            save_and_tell(
                move |s| {
                    s.downloads.min_sleep_interval = f64::from(min);
                    s.downloads.max_sleep_interval = f64::from(max);
                },
                "Sleep Intervals updated",
                format!(
                    "Minimum Sleep Interval changed to {min} seconds, Maximum Sleep Interval \
                     changed to {max} seconds"
                ),
                cx,
            );
        }
    }

    fn save_request(&self, cx: &mut Context<Self>) {
        let field = self.request.read(cx);
        let interval = REQUEST_SLEEP_INTERVAL.check(&field.text(cx));
        if let (true, Ok(interval)) = (field.can_save(cx), interval) {
            save_and_tell(
                move |s| s.downloads.request_sleep_interval = f64::from(interval),
                "Request Sleep Interval updated",
                format!("Request Sleep Interval changed to {interval} seconds"),
                cx,
            );
        }
    }
}

/// When the delay applies.
fn applies_to(downloads: &DownloadSettings) -> &'static str {
    match (
        downloads.use_delay,
        downloads.use_search_delay,
        downloads.delay_playlist_only,
    ) {
        (true, true, true) => "Playlist Only, Search",
        (true, true, false) => "Downloads, Search",
        (true, false, true) => "Playlist Only",
        (true, false, false) => "Downloads",
        (false, true, _) => "Search",
        (false, false, _) => "Disabled",
    }
}

impl Render for Delay {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let downloads = settings(cx).downloads.clone();
        let off = downloads.use_custom_commands;
        let unused = !downloads.use_delay && !downloads.use_search_delay;
        let custom = downloads.delay_mode == "custom";
        let access = Access {
            disabled: !custom || unused,
            read_only: off,
        };
        let intervals = self.intervals(cx);
        let save_intervals = Button::new("save-sleep-intervals")
            .label("Save")
            .disabled(access.disabled || !matches!(intervals, Ok(Some(_))))
            .on_click(cx.listener(|this, _, _, cx| this.save_intervals(cx)));
        let [min_error, max_error] = intervals.err().unwrap_or_default();
        let request = self.request.read(cx);
        let request_error = request.error(cx);
        let save_request = Button::new("save-request-sleep-interval")
            .label("Save")
            .disabled(access.disabled || !request.can_save(cx))
            .on_click(cx.listener(|this, _, _, cx| this.save_request(cx)));
        let summary = format!(
            "(Configured: {}s - {}s & {}s, Mode: {}, Status: {}) (Default: 10s - 20s & 1s, Range: \
             1s - 3600s)",
            downloads.min_sleep_interval,
            downloads.max_sleep_interval,
            downloads.request_sleep_interval,
            if custom { "Custom" } else { "Auto" },
            applies_to(&downloads)
        );
        let theme = UiTheme::read(cx);
        panel(
            [
                section(
                    "Delay",
                    "Use delay to prevent potential issues with some sites (bypass rate-limit, \
                     temporary ban, etc.)",
                    cx,
                )
                .child(
                    setting_row(
                        "use-delay",
                        "Use Delay in Downloads",
                        downloads.use_delay,
                        off,
                        |s, on| s.downloads.use_delay = on,
                        cx,
                    )
                    .mb(theme.space(3.)),
                )
                .child(
                    setting_row(
                        "use-search-delay",
                        "Use Delay in Search",
                        downloads.use_search_delay,
                        off,
                        |s, on| s.downloads.use_search_delay = on,
                        cx,
                    )
                    .mb(theme.space(4.)),
                )
                .child(choices(
                    "delay-mode",
                    "Delay Mode",
                    &[("auto", "Auto (Default)"), ("custom", "Custom")],
                    &downloads.delay_mode,
                    unused || off,
                    |s, mode| s.downloads.delay_mode = mode,
                    cx,
                ))
                .child(
                    subtitle("Minimum, Maximum Sleep Interval (in Seconds)", cx)
                        .mt(theme.space(5.))
                        .mb(theme.space(3.)),
                )
                .child(form_row(
                    [
                        form_field(&self.min, None, min_error, access, cx),
                        form_field(&self.max, None, max_error, access, cx),
                    ],
                    save_intervals,
                    cx,
                ))
                .child(
                    subtitle("Request Sleep Interval (in Seconds)", cx)
                        .mt(theme.space(4.))
                        .mb(theme.space(3.)),
                )
                .child(
                    form_row(
                        [form_field(&self.request, None, request_error, access, cx)],
                        save_request,
                        cx,
                    )
                    .mb(theme.space(2.)),
                )
                .child(status(summary, cx)),
                section(
                    "Delay Playlist Only",
                    "Only apply delay for playlist/batch downloads, single video downloads will \
                     not be affected (recommended)",
                    cx,
                )
                .child(switch(
                    "delay-playlist-only",
                    "Delay Playlist Only",
                    downloads.delay_playlist_only,
                    !downloads.use_delay || off,
                    |s, on| s.downloads.delay_playlist_only = on,
                    cx,
                )),
            ],
            cx,
        )
    }
}
