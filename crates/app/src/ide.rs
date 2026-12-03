//! Window state: the open project and its tabs.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::Arc;

use gpui_kit::component::input::{EditorState, InputEvent, InputState, TabSize};
use gpui_kit::component::tree::{TreeEvent, TreeItem, TreeState};
use gpui_kit::*;
use plf_core::console::append_bounded;
use plf_core::process::RunningProgram;
use plf_core::project::{self, Document, Entry, SyncAction};
use plf_core::{language_for, Diagnostic};

const CONSOLE_LIMIT: usize = 100_000;

pub struct Tab {
    pub document: Document,
    pub editor: Entity<EditorState>,
    pub dirty: bool,
    pub diagnostics: Vec<Diagnostic>,
    /// Identifies the latest check, so older results are discarded.
    pub check_id: u64,
    /// Outside version the user chose not to load, so it is not asked again.
    pub declined: Option<String>,
    /// A question about this file is on screen.
    pub asking: bool,
    _changes: Subscription,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Panel {
    Problems,
    Console,
}

pub struct Ide {
    pub project: PathBuf,
    pub entries: Vec<Entry>,
    pub tree: Entity<TreeState>,
    expanded: HashSet<SharedString>,
    pub tabs: Vec<Tab>,
    pub active: Option<usize>,
    pub panel: Panel,
    pub console: String,
    pub console_scroll: ScrollHandle,
    pub status: SharedString,
    pub expression: Entity<InputState>,
    pub program_input: Entity<InputState>,
    pub program: Option<RunningProgram>,
    pub building: bool,
    pub run_id: u64,
    /// Stops the compiler of the build in progress.
    pub cancel: Arc<AtomicBool>,
    pub next_check_id: u64,
    pub focus: FocusHandle,
    _subscriptions: Vec<Subscription>,
}

impl Ide {
    pub fn new(requested: Option<PathBuf>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let tree = cx.new(|cx| TreeState::new(cx));
        let expression = cx
            .new(|cx| InputState::new(window, cx).placeholder("Expression to evaluate (optional)"));
        let program_input =
            cx.new(|cx| InputState::new(window, cx).placeholder("Program input, then press Enter"));
        let subscriptions = vec![
            // Files usually change while another program has the focus.
            cx.observe_window_activation(window, |ide, window, cx| {
                if window.is_window_active() {
                    ide.sync_with_disk(window, cx);
                }
            }),
            cx.subscribe(&tree, |ide, _, event, _| match event {
                TreeEvent::Expanded(id) => {
                    ide.expanded.insert(id.clone());
                }
                TreeEvent::Collapsed(id) => {
                    ide.expanded.remove(id);
                }
            }),
            cx.subscribe_in(&program_input, window, |ide, _, event, window, cx| {
                if matches!(event, InputEvent::PressEnter { .. }) {
                    ide.send_input(window, cx);
                }
            }),
            cx.subscribe_in(&expression, window, |ide, _, event, window, cx| {
                if matches!(event, InputEvent::PressEnter { .. }) {
                    ide.run(window, cx);
                }
            }),
        ];

        let focus = cx.focus_handle();
        focus.focus(window, cx);

        let mut ide = Self {
            project: PathBuf::new(),
            entries: Vec::new(),
            tree,
            expanded: HashSet::new(),
            tabs: Vec::new(),
            active: None,
            panel: Panel::Console,
            console: String::new(),
            console_scroll: ScrollHandle::new(),
            status: "Ready".into(),
            expression,
            program_input,
            program: None,
            building: false,
            run_id: 0,
            cancel: Arc::default(),
            next_check_id: 0,
            focus,
            _subscriptions: subscriptions,
        };
        crate::build::remove_old_builds();
        ide.open_initial_project(requested, window, cx);

        let weak = cx.weak_entity();
        window.on_window_should_close(cx, move |window, cx| {
            weak.update(cx, |ide, cx| ide.confirm_exit(window, cx))
                .unwrap_or(true)
        });
        ide
    }

