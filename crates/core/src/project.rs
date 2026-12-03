//! Documents on disk and project folder management.

use std::env;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use crate::language::{default_language, language_for};

const SKIPPED_FOLDERS: &[&str] = &["target", "dist", "dist-newstyle", "node_modules", "build"];
const MAX_DEPTH: usize = 8;
const MAX_ENTRIES: usize = 3000;
const BOM: char = '\u{feff}';

/// An open text file. The editor always works with `\n`; the original line
/// ending and byte order mark are restored on save.
#[derive(Debug, Clone)]
pub struct Document {
    pub path: PathBuf,
    pub text: String,
    crlf: bool,
    bom: bool,
    /// File content as last read or written, to notice outside changes.
    raw: String,
}

/// The file on disk compared with what the document last read or wrote.
#[derive(Debug)]
pub enum DiskState {
    Unchanged,
    /// Another program changed the file; holds its current version.
    Changed(Document),
    Missing,
    /// The file exists but cannot be read as UTF-8 text.
    Unreadable(io::Error),
}

/// What an open tab should do about the state of its file.
#[derive(Debug)]
pub enum SyncAction {
    Nothing,
    /// Nothing would be lost: show the version on disk.
    Reload(Document),
    /// Both sides changed: only the user can choose.
    Ask(Document),
    /// The editor holds the only copy left.
    KeepAsUnsaved,
    Warn(io::Error),
}

pub fn sync_action(state: DiskState, dirty: bool) -> SyncAction {
    match state {
        DiskState::Unchanged => SyncAction::Nothing,
        DiskState::Changed(found) if dirty => SyncAction::Ask(found),
        DiskState::Changed(found) => SyncAction::Reload(found),
        DiskState::Missing => SyncAction::KeepAsUnsaved,
        DiskState::Unreadable(error) => SyncAction::Warn(error),
    }
}

impl Document {
    /// Fails for files that are not valid UTF-8, so they are never corrupted.
    pub fn open(path: &Path) -> io::Result<Self> {
        Ok(Self::parse(path, fs::read_to_string(path)?))
    }

    fn parse(path: &Path, raw: String) -> Self {
        let bom = raw.starts_with(BOM);
        let body = raw.strip_prefix(BOM).unwrap_or(&raw);
        let crlf = body.contains("\r\n");
        Self {
            path: path.to_path_buf(),
            text: body.replace("\r\n", "\n"),
            crlf,
            bom,
            raw,
        }
    }

    pub fn disk_state(&self) -> DiskState {
        match fs::read_to_string(&self.path) {
            Ok(raw) if raw == self.raw => DiskState::Unchanged,
            Ok(raw) => DiskState::Changed(Self::parse(&self.path, raw)),
            Err(error) if error.kind() == io::ErrorKind::NotFound => DiskState::Missing,
            Err(error) => DiskState::Unreadable(error),
        }
    }

    /// Whether closing an editor holding `text` would lose work. A deleted
    /// file leaves the editor with the only copy.
    pub fn has_unsaved_changes(&self, text: &str) -> bool {
        text != self.text || matches!(self.path.try_exists(), Ok(false))
    }

    /// Whether `text` holds work of the user's. Unlike
    /// `has_unsaved_changes`, deleting the file does not make it edited.
    pub fn is_edited(&self, text: &str) -> bool {
        text != self.text
    }

    /// The file was deleted and `text` is still what it held: writing it
    /// would only undo the deletion, so it needs an explicit save.
    pub fn is_untouched_deletion(&self, text: &str) -> bool {
        text == self.text && matches!(self.path.try_exists(), Ok(false))
    }

    /// Overwrites after the user was shown `seen`. Returns `false`, writing
    /// nothing, when the file has since become something they have not seen.
    pub fn overwrite_seen(&mut self, seen: &Document, text: &str) -> io::Result<bool> {
        match self.disk_state() {
            DiskState::Changed(current) if current.raw != seen.raw => return Ok(false),
            DiskState::Unreadable(error) => return Err(error),
            _ => {}
        }
        self.overwrite(text).map(|()| true)
    }

    /// Fails, writing nothing, when another program changed the file. A
    /// deleted file is created again.
    pub fn save(&mut self, text: &str) -> io::Result<()> {
        match self.disk_state() {
            DiskState::Unchanged | DiskState::Missing => self.overwrite(text),
            DiskState::Changed(_) => Err(io::Error::other("the file changed outside the IDE")),
            DiskState::Unreadable(error) => Err(error),
        }
    }

    /// Saves even over an outside change; only after the user chose to.
    pub fn overwrite(&mut self, text: &str) -> io::Result<()> {
        let normalized = text.replace("\r\n", "\n");
        let mut bytes = String::new();
        if self.bom {
            bytes.push(BOM);
        }
        if self.crlf {
            bytes.push_str(&normalized.replace('\n', "\r\n"));
        } else {
            bytes.push_str(&normalized);
        }
        write_atomically(&self.path, bytes.as_bytes())?;
        self.text = normalized;
        self.raw = bytes;
        Ok(())
    }
}

/// Writes through a temporary sibling so a failed save keeps the old file.
fn write_atomically(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    name.push(".plf-tmp");
    let temporary = path.with_file_name(name);
    fs::write(&temporary, bytes)?;
    fs::rename(&temporary, path).inspect_err(|_| {
        let _ = fs::remove_file(&temporary);
    })
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub path: PathBuf,
    pub name: String,
    pub is_dir: bool,
    pub children: Vec<Entry>,
}

