//! Every control saves the right value under the right key, and shows what is saved.

use super::state::{AppTab, Server, show};
use crate::state::Environment;
use crate::testing::{click, open_settings, open_settings_in, settle, toasts, type_over};
use futures::channel::oneshot;
use gpui_kit::test::{TestQueryExt as _, TestWindowExt as _};
use gpui_kit::{TestAppContext, VisualTestContext};
use neodlp_core::integrations::{Access, Integration};
use neodlp_core::settings::{CustomCommand, Settings, Theme};
use neodlp_core::tools::pot::PotStatus;
use neodlp_core::websocket::WsStatus;
use std::path::PathBuf;

fn with(change: impl FnOnce(&mut Settings)) -> Settings {
    let mut settings = Settings::default();
    change(&mut settings);
    settings
}

fn has(id: &'static str, cx: &mut VisualTestContext) -> bool {
    cx.update(|window, _| window.try_find(id).is_some())
}

fn is_disabled(id: &'static str, cx: &mut VisualTestContext) -> bool {
    cx.update(|window, _| window.find(id).disabled() == Some(true))
}

fn is_on(id: &'static str, cx: &mut VisualTestContext) -> bool {
    cx.update(|window, _| window.find(id).checked() == Some(true))
}

/// What is in the field with this accessible name.
fn value(name: &str, cx: &mut VisualTestContext) -> String {
    cx.update(|window, _| {
        let field = window.find_by_label(name);
        field
            .value()
            .map(|value| value.to_string())
            .unwrap_or_default()
    })
}