    /// Opens the requested folder, else the last one, else a starter project
    /// with a "hello world" `Main.hs`.
    fn open_initial_project(
        &mut self,
        requested: Option<PathBuf>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let settings = project::data_dir();
        let folder = requested
            .and_then(|path| std::path::absolute(path).ok())
            .filter(|path| path.is_dir())
            .or_else(|| settings.as_deref().and_then(project::last_project));
        match folder {
            Some(folder) => {
                self.open_project(folder, window, cx);
            }
            None => self.start_project(project::default_project_dir(), window, cx),
        }
    }

    /// Creates a project folder with its entry file and opens both.
    pub fn start_project(&mut self, folder: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        match project::create_project(&folder) {
            Ok(entry) => {
                self.open_project(folder, window, cx);
                self.open_file(&entry, window, cx);
            }
            Err(error) => self.report(format!("Cannot create the project: {error}"), cx),
        }
    }

    pub fn open_project(&mut self, folder: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        self.project = folder;
        self.expanded.clear();
        if let Some(settings) = project::data_dir() {
            // Only a convenience for the next launch.
            let _ = project::remember_project(&settings, &self.project);
        }
        self.refresh_tree(cx);
        window.set_window_title(&format!("PLF IDE - {}", file_name(&self.project)));
        let entry = self.project.join("Main.hs");
        if entry.is_file() {
            self.open_file(&entry, window, cx);
        }
        cx.notify();
    }

    pub fn refresh_tree(&mut self, cx: &mut Context<Self>) {
        match project::list_tree(&self.project) {
            Ok(entries) => self.entries = entries,
            Err(error) => {
                self.entries.clear();
                self.report(format!("Cannot read the project folder: {error}"), cx);
            }
        }
        let items: Vec<TreeItem> = self
            .entries
            .iter()
            .map(|entry| tree_item(entry, &self.expanded))
            .collect();
        self.tree.update(cx, |tree, cx| {
            let selected = tree.selected_item().map(|item| item.id.clone());
            tree.set_items(items, cx);
            if let Some(id) = selected {
                let index = tree.index_of(&id);
                tree.set_selected_index(index, cx);
            }
        });
        cx.notify();
    }

    pub fn open_file(&mut self, path: &Path, window: &mut Window, cx: &mut Context<Self>) {
        let open = |tab: &Tab| project::same_path(&tab.document.path, path);
        if let Some(index) = self.tabs.iter().position(open) {
            self.activate(index, window, cx);
            return;
        }
        let document = match Document::open(path) {
            Ok(document) => document,
            Err(error) => {
                self.report(format!("Cannot open {}: {error}", file_name(path)), cx);
                return;
            }
        };
        let language = language_for(path).map_or("text", |language| language.id());
        let text = document.text.clone();
        let editor = cx.new(|cx| {
            EditorState::new(window, cx)
                .language(language)
                .line_number(true)
                .searchable(true)
                .tab_size(TabSize {
                    tab_size: 2,
                    hard_tabs: false,
                })
                .default_value(text)
        });
        let changes = cx.subscribe(&editor, |ide, editor, event, cx| {
            if matches!(event, InputEvent::Change) {
                if let Some(tab) = ide.tabs.iter_mut().find(|tab| tab.editor == editor) {
                    tab.dirty = tab.document.has_unsaved_changes(&editor.read(cx).value());
                    cx.notify();
                }
            }
        });
        self.tabs.push(Tab {
            document,
            editor,
            dirty: false,
            diagnostics: Vec::new(),
            check_id: 0,
            declined: None,
            asking: false,
            _changes: changes,
        });
        self.activate(self.tabs.len() - 1, window, cx);
    }

