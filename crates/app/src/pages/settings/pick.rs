//! Choosing a file or folder with the system's dialog.

use crate::settings::failed;
use crate::state::AppState;
use gpui_kit::{App, PathPromptOptions};
use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pick {
    File,
    Folder,
}

/// `then` isn't called if the user chooses nothing.
pub fn pick(what: Pick, then: impl FnOnce(String, &mut App) + 'static, cx: &mut App) {
    let options = PathPromptOptions {
        files: what == Pick::File,
        directories: what == Pick::Folder,
        multiple: false,
        prompt: None,
    };
    let answer = cx.prompt_for_paths(options);
    cx.spawn(async move |cx| {
        let chosen = match answer.await {
            Ok(Ok(Some(paths))) => paths.into_iter().next().map(text).transpose(),
            Ok(Err(e)) => Err(format!("{e:#}")),
            // Cancelled, or the window is gone.
            Ok(Ok(None)) | Err(_) => Ok(None),
        };
        cx.update(|cx| match chosen {
            Ok(Some(path)) => then(path, cx),
            Ok(None) => {}
            Err(e) => {
                let title = match what {
                    Pick::File => "Failed to select file",
                    Pick::Folder => "Failed to select folder",
                };
                failed(&AppState::get(cx), title, e, cx);
            }
        });
    })
    .detach();
}

/// Settings are stored as text.
fn text(path: PathBuf) -> Result<String, String> {
    let path = path.into_os_string().into_string();
    path.map_err(|path| format!("{} has a name that can't be read as text", path.display()))
}
