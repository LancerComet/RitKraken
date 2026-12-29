use std::{
    collections::HashMap,
    path::{Path, PathBuf},
};

use gpui_kit::*;
use ritkraken_git::{ExportedFile, FileTarget, Scope};

use super::{Client, Message, Notice};
use crate::i18n::tr;

/// Opens a directory in the system file manager.
pub(super) fn open_directory(path: &Path, cx: &mut App) -> Result<(), String> {
    #[cfg(windows)]
    let path = windows::shell_path(path).map_err(|error| error.to_string())?;
    #[cfg(not(windows))]
    let path = path.to_path_buf();
    cx.open_with_system(&path);
    Ok(())
}

/// Shows the system folder picker and passes the chosen folder, or the
/// reason the picker failed, to `chosen`. Cancelling does nothing.
pub(super) fn choose_directory<V: 'static>(
    prompt_key: &'static str,
    window: &mut Window,
    cx: &mut Context<V>,
    chosen: impl FnOnce(&mut V, Result<PathBuf, Message>, &mut Window, &mut Context<V>) + 'static,
) {
    let prompt = cx.prompt_for_paths(PathPromptOptions {
        files: false,
        directories: true,
        multiple: false,
        prompt: Some(tr!(prompt_key).into()),
    });
    cx.spawn_in(window, async move |view, cx| {
        let result = match prompt.await {
            Ok(Ok(Some(paths))) => match paths.into_iter().next() {
                Some(path) => Ok(path),
                None => return,
            },
            Ok(Err(error)) => Err(Message::detail("app.error.choose_directory", error)),
            _ => return,
        };
        let _ = view.update_in(cx, |this, window, cx| chosen(this, result, window, cx));
    })
    .detach();
}

#[cfg(windows)]
mod windows;

#[cfg(windows)]
pub(super) fn open_text_file(path: &Path) -> Result<(), String> {
    windows::open_text_file(path).map_err(|error| error.to_string())
}

#[cfg(not(windows))]
pub(super) fn open_text_file(path: &Path) -> Result<(), String> {
    use std::process::Command;

    let mut opener = if cfg!(target_os = "macos") {
        let mut command = Command::new("/usr/bin/open");
        command.arg("-t");
        command
    } else {
        Command::new("xdg-open")
    };
    let output = opener
        .arg(path)
        .output()
        .map_err(|error| error.to_string())?;
    if output.status.success() {
        return Ok(());
    }
    let detail = String::from_utf8_lossy(&output.stderr);
    Err(if detail.trim().is_empty() {
        output.status.to_string()
    } else {
        detail.trim().to_owned()
    })
}

#[derive(Default)]
pub(super) struct FileOpener {
    snapshots: HashMap<(u64, String, PathBuf), Option<ExportedFile>>,
}

impl Client {
    pub(super) fn open_file(
        &mut self,
        id: u64,
        file: FileTarget,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        let Some(tab) = self.tab(id) else { return };
        let Scope::Commit { id: revision, .. } = file.scope else {
            cx.open_with_system(&tab.repo.root().join(&file.change.path));
            return;
        };
        let repo = tab.repo.clone();
        let key = (id, revision.clone(), file.change.path.clone());
        match self.file_opener.snapshots.get(&key) {
            Some(Some(snapshot)) => {
                cx.open_with_system(snapshot.path());
                return;
            }
            Some(None) => return,
            None => {}
        }
        self.file_opener.snapshots.insert(key.clone(), None);
        Self::spawn_background(
            window,
            cx,
            move || repo.export_commit_file(&revision, &file.change.path),
            move |this, result, window, cx| {
                if this.tab(id).is_none() {
                    this.file_opener.snapshots.remove(&key);
                    return;
                }
                match result {
                    Ok(snapshot) => {
                        cx.open_with_system(snapshot.path());
                        this.file_opener.snapshots.insert(key, Some(snapshot));
                    }
                    Err(error) => {
                        this.file_opener.snapshots.remove(&key);
                        this.file_system_error(id, "app.file_menu.open_failed", error, window, cx);
                    }
                }
            },
        );
    }

    pub(super) fn show_file_in_folder(
        &mut self,
        id: u64,
        path: PathBuf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !path.exists() {
            if let Some(parent) = path.ancestors().skip(1).find(|parent| parent.is_dir()) {
                #[cfg(windows)]
                match windows::shell_path(parent) {
                    Ok(parent) => cx.open_with_system(&parent),
                    Err(error) => {
                        self.file_system_error(id, "app.file_menu.reveal_failed", error, window, cx)
                    }
                }
                #[cfg(not(windows))]
                cx.open_with_system(parent);
            }
            return;
        }
        #[cfg(windows)]
        Self::spawn_background(
            window,
            cx,
            move || windows::reveal_file(&path).map_err(|error| error.to_string()),
            move |this, result, window, cx| {
                if let Err(error) = result {
                    this.file_system_error(id, "app.file_menu.reveal_failed", error, window, cx);
                }
            },
        );
        #[cfg(not(windows))]
        {
            let _ = (id, window);
            cx.reveal_path(&path);
        }
    }

    fn file_system_error(
        &mut self,
        id: u64,
        key: &'static str,
        error: impl ToString,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(tab) = self.tab_mut(id) {
            tab.notify(Notice::failure(Message::detail(key, error)), window, cx);
            cx.notify();
        }
    }
}
