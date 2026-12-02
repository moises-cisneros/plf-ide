//! Commands and their keyboard shortcuts.

use gpui_kit::*;

gpui_kit::actions!(
    plf,
    [
        NewFile,
        NewFolder,
        NewProject,
        OpenFile,
        OpenFolder,
        Save,
        SaveAll,
        CloseTab,
        NextTab,
        RenameEntry,
        DeleteEntry,
        Run,
        Stop,
        Format,
        ShowHelp
    ]
);

/// Shortcut table, shared by the key bindings and the help text.
pub const SHORTCUTS: &[(&str, &str)] = &[
    ("Ctrl+S", "Save and compile"),
    ("Ctrl+Shift+S", "Save all"),
    ("F5", "Run"),
    ("Shift+F5", "Stop"),
    ("Ctrl+Shift+F", "Format code"),
    ("Ctrl+N", "New file"),
    ("Ctrl+Shift+N", "New project"),
    ("Ctrl+O", "Open file"),
    ("Ctrl+Shift+O", "Open folder"),
    ("Ctrl+W", "Close tab"),
    ("Ctrl+Tab", "Next tab"),
    ("F2", "Rename selected file"),
    ("Ctrl+Shift+Delete", "Delete selected file"),
    ("Ctrl+F", "Find in file"),
    ("Ctrl+Z / Ctrl+Y", "Undo / redo"),
    ("F1", "Show shortcuts"),
];

pub fn bind_keys(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("ctrl-s", Save, None),
        KeyBinding::new("ctrl-shift-s", SaveAll, None),
        KeyBinding::new("f5", Run, None),
        KeyBinding::new("shift-f5", Stop, None),
        KeyBinding::new("ctrl-shift-f", Format, None),
        KeyBinding::new("ctrl-n", NewFile, None),
        KeyBinding::new("ctrl-shift-n", NewProject, None),
        KeyBinding::new("ctrl-o", OpenFile, None),
        KeyBinding::new("ctrl-shift-o", OpenFolder, None),
        KeyBinding::new("ctrl-w", CloseTab, None),
        KeyBinding::new("ctrl-tab", NextTab, None),
        KeyBinding::new("f2", RenameEntry, None),
        KeyBinding::new("ctrl-shift-delete", DeleteEntry, None),
        KeyBinding::new("f1", ShowHelp, None),
    ]);
}
