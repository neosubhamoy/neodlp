use super::field::{Access, FormField, Submitted, form_field, form_row};
use super::rows::{choices, enabled, panel, section, setting_row, settings, status, watch};
use crate::settings::save_and_tell;
use crate::ui::button::Button;
use crate::ui::theme::UiTheme;
use crate::widgets::sponsored;
use gpui_kit::prelude::*;
use gpui_kit::{Context, Entity, Subscription, Window};
use neodlp_core::logic::format::speed;
use neodlp_core::logic::validate::{RATE_LIMIT, proxy_url};
use neodlp_core::sponsored::Slot;

pub struct Network {
    proxy: Entity<FormField>,
    rate_limit: Entity<FormField>,
    _subscriptions: Vec<Subscription>,
}

impl Network {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let proxy = cx.new(|cx| {
            FormField::new(
                "proxy-url",
                "Proxy URL",
                "Enter proxy URL",
                |cx| settings(cx).downloads.proxy_url.clone(),
                |text| proxy_url(text).err(),
                window,
                cx,
            )
        });
        let rate_limit = cx.new(|cx| {
            FormField::new(
                "rate-limit",
                "Rate Limit",
                "Enter rate limit in bytes/s",
                |cx| settings(cx).downloads.rate_limit.to_string(),
                |text| RATE_LIMIT.check(text).err(),
                window,
                cx,
            )
            .number()
        });
        let mut subscriptions = watch(cx);
        subscriptions.extend([
            cx.observe(&proxy, |_, _, cx| cx.notify()),
            cx.observe(&rate_limit, |_, _, cx| cx.notify()),
            cx.subscribe(&proxy, |this, _, _: &Submitted, cx| this.save_proxy(cx)),
            cx.subscribe(&rate_limit, |this, _, _: &Submitted, cx| {
                this.save_rate_limit(cx)
            }),
        ]);
        Self {
            proxy,
            rate_limit,
            _subscriptions: subscriptions,
        }
    }

    fn save_proxy(&self, cx: &mut Context<Self>) {
        let field = self.proxy.read(cx);
        if let (true, Ok(url)) = (field.can_save(cx), proxy_url(&field.text(cx))) {
            let description = format!("Proxy URL changed to {url}");
            save_and_tell(
                move |s| s.downloads.proxy_url = url.clone(),
                "Proxy URL updated",
                description,
                cx,
            );
        }
    }

    fn save_rate_limit(&self, cx: &mut Context<Self>) {
        let field = self.rate_limit.read(cx);
        if let (true, Ok(limit)) = (field.can_save(cx), RATE_LIMIT.check(&field.text(cx))) {
            save_and_tell(
                move |s| s.downloads.rate_limit = f64::from(limit),
                "Rate Limit updated",
                format!("Rate Limit changed to {limit} bytes/s"),
                cx,
            );
        }
    }
}

impl Render for Network {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let downloads = settings(cx).downloads.clone();
        let off = downloads.use_custom_commands;
        let access = |used: bool| Access {
            disabled: !used,
            read_only: off,
        };
        let state = |used: bool| enabled(used && !off);
        let (proxy, limit) = (self.proxy.read(cx), self.rate_limit.read(cx));
        let (proxy_error, limit_error) = (proxy.error(cx), limit.error(cx));
        let save_proxy = Button::new("save-proxy-url")
            .label("Save")
            .disabled(!downloads.use_proxy || !proxy.can_save(cx))
            .on_click(cx.listener(|this, _, _, cx| this.save_proxy(cx)));
        let save_limit = Button::new("save-rate-limit")
            .label("Save")
            .disabled(!downloads.use_rate_limit || !limit.can_save(cx))
            .on_click(cx.listener(|this, _, _, cx| this.save_rate_limit(cx)));
        let gap = UiTheme::read(cx).space(4.);
        let has_proxy = if downloads.proxy_url.is_empty() {
            "No"
        } else {
            "Yes"
        };
        let limited = if downloads.rate_limit > 0. {
            format!("{} = {}", downloads.rate_limit, speed(downloads.rate_limit))
        } else {
            "No".into()
        };
        let protocol = if downloads.force_internet_protocol == "ipv4" {
            "IPv4"
        } else {
            "IPv6"
        };
        let sponsored = sponsored::card_for(Slot::Proxy, cx);
        let sections = panel(
            [
                section(
                    "Proxy",
                    "Use proxy for downloads, Unblocks blocked sites in your region (download \
                     speed may affect, some sites may not work)",
                    cx,
                )
                .child(
                    setting_row(
                        "use-proxy",
                        "Use Proxy",
                        downloads.use_proxy,
                        off,
                        |s, on| s.downloads.use_proxy = on,
                        cx,
                    )
                    .mb(gap),
                )
                .child(form_row(
                    [form_field(
                        &self.proxy,
                        Some(format!(
                            "(Configured: {has_proxy}, Status: {})",
                            state(downloads.use_proxy)
                        )),
                        proxy_error,
                        access(downloads.use_proxy),
                        cx,
                    )],
                    save_proxy,
                    cx,
                )),
                section(
                    "Rate Limit",
                    "Limit download speed to prevent network congestion. Rate limit is applied \
                     per-download basis (not in the whole app)",
                    cx,
                )
                .child(
                    setting_row(
                        "use-rate-limit",
                        "Use Rate Limit",
                        downloads.use_rate_limit,
                        off,
                        |s, on| s.downloads.use_rate_limit = on,
                        cx,
                    )
                    .mb(gap),
                )
                .child(form_row(
                    [form_field(
                        &self.rate_limit,
                        Some(format!(
                            "(Configured: {limited}, Status: {}) (Default: 1048576, Range: \
                             1024-104857600)",
                            state(downloads.use_rate_limit)
                        )),
                        limit_error,
                        access(downloads.use_rate_limit),
                        cx,
                    )],
                    save_limit,
                    cx,
                )),
                section(
                    "Force Internet Protocol",
                    "Force use a specific internet protocol (ipv4/ipv6) for all downloads, useful \
                     if your network supports only one (some sites may not work)",
                    cx,
                )
                .child(
                    setting_row(
                        "use-force-internet-protocol",
                        "Force IPV",
                        downloads.use_force_internet_protocol,
                        off,
                        |s, on| s.downloads.use_force_internet_protocol = on,
                        cx,
                    )
                    .mb(gap),
                )
                .child(
                    choices(
                        "force-internet-protocol",
                        "Internet Protocol",
                        &[("ipv4", "Use IPv4 Only"), ("ipv6", "Use IPv6 Only")],
                        &downloads.force_internet_protocol,
                        !downloads.use_force_internet_protocol || off,
                        |s, protocol| s.downloads.force_internet_protocol = protocol,
                        cx,
                    )
                    .mb(gap / 2.),
                )
                .child(status(
                    format!(
                        "(Forced: {protocol}, Status: {})",
                        state(downloads.use_force_internet_protocol)
                    ),
                    cx,
                )),
            ],
            cx,
        );
        sponsored::above(sponsored, sections, cx)
    }
}
