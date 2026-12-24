use super::field::{Access, FormField, Submitted, form_field, form_row};
use super::pick::{Pick, pick};
use super::rows::{panel, section, setting_row, settings, switch, watch};
use super::state::clean_temporary;
use crate::settings::{save_and_tell, save_then};
use crate::state::AppState;
use crate::ui::alert_dialog::alert_dialog_with;
use crate::ui::button::{Button, ButtonVariant};
use crate::ui::dialog::DialogHandle;
use crate::ui::theme::UiTheme;
use crate::widgets::question::question;
use gpui_icons::LucideIcon;
use gpui_kit::prelude::*;
use gpui_kit::{App, Context, Entity, Subscription, Window};
use neodlp_core::downloader::manager::Paths;
use neodlp_core::logic::validate::FILENAME_TEMPLATE;

pub struct Filesystem {
    download_dir: Entity<FormField>,
    temporary_dir: Entity<FormField>,
    template: Entity<FormField>,
    clean_dialog: DialogHandle,
    _subscriptions: Vec<Subscription>,
}

impl Filesystem {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let download_dir = cx.new(|cx| {
            FormField::new(
                "download-dir",
                "Download Folder",
                "Select download directory",
                |cx| paths(cx).download_dir,
                |_| None,
                window,
                cx,
            )
        });
        let temporary_dir = cx.new(|cx| {
            FormField::new(
                "temporary-dir",
                "Temporary Download Folder",
                "Temporary download directory",
                |cx| paths(cx).temp_dir,
                |_| None,
                window,
                cx,
            )
        });
        let template = cx.new(|cx| {
            FormField::new(
                "filename-template",
                "Filename Template",
                "Enter filename template",
                |cx| settings(cx).downloads.filename_template.clone(),
                |text| FILENAME_TEMPLATE.check(text).err(),
                window,
                cx,
            )
        });
        let mut subscriptions = watch(cx);
        subscriptions.extend([
            cx.observe(&template, |_, _, cx| cx.notify()),
            cx.subscribe(&template, |this, _, _: &Submitted, cx| {
                this.save_template(cx)
            }),
        ]);
        Self {
            download_dir,
            temporary_dir,
            template,
            clean_dialog: DialogHandle::new(false),
            _subscriptions: subscriptions,
        }
    }

    fn save_template(&self, cx: &mut Context<Self>) {
        let field = self.template.read(cx);
        if field.can_save(cx) {
            let template = field.text(cx);
            save_and_tell(
                {
                    let template = template.clone();
                    move |s| s.downloads.filename_template = template.clone()
                },
                "Filename Template updated",
                format!("Filename Template changed to {template}"),
                cx,
            );
        }
    }

    fn clean_dialog(&self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        alert_dialog_with(
            "clean-dialog",
            &self.clean_dialog,
            |_, cx| {
                question(
                    "clean",
                    "Clean temporary downloads?",
                    "Are you sure you want to clean up all temporary downloads? This will remove \
                     all broken, cancelled and paused downloads from the temporary folder. Paused \
                     downloads will re-start from the begining. This action cannot be undone!",
                    "Clean",
                    Some(LucideIcon::BrushCleaning),
                    None,
                    cx,
                )
            },
            window,
            cx,
        )
        .on_ok(|_, _, cx| {
            clean_temporary(cx);
            true
        })
    }
}

fn paths(cx: &App) -> Paths {
    let app = AppState::get(cx);
    app.backend.download_paths(&settings(cx).download_dir)
}

fn choose_folder(cx: &mut App) {
    let chosen = |folder: String, cx: &mut App| {
        let use_it = {
            let folder = folder.clone();
            move |saved, cx: &mut App| {
                if saved {
                    AppState::get(cx).backend.set_download_dir(&folder);
                }
            }
        };
        save_then(move |s| s.download_dir = folder.clone(), use_it, cx);
    };
    pick(Pick::Folder, chosen, cx);
}

impl Render for Filesystem {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let app = AppState::get(cx);
        let flatpak = app.environment.flatpak;
        let ongoing = app.downloads.read(cx).ongoing() > 0;
        let clean = self.clean_dialog.clone();
        let read_only = Access {
            read_only: true,
            ..Default::default()
        };
        let clean_dialog = self.clean_dialog(window, cx).into_any_element();
        let save = Button::new("save-filename-template")
            .label("Save")
            .disabled(!self.template.read(cx).can_save(cx))
            .on_click(cx.listener(|this, _, _, cx| this.save_template(cx)));
        let downloads = &settings(cx).downloads;
        let gap = UiTheme::read(cx).space(3.);
        panel(
            [
                section(
                    "Download Folder",
                    "Set default download folder (directory)",
                    cx,
                )
                .child(form_row(
                    [form_field(&self.download_dir, None, None, read_only, cx)],
                    Button::new("browse-download-dir")
                        .variant(ButtonVariant::Outline)
                        .icon(LucideIcon::FolderOpen)
                        .label("Browse")
                        .disabled(flatpak)
                        .on_click(|_, _, cx| choose_folder(cx)),
                    cx,
                )),
                section(
                    "Temporary Download Folder",
                    "Clean up temporary downloads (broken, cancelled, paused downloads)",
                    cx,
                )
                .child(form_row(
                    [form_field(&self.temporary_dir, None, None, read_only, cx)],
                    Button::new("clean")
                        .variant(ButtonVariant::Destructive)
                        .icon(LucideIcon::BrushCleaning)
                        .label("Clean")
                        .disabled(ongoing || flatpak)
                        .on_click(move |_, window, cx| clean.open(window, cx)),
                    cx,
                )),
                section(
                    "Filename Template",
                    "Set the template for naming downloaded files (download id, file extension \
                     and playlist index will be auto-appended, changing template may cause paused \
                     downloads to re-start from begining)",
                    cx,
                )
                .child(form_row(
                    [form_field(
                        &self.template,
                        None,
                        self.template.read(cx).error(cx),
                        Access::default(),
                        cx,
                    )],
                    save,
                    cx,
                )),
                section(
                    "Unique Filenames",
                    "Make filenames unique by appending download ID, playlist index at the end of \
                     the filename (recommended, disabling it may cause issue with some downloads, \
                     also it may cause paused downloads to re-start from begining)",
                    cx,
                )
                .child(switch(
                    "unique-filenames",
                    "Unique Filenames",
                    downloads.unique_filenames,
                    false,
                    |s, on| s.downloads.unique_filenames = on,
                    cx,
                )),
                section(
                    "Sanitize Filenames",
                    "Make filenames windows-compatible, allow only ASCII characters and replace \
                     spaces with underscore (recommended, disabling it may cause issue with some \
                     downloads, also it may cause paused downloads to re-start from begining)",
                    cx,
                )
                .child(
                    setting_row(
                        "windows-filenames",
                        "Windows Compatibility",
                        downloads.windows_filenames,
                        false,
                        |s, on| s.downloads.windows_filenames = on,
                        cx,
                    )
                    .mb(gap),
                )
                .child(setting_row(
                    "restrict-filenames",
                    "Force ASCII Only",
                    downloads.restrict_filenames,
                    false,
                    |s, on| s.downloads.restrict_filenames = on,
                    cx,
                )),
            ],
            cx,
        )
        .child(clean_dialog)
    }
}
