//! File and project commands, including every unsaved-changes prompt.

use std::path::{Path, PathBuf};

use gpui_kit::*;
use plf_core::project::{self, DiskState, Document};

use crate::ide::{file_name, Ide};

impl Ide {
    /// The tree selection, else the active file.
    fn selected_path(&self, cx: &App) -> Option<PathBuf> {
        self.tree
            .read(cx)
            .selected_item()
            .map(|item| PathBuf::from(item.id.as_ref()))
            .filter(|path| path.exists())
            .or_else(|| self.active_tab().map(|tab| tab.document.path.clone()))
    }

    /// Folder where new files and folders are proposed.
    fn target_folder(&self, cx: &App) -> PathBuf {
        match self.selected_path(cx) {
            Some(path) if project::relative_to(&path, &self.project).is_some() => {
                if path.is_dir() {
                    path
                } else {
                    path.parent().map(Path::to_path_buf).unwrap_or(path)
                }
            }
            _ => self.project.clone(),
        }
    }

    /// Asks for a destination path and continues with the answer.
    fn ask_new_path(
        &mut self,
        folder: PathBuf,
        suggestion: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
        then: impl FnOnce(&mut Self, PathBuf, &mut Window, &mut Context<Self>) + 'static,
    ) {
        let answer = cx.prompt_for_new_path(&folder, Some(suggestion));
        cx.spawn_in(window, async move |ide, cx| {
            if let Ok(Ok(Some(path))) = answer.await {
                let _ = ide.update_in(cx, |ide, window, cx| then(ide, path, window, cx));
            }
        })
        .detach();
    }

    fn ask_existing_path(
        &mut self,
        directories: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
        then: impl FnOnce(&mut Self, PathBuf, &mut Window, &mut Context<Self>) + 'static,
    ) {
        let answer = cx.prompt_for_paths(PathPromptOptions {
            files: !directories,
            directories,
            multiple: false,
            prompt: None,
        });
        cx.spawn_in(window, async move |ide, cx| {
            if let Ok(Ok(Some(paths))) = answer.await {
                if let Some(path) = paths.into_iter().next() {
                    let _ = ide.update_in(cx, |ide, window, cx| then(ide, path, window, cx));
                }
            }
        })
        .detach();
    }

    pub fn new_file(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let folder = self.target_folder(cx);
        self.ask_new_path(
            folder,
            "NewFile.hs",
            window,
            cx,
            |ide, mut path, window, cx| {
                if path.extension().is_none() {
                    path.set_extension("hs");
                }
                match project::create_file(&path) {
                    Ok(()) => {
                        ide.refresh_tree(cx);
                        ide.open_file(&path, window, cx);
                    }
                    Err(error) => ide.report(format!("Cannot create the file: {error}"), cx),
                }
            },
        );
    }

    pub fn new_folder(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let folder = self.target_folder(cx);
        self.ask_new_path(folder, "new-folder", window, cx, |ide, path, _, cx| {
            match project::create_folder(&path) {
                Ok(()) => ide.refresh_tree(cx),
                Err(error) => ide.report(format!("Cannot create the folder: {error}"), cx),
            }
        });
    }

    pub fn new_project(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let parent = self
            .project
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or_else(|| self.project.clone());
        self.ask_new_path(
            parent,
            "new-project",
            window,
            cx,
            |ide, path, window, cx| {
                ide.leave_project(window, cx, move |ide, window, cx| {
                    ide.start_project(path, window, cx)
                });
            },
        );
    }

    pub fn choose_file(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.ask_existing_path(false, window, cx, |ide, path, window, cx| {
            ide.open_file(&path, window, cx);
        });
    }

    pub fn choose_folder(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.ask_existing_path(true, window, cx, |ide, path, window, cx| {
            ide.leave_project(window, cx, move |ide, window, cx| {
                ide.open_project(path, window, cx)
            });
        });
    }

    /// Closes every tab before another project is opened, asking first when
    /// there are unsaved changes.
    fn leave_project(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        then: impl FnOnce(&mut Self, &mut Window, &mut Context<Self>) + 'static,
    ) {
        let unsaved = self.tabs.iter().filter(|tab| tab.dirty).count();
        if unsaved == 0 {
            self.close_all(window, cx);
            return then(self, window, cx);
        }
        let answer = window.prompt(
            PromptLevel::Warning,
            &format!("Save changes to {unsaved} file(s) before leaving the project?"),
            None,
            &["Save all", "Discard", "Cancel"],
            cx,
        );
        cx.spawn_in(window, async move |ide, cx| {
            let Ok(choice) = answer.await else { return };
            let _ = ide.update_in(cx, |ide, window, cx| {
                if choice == 1 || (choice == 0 && ide.write_all(window, cx)) {
                    ide.close_all(window, cx);
                    then(ide, window, cx);
                }
            });
        })
        .detach();
    }