/// Lists a project: folders first, hidden and build folders omitted. The
/// listing is bounded so opening a huge folder cannot freeze the IDE.
pub fn list_tree(root: &Path) -> io::Result<Vec<Entry>> {
    let mut remaining = MAX_ENTRIES;
    list_folder(root, 0, &mut remaining)
}

fn list_folder(folder: &Path, depth: usize, remaining: &mut usize) -> io::Result<Vec<Entry>> {
    let mut listed = Vec::new();
    for item in fs::read_dir(folder)? {
        let item = item?;
        let name = item.file_name().to_string_lossy().into_owned();
        let is_dir = item.file_type()?.is_dir();
        if name.starts_with('.') || (is_dir && SKIPPED_FOLDERS.contains(&name.as_str())) {
            continue;
        }
        listed.push(Entry {
            path: item.path(),
            name,
            is_dir,
            children: Vec::new(),
        });
    }
    listed.sort_by_cached_key(|entry| (!entry.is_dir, entry.name.to_lowercase()));
    listed.truncate(*remaining);
    *remaining -= listed.len();

    for entry in &mut listed {
        if entry.is_dir && depth < MAX_DEPTH {
            // An unreadable subfolder is shown empty instead of hiding the rest.
            entry.children = list_folder(&entry.path, depth + 1, remaining).unwrap_or_default();
        }
    }
    Ok(listed)
}

/// Creates a file without overwriting. Source files start with the language
/// template (a "hello world" `main`).
pub fn create_file(path: &Path) -> io::Result<()> {
    let content = language_for(path).map_or("", |language| language.new_file_content());
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)?;
    io::Write::write_all(&mut file, content.as_bytes())
}

/// Creates (or adopts) a project folder and returns its entry file. An
/// existing entry file is kept untouched.
pub fn create_project(folder: &Path) -> io::Result<PathBuf> {
    fs::create_dir_all(folder)?;
    let entry = folder.join(default_language().entry_file());
    match create_file(&entry) {
        Err(error) if error.kind() != io::ErrorKind::AlreadyExists => Err(error),
        _ => Ok(entry),
    }
}

pub fn create_folder(path: &Path) -> io::Result<()> {
    if path.exists() {
        return Err(already_exists(path));
    }
    fs::create_dir_all(path)
}

/// The destination of a rename: a file keeps its extension when the new name
/// has none, so `Main.hs` renamed to `Greeting` can still be compiled.
pub fn rename_target(from: &Path, to: &Path) -> PathBuf {
    match from.extension() {
        Some(extension) if from.is_file() && to.extension().is_none() => {
            to.with_extension(extension)
        }
        _ => to.to_path_buf(),
    }
}

pub fn rename(from: &Path, to: &Path) -> io::Result<()> {
    let only_case_changes =
        from.to_string_lossy().to_lowercase() == to.to_string_lossy().to_lowercase();
    if to.exists() && !only_case_changes {
        return Err(already_exists(to));
    }
    fs::rename(from, to)
}

/// Moves a file or folder to the recycle bin.
pub fn delete(path: &Path) -> io::Result<()> {
    trash::delete(path).map_err(io::Error::other)
}

/// The part of `path` below `folder`, comparing names as the file system does
/// (ignoring case on Windows).
pub fn relative_to(path: &Path, folder: &Path) -> Option<PathBuf> {
    let mut parts = path.components();
    for expected in folder.components() {
        let part = parts.next()?;
        let same = if cfg!(windows) {
            part.as_os_str().to_string_lossy().to_lowercase()
                == expected.as_os_str().to_string_lossy().to_lowercase()
        } else {
            part == expected
        };
        if !same {
            return None;
        }
    }
    Some(parts.as_path().to_path_buf())
}

/// Where `path` lives after `from` was renamed to `to`; `None` if unaffected.
pub fn moved_path(path: &Path, from: &Path, to: &Path) -> Option<PathBuf> {
    let rest = relative_to(path, from)?;
    Some(if rest.as_os_str().is_empty() {
        to.to_path_buf()
    } else {
        to.join(rest)
    })
}

pub fn same_path(first: &Path, second: &Path) -> bool {
    relative_to(first, second).is_some_and(|rest| rest.as_os_str().is_empty())
}

fn already_exists(path: &Path) -> io::Error {
    io::Error::new(
        io::ErrorKind::AlreadyExists,
        format!("{} already exists", path.display()),
    )
}

/// Per-user folder for settings, tools and build output.
pub fn data_dir() -> Option<PathBuf> {
    env::var_os("LOCALAPPDATA")
        .map(|base| PathBuf::from(base).join("plf-ide"))
        .or_else(|| env::var_os("HOME").map(|home| PathBuf::from(home).join(".plf-ide")))
}

/// The project that was open last time, if its folder still exists.
pub fn last_project(settings_dir: &Path) -> Option<PathBuf> {
    let saved = fs::read_to_string(settings_dir.join("last-project.txt")).ok()?;
    let folder = PathBuf::from(saved.trim());
    folder.is_dir().then_some(folder)
}

pub fn remember_project(settings_dir: &Path, project: &Path) -> io::Result<()> {
    fs::create_dir_all(settings_dir)?;
    fs::write(
        settings_dir.join("last-project.txt"),
        project.to_string_lossy().as_bytes(),
    )
}

/// The starter project offered on first launch.
pub fn default_project_dir() -> PathBuf {
    let home = env::var_os("USERPROFILE")
        .or_else(|| env::var_os("HOME"))
        .map(PathBuf::from)
        .unwrap_or_else(env::temp_dir);
    home.join("PLF-Projects").join("hello-world")
}