    pub fn activate(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(tab) = self.tabs.get(index) {
            self.active = Some(index);
            tab.editor.update(cx, |editor, cx| editor.focus(window, cx));
            cx.notify();
        }
    }

    /// Brings open tabs up to date with files changed by other programs.
    pub fn sync_with_disk(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.refresh_tree(cx);
        for index in 0..self.tabs.len() {
            let tab = &self.tabs[index];
            let name = file_name(&tab.document.path);
            // A tab that is only unsaved because its file vanished can reload.
            let edited = tab.document.is_edited(&tab.editor.read(cx).value());
            match project::sync_action(tab.document.disk_state(), edited) {
                SyncAction::Nothing => {
                    // A file that was deleted may be back.
                    let text = tab.editor.read(cx).value();
                    self.tabs[index].dirty = tab.document.has_unsaved_changes(&text);
                }
                SyncAction::Reload(found) => {
                    self.load_version(index, found, window, cx);
                    self.status = format!("Reloaded {name}: it changed outside the IDE").into();
                }
                SyncAction::Ask(found) => {
                    if tab.declined.as_ref() != Some(&found.text) {
                        self.ask_about_change(index, found, window, cx);
                    }
                }
                SyncAction::KeepAsUnsaved => {
                    let message =
                        format!("{name} was deleted outside the IDE. Save to restore it.");
                    if tab.dirty {
                        self.status = message.into();
                    } else {
                        self.tabs[index].dirty = true;
                        self.report(message, cx);
                    }
                }
                SyncAction::Warn(error) => {
                    self.status = format!("Cannot read {name}: {error}").into();
                }
            }
        }
        cx.notify();
    }

    /// Replaces the content of a tab with the version found on disk.
    pub fn load_version(
        &mut self,
        index: usize,
        found: Document,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(tab) = self.tabs.get_mut(index) else {
            return;
        };
        let text = found.text.clone();
        tab.document = found;
        tab.dirty = false;
        tab.declined = None;
        // A check still running was started for the old content.
        tab.check_id = 0;
        // Positions of old problems no longer match.
        tab.diagnostics.clear();
        tab.editor.update(cx, |editor, cx| {
            let cursor = editor.cursor_position();
            editor.replace_all(text, window, cx);
            editor.set_cursor_position(cursor, window, cx);
            let content = editor.text().clone();
            if let Some(set) = editor.diagnostics_mut() {
                set.reset(&content);
            }
        });
        cx.notify();
    }

    pub fn active_tab(&self) -> Option<&Tab> {
        self.active.and_then(|index| self.tabs.get(index))
    }

    /// Removes a tab without asking; callers handle unsaved changes.
    pub fn remove_tab(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        if index >= self.tabs.len() {
            return;
        }
        self.tabs.remove(index);
        let active = self.active.unwrap_or(0);
        self.active = None;
        if self.tabs.is_empty() {
            self.focus.focus(window, cx);
        } else {
            let next = if active > index { active - 1 } else { active };
            self.activate(next.min(self.tabs.len() - 1), window, cx);
        }
        cx.notify();
    }

    pub fn report(&mut self, message: impl Into<SharedString>, cx: &mut Context<Self>) {
        let message = message.into();
        self.append_console(&format!("{message}\n"));
        self.panel = Panel::Console;
        self.status = message;
        cx.notify();
    }

    pub fn append_console(&mut self, text: &str) {
        append_bounded(&mut self.console, text, CONSOLE_LIMIT);
        self.console_scroll.scroll_to_bottom();
    }
}

fn tree_item(entry: &Entry, expanded: &HashSet<SharedString>) -> TreeItem {
    let id: SharedString = entry.path.to_string_lossy().into_owned().into();
    let open = expanded.contains(&id);
    TreeItem::new(id, entry.name.clone())
        .children(
            entry
                .children
                .iter()
                .map(|child| tree_item(child, expanded)),
        )
        .expanded(open)
}

pub fn file_name(path: &Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.display().to_string())
}
