//! File and project commands, including every unsaved-changes prompt.

use std::path::{Path, PathBuf};

use gpui_kit::*;
use plf_core::project;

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
                if choice == 1 || (choice == 0 && ide.write_all(cx)) {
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

    /// Writes one tab to disk. Returns `false` and reports on failure.
    pub fn write_tab(&mut self, index: usize, cx: &mut Context<Self>) -> bool {
        let Some(tab) = self.tabs.get_mut(index) else {
            return false;
        };
        let text = tab.editor.read(cx).value();
        match tab.document.save(&text) {
            Ok(()) => {
                tab.dirty = false;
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

    pub fn write_all(&mut self, cx: &mut Context<Self>) -> bool {
        let dirty: Vec<usize> = (0..self.tabs.len())
            .filter(|&index| self.tabs[index].dirty)
            .collect();
        dirty.into_iter().all(|index| self.write_tab(index, cx))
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
                if choice == 1 || (choice == 0 && ide.write_tab(index, cx)) {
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
                if choice == 1 || (choice == 0 && ide.write_all(cx)) {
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
            if to == from {
                return;
            }
            match project::rename(&from, &to) {
                Ok(()) => {
                    for tab in &mut ide.tabs {
                        if let Some(rest) = project::relative_to(&tab.document.path, &from) {
                            tab.document.path = if rest.as_os_str().is_empty() {
                                to.clone()
                            } else {
                                to.join(rest)
                            };
                        }
                    }
                    ide.refresh_tree(cx);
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