/// Clicks one control after the other and compares what each of them saves.
fn each_saves(
    start: Settings,
    tab: AppTab,
    controls: &[(&'static str, &str)],
    cx: &mut TestAppContext,
) {
    let (_, backend, cx) = open_settings(start, tab, cx);
    for (index, (id, _)) in controls.iter().enumerate() {
        click(id, cx);
        assert_eq!(backend.saved().len(), index + 1, "{id} saves nothing");
    }
    let expected: Vec<_> = controls.iter().map(|(_, saved)| *saved).collect();
    assert_eq!(backend.saved(), expected);
}

#[gpui_kit::test]
fn general(cx: &mut TestAppContext) {
    let controls = [
        (
            "prefer-video-over-playlist",
            "prefer_video_over_playlist=false",
        ),
        (
            "strict-downloadablity-check",
            "strict_downloadablity_check=true",
        ),
        ("open-queue-on-start", "open_queue_on_start=false"),
        (
            "telemetry-and-sponsored-content",
            "telemetry_and_sponsored_content=false",
        ),
        ("autostart", "autostart=false"),
        ("quit-on-close", "quit_on_close=true"),
        ("aria2", "use_aria2=true"),
        // The middle of the sliders.
        ("max-parallel-downloads", "max_parallel_downloads=3"),
        ("max-retries", "max_retries=51"),
    ];
    each_saves(Settings::default(), AppTab::General, &controls, cx);
}

#[gpui_kit::test]
fn flatpak_has_no_choice_about_telemetry(cx: &mut TestAppContext) {
    for (flatpak, there) in [(false, true), (true, false)] {
        let environment = Environment {
            flatpak,
            ..Environment::test()
        };
        let (_, _, cx) = open_settings_in(environment, Settings::default(), AppTab::General, cx);
        cx.update(|window, _| {
            let switch = window.try_find("telemetry-and-sponsored-content");
            assert_eq!(switch.is_some(), there);
            assert!(window.try_find("quit-on-close").is_some());
        });
    }
}

#[gpui_kit::test]
fn flatpak_cannot_start_with_the_system(cx: &mut TestAppContext) {
    let environment = Environment {
        flatpak: true,
        ..Environment::test()
    };
    // Even if the settings came from another package.
    let on = with(|s| s.autostart = true);
    let (_, backend, cx) = open_settings_in(environment, on, AppTab::General, cx);
    assert!(is_disabled("autostart", cx) && !is_on("autostart", cx));
    click("autostart", cx);
    assert!(backend.saved().is_empty());
}

#[gpui_kit::test]
fn appearance(cx: &mut TestAppContext) {
    let controls = [
        ("theme-light", r#"theme="light""#),
        ("theme-dark", r#"theme="dark""#),
        ("theme-system", r#"theme="system""#),
        ("scheme-rose", r#"color_scheme="rose""#),
        ("scheme-default", r#"color_scheme="default""#),
    ];
    each_saves(Settings::default(), AppTab::Appearance, &controls, cx);
}

#[gpui_kit::test]
fn the_chosen_theme_cannot_be_switched_off(cx: &mut TestAppContext) {
    let dark = with(|s| s.theme = Theme::Dark);
    let (_, backend, cx) = open_settings(dark, AppTab::Appearance, cx);
    click("theme-dark", cx);
    click("scheme-default", cx);
    assert!(backend.saved().is_empty());
}

#[gpui_kit::test]
fn filesystem(cx: &mut TestAppContext) {
    let controls = [
        ("unique-filenames", "unique_filenames=false"),
        ("windows-filenames", "windows_filenames=false"),
        ("restrict-filenames", "restrict_filenames=false"),
        ("restrict-filenames-label", "restrict_filenames=true"),
    ];
    each_saves(Settings::default(), AppTab::Filesystem, &controls, cx);
}

#[gpui_kit::test]
fn the_download_folder_is_picked(cx: &mut TestAppContext) {
    let (app, backend, cx) = open_settings(Settings::default(), AppTab::Filesystem, cx);
    assert_eq!(value("Download Folder", cx), "/home/me/Downloads/NeoDLP");
    assert_eq!(value("Temporary Download Folder", cx), "/tmp/neodlp");
    click("browse-download-dir", cx);
    cx.simulate_path_prompt_response(|options| {
        assert!(options.directories && !options.files && !options.multiple);
        None
    });
    settle(cx);
    assert!(backend.saved().is_empty(), "nothing was chosen");

    click("browse-download-dir", cx);
    cx.simulate_path_prompt_response(|_| Some(vec![PathBuf::from("/videos")]));
    settle(cx);
    assert_eq!(backend.saved(), [r#"download_dir="/videos""#]);
    assert_eq!(
        backend.calls().last().unwrap(),
        r#"set_download_dir "/videos""#
    );
    assert_eq!(
        cx.update(|_, cx| app.settings.read(cx).values.download_dir.clone()),
        "/videos"
    );
    assert_eq!(value("Download Folder", cx), "/videos");
}

#[gpui_kit::test]
fn partial_files_are_cleaned_after_asking(cx: &mut TestAppContext) {
    let (app, backend, cx) = open_settings(Settings::default(), AppTab::Filesystem, cx);
    let cleaned = |calls: Vec<String>| calls.contains(&"clean_temporary".into());
    click("clean", cx);
    click("clean-no", cx);
    assert!(!cleaned(backend.calls()));
    for result in [Ok(2), Ok(0), Err("denied".into())] {
        *backend.cleaning.borrow_mut() = result;
        click("clean", cx);
        click("clean-yes", cx);
    }
    assert!(cleaned(backend.calls()));
    assert_eq!(
        toasts(&app, cx),
        [
            "Temporary Downloads Cleaned",
            "No Temporary Downloads",
            "Temporary Downloads Cleanup Failed"
        ]
    );
    cx.update(|_, cx| {
        app.downloads.update(cx, |list, cx| {
            list.set_loaded(vec![crate::testing::download("a", "queued")]);
            cx.notify();
        })
    });
    settle(cx);
    assert!(is_disabled("clean", cx), "a download needs its files");
}

#[gpui_kit::test]
fn a_filename_template_is_checked_and_saved(cx: &mut TestAppContext) {
    let (app, backend, cx) = open_settings(Settings::default(), AppTab::Filesystem, cx);
    assert!(is_disabled("save-filename-template", cx), "nothing to save");
    type_over("Filename Template", "", cx);
    assert!(is_disabled("save-filename-template", cx));
    cx.update(|window, _| {
        let error = window.find("filename-template-error");
        assert_eq!(error.label(), Some("Filename Template is required"));
    });
    type_over("Filename Template", "%(id)s", cx);
    assert!(!has("filename-template-error", cx));
    click("save-filename-template", cx);
    assert_eq!(backend.saved(), [r#"filename_template="%(id)s""#]);
    assert_eq!(toasts(&app, cx), ["Filename Template updated"]);
    assert!(is_disabled("save-filename-template", cx), "saved");
}

#[gpui_kit::test]
fn formats(cx: &mut TestAppContext) {
    let controls = [
        ("video-format-mp4", r#"video_format="mp4""#),
        ("video-format-webm", r#"video_format="webm""#),
        ("video-format-mkv", r#"video_format="mkv""#),
        ("video-format-auto", r#"video_format="auto""#),
        ("audio-format-m4a", r#"audio_format="m4a""#),
        ("audio-format-opus", r#"audio_format="opus""#),
        ("audio-format-mp3", r#"audio_format="mp3""#),
        ("audio-format-auto", r#"audio_format="auto""#),
        ("always-reencode-video", "always_reencode_video=true"),
    ];
    each_saves(Settings::default(), AppTab::Formats, &controls, cx);
}

#[gpui_kit::test]
fn embedding(cx: &mut TestAppContext) {
    let controls = [
        ("embed-video-metadata", "embed_video_metadata=true"),
        ("embed-audio-metadata", "embed_audio_metadata=true"),
        ("embed-video-thumbnail", "embed_video_thumbnail=true"),
        ("embed-audio-thumbnail", "embed_audio_thumbnail=true"),
    ];
    each_saves(Settings::default(), AppTab::Embedding, &controls, cx);
}

#[gpui_kit::test]
fn network(cx: &mut TestAppContext) {
    let controls = [
        ("use-proxy", "use_proxy=true"),
        ("use-rate-limit", "use_rate_limit=true"),
        (
            "use-force-internet-protocol",
            "use_force_internet_protocol=true",
        ),
        (
            "force-internet-protocol-ipv6",
            r#"force_internet_protocol="ipv6""#,
        ),
        (
            "force-internet-protocol-ipv4",
            r#"force_internet_protocol="ipv4""#,
        ),
    ];
    each_saves(Settings::default(), AppTab::Network, &controls, cx);
}

#[gpui_kit::test]
fn a_proxy_is_checked_and_saved_with_enter(cx: &mut TestAppContext) {
    let start = with(|s| s.downloads.use_proxy = true);
    let (_, backend, cx) = open_settings(start, AppTab::Network, cx);
    type_over("Proxy URL", "nonsense", cx);
    assert!(has("proxy-url-error", cx));
    cx.simulate_keystrokes("enter");
    settle(cx);
    assert!(backend.saved().is_empty());
    type_over("Proxy URL", "http://127.0.0.1:8080", cx);
    cx.simulate_keystrokes("enter");
    settle(cx);
    assert_eq!(backend.saved(), [r#"proxy_url="http://127.0.0.1:8080""#]);
}

#[gpui_kit::test]
fn a_rate_limit_can_be_stepped_and_typed(cx: &mut TestAppContext) {
    let start = with(|s| s.downloads.use_rate_limit = true);
    let (_, backend, cx) = open_settings(start, AppTab::Network, cx);
    click("rate-limit-raise", cx);
    click("save-rate-limit", cx);
    type_over("Rate Limit", "1000", cx);
    assert!(has("rate-limit-error", cx) && is_disabled("save-rate-limit", cx));
    type_over("Rate Limit", "2048", cx);
    click("rate-limit-lower", cx);
    click("save-rate-limit", cx);
    assert_eq!(
        backend.saved(),
        ["rate_limit=1048577.0", "rate_limit=2047.0"]
    );
}

#[gpui_kit::test]
fn cookies(cx: &mut TestAppContext) {
    let controls = [
        ("use-cookies", "use_cookies=true"),
        ("cookies-from-file", r#"import_cookies_from="file""#),
        ("cookies-from-browser", r#"import_cookies_from="browser""#),
    ];
    each_saves(Settings::default(), AppTab::Cookies, &controls, cx);
}

#[gpui_kit::test]
fn a_cookies_file_is_picked(cx: &mut TestAppContext) {
    let start = with(|s| {
        s.downloads.use_cookies = true;
        s.downloads.import_cookies_from = "file".into();
    });
    let (_, backend, cx) = open_settings(start, AppTab::Cookies, cx);
    click("browse-cookies-file", cx);
    cx.simulate_path_prompt_response(|options| {
        assert!(options.files && !options.directories);
        Some(vec![PathBuf::from("/me/cookies.txt")])
    });
    settle(cx);
    assert_eq!(backend.saved(), [r#"cookies_file="/me/cookies.txt""#]);
}

#[gpui_kit::test]
fn the_quality_of_previews_is_chosen_from_a_list(cx: &mut TestAppContext) {
    let (_, backend, cx) = open_settings(Settings::default(), AppTab::General, cx);
    let quality = cx.update(|window, _| window.find_by_label("Preview Quality").bounds());
    cx.simulate_click(quality.center(), Default::default());
    settle(cx);
    cx.simulate_keystrokes("down down down enter");
    settle(cx);
    assert_eq!(backend.saved(), [r#"preview_format="1080""#]);
}

#[gpui_kit::test]
fn the_browser_for_cookies_is_chosen_from_a_list(cx: &mut TestAppContext) {
    let start = with(|s| s.downloads.use_cookies = true);
    let (_, backend, cx) = open_settings(start, AppTab::Cookies, cx);
    let browser = cx.update(|window, _| window.find_by_label("Browser").bounds());
    cx.simulate_click(browser.center(), Default::default());
    settle(cx);
    cx.simulate_keystrokes("down enter");
    settle(cx);
    assert_eq!(backend.saved(), [r#"cookies_browser="chrome""#]);
}

#[gpui_kit::test]
fn sponsorblock(cx: &mut TestAppContext) {
    let controls = [
        ("use-sponsorblock", "use_sponsorblock=true"),
        ("sponsorblock-mode-mark", r#"sponsorblock_mode="mark""#),
        ("sponsorblock-mode-remove", r#"sponsorblock_mode="remove""#),
        ("sponsorblock-remove-all", r#"sponsorblock_remove="all""#),
        (
            "sponsorblock-remove-custom",
            r#"sponsorblock_remove="custom""#,
        ),
        (
            "remove-intro",
            r#"sponsorblock_remove_categories=["intro"]"#,
        ),
        (
            "remove-hook",
            r#"sponsorblock_remove_categories=["intro","hook"]"#,
        ),
        ("remove-intro", r#"sponsorblock_remove_categories=["hook"]"#),
        ("sponsorblock-mark-custom", r#"sponsorblock_mark="custom""#),
        (
            "mark-poi_highlight",
            r#"sponsorblock_mark_categories=["poi_highlight"]"#,
        ),
        // The old app could only hold one of them.
        (
            "mark-outro",
            r#"sponsorblock_mark_categories=["poi_highlight","outro"]"#,
        ),
    ];
    each_saves(Settings::default(), AppTab::Sponsorblock, &controls, cx);
}

#[gpui_kit::test]
fn sponsorblock_shows_what_a_choice_stands_for(cx: &mut TestAppContext) {
    let (_, backend, cx) = open_settings(Settings::default(), AppTab::Sponsorblock, cx);
    assert!(is_on("remove-intro", cx) && !is_on("remove-filler", cx));
    assert!(is_on("mark-filler", cx) && !has("remove-poi_highlight", cx));
    click("remove-intro", cx);
    assert!(
        backend.saved().is_empty(),
        "only a custom choice can be changed"
    );
}

#[gpui_kit::test]
fn delay(cx: &mut TestAppContext) {
    let controls = [
        ("delay-playlist-only", "delay_playlist_only=false"),
        ("use-search-delay", "use_search_delay=true"),
        ("delay-mode-custom", r#"delay_mode="custom""#),
        ("delay-mode-auto", r#"delay_mode="auto""#),
        ("use-delay", "use_delay=false"),
    ];
    each_saves(Settings::default(), AppTab::Delay, &controls, cx);
}

#[gpui_kit::test]
fn the_sleep_intervals_are_saved_together(cx: &mut TestAppContext) {
    let start = with(|s| s.downloads.delay_mode = "custom".into());
    let (_, backend, cx) = open_settings(start, AppTab::Delay, cx);
    type_over("Minimum Sleep Interval", "30", cx);
    assert!(has("max-sleep-interval-error", cx), "less than the minimum");
    assert!(is_disabled("save-sleep-intervals", cx));
    type_over("Maximum Sleep Interval", "40", cx);
    click("save-sleep-intervals", cx);
    type_over("Request Sleep Interval", "3", cx);
    click("save-request-sleep-interval", cx);
    assert_eq!(
        backend.saved(),
        [
            "min_sleep_interval=30.0 max_sleep_interval=40.0",
            "request_sleep_interval=3.0"
        ]
    );
}

#[gpui_kit::test]
fn potoken(cx: &mut TestAppContext) {
    let controls = [
        ("use-potoken", "use_potoken=true"),
        ("disable-innertube", "disable_innertube=true"),
    ];
    each_saves(Settings::default(), AppTab::Potoken, &controls, cx);
}

#[gpui_kit::test]
fn the_potoken_server_follows_the_settings(cx: &mut TestAppContext) {
    let (app, backend, cx) = open_settings(Settings::default(), AppTab::Potoken, cx);
    click("use-potoken", cx);
    assert_eq!(backend.calls().last().unwrap(), "sync_pot");

    let (release, hold) = oneshot::channel();
    *backend.hold_answer.borrow_mut() = Some(hold);
    type_over("POT Server Port", "4500", cx);
    click("change-pot-port", cx);
    assert!(is_disabled("change-pot-port", cx) && is_disabled("use-potoken", cx));
    release.send(()).unwrap();
    settle(cx);
    assert!(!is_disabled("use-potoken", cx));
    assert_eq!(backend.saved().last().unwrap(), "pot_server_port=4500");
    assert_eq!(toasts(&app, cx), ["POT Server Port updated"]);

    *backend.saving.borrow_mut() = Err("disk full".into());
    type_over("POT Server Port", "4600", cx);
    click("change-pot-port", cx);
    assert!(!is_disabled("use-potoken", cx), "it isn't busy forever");
    assert_eq!(toasts(&app, cx)[1..], ["Failed to update settings"]);

    cx.update(|_, cx| {
        app.tools.update(cx, |tools, cx| {
            tools.pot = PotStatus {
                running: true,
                ..Default::default()
            };
            cx.notify();
        })
    });
    settle(cx);
    cx.update(|window, _| window.find_by_label("NeoDLP POT Server is Running on Port 4500"));
}

#[gpui_kit::test]
fn notifications(cx: &mut TestAppContext) {
    let controls = [
        ("enable-notifications", "enable_notifications=true"),
        ("update-notification", "update_notification=false"),
        (
            "download-completion-notification",
            "download_completion_notification=true",
        ),
    ];
    each_saves(Settings::default(), AppTab::Notifications, &controls, cx);
}

#[gpui_kit::test]
fn debug(cx: &mut TestAppContext) {
    let controls = [
        ("debug-mode", "debug_mode=true"),
        ("log-verbose", "log_verbose=false"),
        ("log-progress", "log_progress=true"),
    ];
    each_saves(Settings::default(), AppTab::Debug, &controls, cx);
}

#[gpui_kit::test]
fn custom_commands_are_added_and_removed(cx: &mut TestAppContext) {
    let (app, backend, cx) = open_settings(Settings::default(), AppTab::Commands, cx);
    let configure = |cx: &mut VisualTestContext, command: Option<&str>| {
        let command = command.map(String::from);
        cx.update(|_, cx| {
            app.downloader.update(cx, |downloader, cx| {
                downloader.select(|selection| selection.config.custom_command = command, cx)
            })
        });
    };
    let configured = |cx: &mut VisualTestContext| {
        cx.update(|_, cx| {
            app.downloader
                .read(cx)
                .selection()
                .config
                .custom_command
                .clone()
        })
    };
    configure(cx, Some("old"));
    click("use-custom-commands", cx);
    assert_eq!(backend.saved(), ["use_custom_commands=true"]);
    assert_eq!(
        backend.calls().last().unwrap(),
        "sync_pot",
        "they replace PO tokens"
    );
    assert_eq!(configured(cx), None);

    assert!(is_disabled("add-command", cx));
    type_over("Arguments", "-x --audio-format flac", cx);
    type_over("Label", "FLAC", cx);
    click("add-command", cx);
    let commands = cx.update(|_, cx| {
        app.settings
            .read(cx)
            .values
            .downloads
            .custom_commands
            .clone()
    });
    assert_eq!(
        (commands[0].label.as_str(), commands[0].args.as_str()),
        ("FLAC", "-x --audio-format flac")
    );
    assert!(is_disabled("add-command", cx), "the fields are empty again");

    configure(cx, Some(&commands[0].id));
    cx.update(|window, cx| window.click(format!("remove-{}", commands[0].id), cx));
    settle(cx);
    assert_eq!(backend.saved().last().unwrap(), "custom_commands=[]");
    assert_eq!(configured(cx), None);
    assert_eq!(
        toasts(&app, cx),
        ["Custom Command added", "Custom Command removed"]
    );
}

/// yt-dlp then only gets the user's own arguments.
#[gpui_kit::test]
fn custom_commands_switch_most_settings_off(cx: &mut TestAppContext) {
    let start = with(|s| {
        s.downloads.use_custom_commands = true;
        s.downloads.custom_commands = vec![CustomCommand::new("L", "-x")];
    });
    let (_, _, cx) = open_settings(start, AppTab::General, cx);
    let tabs: [(AppTab, &[&'static str]); 9] = [
        (AppTab::General, &["aria2"]),
        (
            AppTab::Formats,
            &[
                "video-format-mp4",
                "audio-format-mp3",
                "always-reencode-video",
            ],
        ),
        (
            AppTab::Embedding,
            &["embed-video-metadata", "embed-audio-thumbnail"],
        ),
        (
            AppTab::Network,
            &["use-proxy", "use-rate-limit", "use-force-internet-protocol"],
        ),
        (
            AppTab::Cookies,
            &["use-cookies", "cookies-from-file", "browse-cookies-file"],
        ),
        (
            AppTab::Sponsorblock,
            &["use-sponsorblock", "sponsorblock-remove-all", "mark-hook"],
        ),
        (
            AppTab::Delay,
            &[
                "use-delay",
                "use-search-delay",
                "delay-mode-custom",
                "delay-playlist-only",
            ],
        ),
        (
            AppTab::Potoken,
            &["use-potoken", "disable-innertube", "change-pot-port"],
        ),
        (AppTab::Commands, &["add-command"]),
    ];
    for (tab, ids) in tabs {
        cx.update(|_, cx| show(|view| view.app_tab = tab, cx));
        settle(cx);
        for id in ids {
            assert!(is_disabled(id, cx), "{id}");
        }
    }
    assert!(!is_disabled("use-custom-commands", cx));
}

#[gpui_kit::test]
fn dependent_settings_wait_for_their_switch(cx: &mut TestAppContext) {
    let (_, _, cx) = open_settings(Settings::default(), AppTab::Network, cx);
    let tabs: [(AppTab, &[&'static str]); 5] = [
        (
            AppTab::Network,
            &["force-internet-protocol-ipv6", "rate-limit-raise"],
        ),
        (
            AppTab::Cookies,
            &["cookies-from-file", "browse-cookies-file"],
        ),
        (AppTab::Potoken, &["disable-innertube", "pot-port-raise"]),
        (AppTab::Notifications, &["update-notification"]),
        (AppTab::Debug, &["log-verbose", "log-progress"]),
    ];
    for (tab, ids) in tabs {
        cx.update(|_, cx| show(|view| view.app_tab = tab, cx));
        settle(cx);
        for id in ids {
            assert!(is_disabled(id, cx), "{id}");
        }
    }
}

#[gpui_kit::test]
fn the_tabs_lead_to_the_settings(cx: &mut TestAppContext) {
    let (app, _, cx) = open_settings(Settings::default(), AppTab::General, cx);
    for (tab, shown) in [
        ("tab-appearance", "theme-dark"),
        ("tab-info", "dependencies"),
        ("tab-integrations", "change-extension-port"),
        ("tab-api", "change-api-port"),
        ("tab-mcp", "change-mcp-port"),
        ("tab-extension", "get-chrome"),
        ("tab-app", "dependencies"),
    ] {
        click(tab, cx);
        assert!(has(shown, cx), "{tab}");
    }
    let tab = cx.update(|_, cx| app.settings_view.read(cx).app_tab);
    assert_eq!(tab, AppTab::Info);
}

#[gpui_kit::test]
fn a_reset_is_confirmed_and_empties_the_forms(cx: &mut TestAppContext) {
    let start = with(|s| s.downloads.use_proxy = true);
    let (app, backend, cx) = open_settings(start, AppTab::Network, cx);
    type_over("Proxy URL", "http://typed", cx);
    click("reset", cx);
    click("reset-no", cx);
    assert!(!backend.calls().contains(&"reset_settings".into()));
    click("reset", cx);
    click("reset-yes", cx);
    assert!(backend.calls().contains(&"reset_settings".into()));
    assert_eq!(toasts(&app, cx), ["Settings reset successfully"]);
    assert!(is_disabled("reset", cx), "nothing is left to reset");
    assert_eq!(value("Proxy URL", cx), "");
}

#[gpui_kit::test]
fn ytdlp_is_updated_by_hand_unless_it_does_so_itself(cx: &mut TestAppContext) {
    let start = with(|s| s.ytdlp_auto_update = true);
    let (app, backend, cx) = open_settings(start, AppTab::General, cx);
    assert!(is_disabled("update-ytdlp", cx));
    click("ytdlp-auto-update", cx);
    assert_eq!(backend.saved(), ["ytdlp_auto_update=false"]);
    click("update-ytdlp", cx);
    assert!(backend.calls().contains(&"update_ytdlp nightly".into()));
    cx.update(|_, cx| {
        app.tools.update(cx, |tools, cx| {
            tools.updating_ytdlp = true;
            cx.notify();
        })
    });
    settle(cx);
    assert!(is_disabled("update-ytdlp", cx));
    let channel = cx.update(|window, _| window.find_by_label("Update Channel").bounds());
    cx.simulate_click(channel.center(), Default::default());
    settle(cx);
    cx.simulate_keystrokes("up enter");
    settle(cx);
    assert_eq!(backend.saved()[1..], [r#"ytdlp_update_channel="stable""#]);
}

#[gpui_kit::test]
fn the_dependencies_are_listed_with_their_licenses(cx: &mut TestAppContext) {
    let (_, _, cx) = open_settings(Settings::default(), AppTab::Info, cx);
    assert!(has("all-set", cx));
    click("dependencies", cx);
    click("dependency-yt-dlp", cx);
    assert_eq!(
        cx.opened_url().as_deref(),
        Some("https://github.com/yt-dlp/yt-dlp")
    );
    click("license-yt-dlp", cx);
    let license = "https://github.com/yt-dlp/yt-dlp/blob/master/LICENSE";
    assert_eq!(cx.opened_url().as_deref(), Some(license));
}

fn open_integration(tab: Server, cx: &mut VisualTestContext) {
    cx.update(|_, cx| {
        let open = |view: &mut super::state::SettingsView| {
            (view.integrations, view.integration_tab) = (true, tab);
        };
        show(open, cx)
    });
    settle(cx);
}

fn server(running: bool) -> WsStatus {
    WsStatus {
        running,
        port: 53511,
        enabled: running,
        supported: true,
        error: None,
    }
}

#[gpui_kit::test]
fn the_extension_server_is_started_and_stopped(cx: &mut TestAppContext) {
    let (app, backend, cx) = open_settings(Settings::default(), AppTab::General, cx);
    open_integration(Server::Extension, cx);
    assert!(
        is_disabled("use-extension-server", cx),
        "its state is not known yet"
    );
    let report = |status: WsStatus, cx: &mut VisualTestContext| {
        cx.update(|_, cx| {
            app.tools.update(cx, |tools, cx| {
                tools.extension_server = Some(status);
                cx.notify();
            })
        });
        settle(cx);
    };
    report(server(true), cx);
    let (release, hold) = oneshot::channel();
    *backend.hold_answer.borrow_mut() = Some(hold);
    click("use-extension-server", cx);
    assert_eq!(backend.calls().last().unwrap(), "stop_extension_server");
    // The status can arrive before the answer.
    report(server(false), cx);
    assert!(is_disabled("use-extension-server", cx));
    assert_eq!(
        label("extension-server-status", cx),
        "NeoDLP Extension Server is Stopping"
    );
    release.send(()).unwrap();
    settle(cx);

    click("use-extension-server", cx);
    assert_eq!(backend.calls().last().unwrap(), "start_extension_server");
    *backend.extension.borrow_mut() = Err("port in use".into());
    click("use-extension-server", cx);
    assert_eq!(
        toasts(&app, cx),
        [
            "Websocket server stopped",
            "Websocket server started",
            "Failed to start Websocket server"
        ]
    );
}

#[gpui_kit::test]
fn the_extension_port_is_changed_before_it_is_saved(cx: &mut TestAppContext) {
    let (app, backend, cx) = open_settings(Settings::default(), AppTab::General, cx);
    open_integration(Server::Extension, cx);
    type_over("Websocket Port", "80", cx);
    assert!(has("extension-port-error", cx));
    *backend.answer.borrow_mut() = Err("in use".into());
    type_over("Websocket Port", "50001", cx);
    click("change-extension-port", cx);
    assert!(backend.saved().is_empty());
    *backend.answer.borrow_mut() = Ok(());
    click("change-extension-port", cx);
    assert_eq!(backend.calls().last().unwrap(), "set_extension_port 50001");
    assert_eq!(backend.saved(), ["websocket_port=50001"]);
    assert_eq!(
        toasts(&app, cx),
        ["Failed to change websocket port", "Websocket port updated"]
    );
}

#[gpui_kit::test]
fn the_extension_is_installed_from_the_browsers_store(cx: &mut TestAppContext) {
    let (app, backend, cx) = open_settings(Settings::default(), AppTab::General, cx);
    open_integration(Server::Extension, cx);
    for (id, browser, store) in [
        ("get-chrome", "Chrome", "chromewebstore.google.com"),
        ("get-firefox", "Firefox", "addons.mozilla.org"),
        ("get-edge", "Edge", "chromewebstore.google.com"),
        ("get-opera", "Opera", "chromewebstore.google.com"),
        ("get-brave", "Brave", "chromewebstore.google.com"),
        ("get-vivaldi", "Vivaldi", "chromewebstore.google.com"),
        ("get-zen", "Zen", "addons.mozilla.org"),
    ] {
        click(id, cx);
        let call = backend.calls().last().unwrap().clone();
        assert!(
            call.starts_with(&format!("open_in {browser} https://{store}/")),
            "{call}"
        );
    }
    *backend.answer.borrow_mut() = Err("not found".into());
    click("get-zen", cx);
    let toasts = toasts(&app, cx);
    assert_eq!(
        (toasts[0].as_str(), toasts[7].as_str()),
        ("Opening link", "Failed to open link")
    );
}

/// Reports that the API and the MCP server are there, with the tokens `api-token` and `mcp-token`.
fn report_integrations(app: &crate::state::AppState, running: bool, cx: &mut VisualTestContext) {
    cx.update(|_, cx| {
        app.tools.update(cx, |tools, cx| {
            for (integration, token) in [
                (Integration::Api, "secret-api"),
                (Integration::Mcp, "secret-mcp"),
            ] {
                let status = WsStatus {
                    port: integration.default_port(),
                    ..server(running)
                };
                let access = Access {
                    integration,
                    status,
                    token: token.into(),
                };
                tools.integrations.insert(integration, access);
            }
            cx.notify();
        })
    });
    settle(cx);
}

fn label(id: &'static str, cx: &mut VisualTestContext) -> String {
    cx.update(|window, _| window.find(id).label().unwrap_or_default().to_string())
}

fn copied(id: &'static str, cx: &mut VisualTestContext) -> String {
    click(id, cx);
    cx.read_from_clipboard().unwrap().text().unwrap()
}

#[gpui_kit::test]
fn the_bar_counts_and_the_tabs_switch_the_integrations(cx: &mut TestAppContext) {
    let (app, backend, cx) = open_settings(Settings::default(), AppTab::General, cx);
    open_integration(Server::Mcp, cx);
    assert!(
        is_disabled("use-mcp-server", cx),
        "its state is not known yet"
    );
    open_integration(Server::Api, cx);
    assert!(is_disabled("use-api-server", cx));
    report_integrations(&app, false, cx);
    assert_eq!(label("active-integrations", cx), "No active integrations");
    assert_eq!(
        label("api-server-status", cx),
        "NeoDLP API Server is Not Running"
    );
    click("use-api-server", cx);
    assert_eq!(backend.calls().last().unwrap(), "start_integration Api");
    report_integrations(&app, true, cx);
    assert_eq!(label("active-integrations", cx), "2 active integrations");
    *backend.answer.borrow_mut() = Err("no".into());
    open_integration(Server::Mcp, cx);
    assert_eq!(
        label("mcp-server-status", cx),
        "NeoDLP MCP Server is Running on Port 53513"
    );
    click("use-mcp-server", cx);
    assert_eq!(backend.calls().last().unwrap(), "stop_integration Mcp");
    assert_eq!(
        toasts(&app, cx),
        ["HTTP API started", "Failed to stop MCP server"]
    );
}

#[gpui_kit::test]
fn the_token_is_hidden_until_it_is_asked_for(cx: &mut TestAppContext) {
    let (app, backend, cx) = open_settings(Settings::default(), AppTab::General, cx);
    report_integrations(&app, true, cx);
    for (tab, ids, token) in [
        (
            Server::Api,
            [
                "api-token",
                "copy-api-token",
                "show-api-token",
                "api-example",
            ],
            "secret-api",
        ),
        (
            Server::Mcp,
            [
                "mcp-token",
                "copy-mcp-token",
                "show-mcp-token",
                "mcp-config",
            ],
            "secret-mcp",
        ),
    ] {
        open_integration(tab, cx);
        assert!(!label(ids[0], cx).contains(token) && !label(ids[3], cx).contains(token));
        assert_eq!(copied(ids[1], cx), token);
        click(ids[2], cx);
        assert_eq!(label(ids[0], cx), token);
        assert!(label(ids[3], cx).contains(token));
    }
    let config = copied("copy-mcp-config", cx);
    let config: serde_json::Value = serde_json::from_str(&config).unwrap();
    let ours = &config["mcpServers"]["neodlp"];
    assert_eq!(ours["url"], "http://127.0.0.1:53513/mcp");
    assert_eq!(ours["headers"]["Authorization"], "Bearer secret-mcp");
    let command = copied("copy-mcp-command", cx);
    assert!(
        command.ends_with(r#"--header "Authorization: Bearer secret-mcp""#),
        "{command}"
    );
    open_integration(Server::Api, cx);
    let example = copied("copy-api-example", cx);
    assert!(
        example.starts_with("curl http://127.0.0.1:53512/api/v1/downloads")
            && example.ends_with(r#"-d '{"url": "https://www.youtube.com/watch?v=jNQXAC9IVRw"}'"#),
        "{example}"
    );
    click("api-guide", cx);
    assert_eq!(
        cx.opened_url().as_deref(),
        Some("https://neodlp.neosubhamoy.com/docs/integrations/api")
    );

    click("renew-api-token", cx);
    click("renew-api-no", cx);
    assert!(!backend.calls().iter().any(|call| call.starts_with("renew")));
    click("renew-api-token", cx);
    click("renew-api-yes", cx);
    assert_eq!(backend.calls().last().unwrap(), "renew_token Api");
    assert_eq!(toasts(&app, cx), ["New token created"]);
}

#[gpui_kit::test]
fn the_ports_of_the_integrations_are_changed(cx: &mut TestAppContext) {
    let (app, backend, cx) = open_settings(Settings::default(), AppTab::General, cx);
    report_integrations(&app, true, cx);
    for (tab, name, button, call) in [
        (
            Server::Api,
            "API Port",
            "change-api-port",
            "set_integration_port Api 50001",
        ),
        (
            Server::Mcp,
            "MCP Port",
            "change-mcp-port",
            "set_integration_port Mcp 50001",
        ),
    ] {
        open_integration(tab, cx);
        type_over(name, "80", cx);
        assert!(is_disabled(button, cx));
        type_over(name, "50001", cx);
        click(button, cx);
        assert_eq!(backend.calls().last().unwrap(), call);
    }
    assert!(backend.saved().is_empty(), "they aren't in the database");
}