    fn close_all(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.stop(cx);
        self.tabs.clear();
        self.active = None;
        self.focus.focus(window, cx);
        cx.notify();
    }

    /// Asks which version to keep when a file changed on both sides.
    pub fn ask_about_change(
        &mut self,
        index: usize,
        found: Document,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(tab) = self.tabs.get_mut(index) else {
            return;
        };
        if tab.asking {
            return;
        }
        tab.asking = true;
        let editor = tab.editor.clone();
        let answer = window.prompt(
            PromptLevel::Warning,
            &format!("{} changed outside the IDE.", file_name(&tab.document.path)),
            Some("Reload discards your unsaved changes. Overwrite discards the outside ones."),
            &["Reload", "Overwrite", "Cancel"],
            cx,
        );
        cx.spawn_in(window, async move |ide, cx| {
            let choice = answer.await;
            let _ = ide.update_in(cx, |ide, window, cx| {
                // Tabs may have moved while the prompt was open.
                let Some(index) = ide.tabs.iter().position(|tab| tab.editor == editor) else {
                    return;
                };
                ide.tabs[index].asking = false;
                match choice {
                    Ok(0) if matches!(found.disk_state(), DiskState::Unchanged) => {
                        ide.load_version(index, found, window, cx);
                    }
                    Ok(0) => {
                        ide.status = "The file changed again; nothing was reloaded".into();
                        ide.sync_with_disk(window, cx);
                    }
                    Ok(1) => {
                        let text = editor.read(cx).value();
                        let tab = &mut ide.tabs[index];
                        match tab.document.overwrite_seen(&found, &text) {
                            Ok(true) => {
                                tab.dirty = false;
                                tab.declined = None;
                                ide.status = "Saved over the outside change".into();
                                // Saving includes compiling.
                                ide.refresh_tree(cx);
                                ide.check(index, cx);
                            }
                            // The user has not seen this version: ask again.
                            Ok(false) => ide.sync_with_disk(window, cx),
                            Err(error) => {
                                tab.declined = Some(found.text);
                                ide.report(format!("Cannot save: {error}"), cx);
                            }
                        }
                    }
                    _ => {
                        ide.tabs[index].declined = Some(found.text);
                        ide.status = "Kept your version; nothing was written".into();
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Writes one tab to disk. Returns `false` when nothing was written, after
    /// reporting why or asking about an outside change.
    pub fn write_tab(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(tab) = self.tabs.get_mut(index) else {
            return false;
        };
        if let DiskState::Changed(found) = tab.document.disk_state() {
            if tab.document.is_edited(&tab.editor.read(cx).value()) {
                self.ask_about_change(index, found, window, cx);
            } else {
                // Nothing to save: take the outside version.
                let name = file_name(&found.path);
                self.load_version(index, found, window, cx);
                self.status = format!("Reloaded {name}: it changed outside the IDE").into();
            }
            return false;
        }
        let text = tab.editor.read(cx).value();
        match tab.document.save(&text) {
            Ok(()) => {
                tab.dirty = false;
                tab.declined = None;
                cx.notify();
                true
            }
            Err(error) => {
                let name = file_name(&tab.document.path);
                self.report(format!("Cannot save {name}: {error}"), cx);
                false
            }
        }
    }

    pub fn write_all(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let dirty: Vec<usize> = (0..self.tabs.len())
            .filter(|&index| self.tabs[index].dirty)
            .collect();
        dirty
            .into_iter()
            .all(|index| self.write_tab(index, window, cx))
    }

    /// Like `write_all`, for commands that did not ask about each file: a file
    /// deleted outside the IDE stays deleted unless it was edited.
    pub fn write_edited(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let edited: Vec<usize> = (0..self.tabs.len())
            .filter(|&index| self.tabs[index].dirty && !self.is_untouched_deletion(index, cx))
            .collect();
        edited
            .into_iter()
            .all(|index| self.write_tab(index, window, cx))
    }

    pub fn is_untouched_deletion(&self, index: usize, cx: &App) -> bool {
        self.tabs.get(index).is_some_and(|tab| {
            tab.document
                .is_untouched_deletion(&tab.editor.read(cx).value())
        })
    }

    pub fn close_tab(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(tab) = self.tabs.get(index) else {
            return;
        };
        if !tab.dirty {
            self.remove_tab(index, window, cx);
            return;
        }
        let editor = tab.editor.clone();
        let answer = window.prompt(
            PromptLevel::Warning,
            &format!("Save changes to {}?", file_name(&tab.document.path)),
            None,
            &["Save", "Discard", "Cancel"],
            cx,
        );
        cx.spawn_in(window, async move |ide, cx| {
            let Ok(choice) = answer.await else { return };
            let _ = ide.update_in(cx, |ide, window, cx| {
                // Tabs may have moved while the prompt was open.
                let Some(index) = ide.tabs.iter().position(|tab| tab.editor == editor) else {
                    return;
                };
                if choice == 1 || (choice == 0 && ide.write_tab(index, window, cx)) {
                    ide.remove_tab(index, window, cx);
                }
            });
        })
        .detach();
    }

    /// Returns whether the window may close now; otherwise asks first.
    pub fn confirm_exit(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let unsaved = self.tabs.iter().filter(|tab| tab.dirty).count();
        if unsaved == 0 {
            self.program = None;
            return true;
        }
        let answer = window.prompt(
            PromptLevel::Warning,
            &format!("Save changes to {unsaved} file(s) before closing?"),
            None,
            &["Save all", "Discard", "Cancel"],
            cx,
        );
        cx.spawn_in(window, async move |ide, cx| {
            let Ok(choice) = answer.await else { return };
            let _ = ide.update_in(cx, |ide, window, cx| {
                if choice == 1 || (choice == 0 && ide.write_all(window, cx)) {
                    ide.program = None;
                    window.remove_window();
                }
            });
        })
        .detach();
        false
    }

    pub fn rename_entry(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(from) = self
            .selected_path(cx)
            .filter(|path| !project::same_path(path, &self.project))
        else {
            return self.report("Select a file or folder to rename.", cx);
        };
        let folder = from
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or_else(|| self.project.clone());
        let name = file_name(&from);
        self.ask_new_path(folder, &name, window, cx, move |ide, to, _, cx| {
            let chosen = to;
            let to = project::rename_target(&from, &chosen);
            let kept = (to != chosen).then(|| {
                let extension = to.extension().unwrap_or_default().to_string_lossy();
                format!("Kept the .{extension} extension. Type a new one to change it.")
            });
            if to == from {
                if let Some(message) = kept {
                    ide.report(message, cx);
                }
                return;
            }
            match project::rename(&from, &to) {
                Ok(()) => {
                    for tab in &mut ide.tabs {
                        if let Some(path) = project::moved_path(&tab.document.path, &from, &to) {
                            tab.document.path = path;
                        }
                    }
                    ide.refresh_tree(cx);
                    if let Some(message) = kept {
                        ide.report(message, cx);
                    }
                }
                Err(error) => ide.report(format!("Cannot rename: {error}"), cx),
            }
        });
    }

    pub fn delete_entry(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(path) = self
            .selected_path(cx)
            .filter(|path| !project::same_path(path, &self.project))
        else {
            return self.report("Select a file or folder to delete.", cx);
        };
        let unsaved = self
            .tabs
            .iter()
            .any(|tab| tab.dirty && project::relative_to(&tab.document.path, &path).is_some());
        let detail = if unsaved {
            "It has unsaved changes that will be lost. The saved version goes to the recycle bin."
        } else {
            "It will be moved to the recycle bin."
        };
        let answer = window.prompt(
            PromptLevel::Warning,
            &format!("Delete {}?", file_name(&path)),
            Some(detail),
            &["Delete", "Cancel"],
            cx,
        );
        cx.spawn_in(window, async move |ide, cx| {
            if !matches!(answer.await, Ok(0)) {
                return;
            }
            let _ =
                ide.update_in(cx, |ide, window, cx| match project::delete(&path) {
                    Ok(()) => {
                        while let Some(index) = ide.tabs.iter().position(|tab| {
                            project::relative_to(&tab.document.path, &path).is_some()
                        }) {
                            ide.remove_tab(index, window, cx);
                        }
                        ide.refresh_tree(cx);
                    }
                    Err(error) => ide.report(format!("Cannot delete: {error}"), cx),
                });
        })
        .detach();
    }
}
