//! The seam every supported language plugs into.
//!
//! Adding Prolog means writing one more [`Language`] implementation and
//! listing it in [`LANGUAGES`]; the UI only talks to this trait.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::AtomicBool;

use crate::diagnostics::Diagnostic;

/// Result of checking a source file without running it.
#[derive(Debug, Clone)]
pub struct CheckReport {
    /// `true` when the toolchain accepted the file (warnings are allowed).
    pub ok: bool,
    pub diagnostics: Vec<Diagnostic>,
    /// Unparsed toolchain output, shown when there is nothing structured.
    pub raw: String,
}

impl CheckReport {
    pub fn failure(message: impl Into<String>) -> Self {
        Self {
            ok: false,
            diagnostics: Vec::new(),
            raw: message.into(),
        }
    }
}

/// A program that is built and ready to be started.
#[derive(Debug)]
pub struct RunPlan {
    pub command: Command,
}

pub trait Language: Send + Sync {
    /// Identifier, also used as the editor highlighter name.
    fn id(&self) -> &'static str;

    fn extensions(&self) -> &'static [&'static str];

    /// Initial content of a newly created source file.
    fn new_file_content(&self) -> &'static str;

    /// Name of the entry file created inside a new project.
    fn entry_file(&self) -> &'static str;

    /// Setting `cancel` stops the compiler.
    fn check(
        &self,
        project_root: &Path,
        file: &Path,
        work_dir: &Path,
        cancel: &AtomicBool,
    ) -> CheckReport;

    /// Builds the program for `file`. With a non-empty `expression` the
    /// program prints that expression instead of running `main`.
    fn prepare_run(
        &self,
        project_root: &Path,
        file: &Path,
        expression: &str,
        work_dir: &Path,
        cancel: &AtomicBool,
    ) -> Result<RunPlan, CheckReport>;

    /// Returns the formatted version of `source`.
    fn format(&self, file: &Path, source: &str) -> Result<String, String>;
}

static LANGUAGES: &[&dyn Language] = &[&crate::haskell::Haskell];

pub fn language_for(file: &Path) -> Option<&'static dyn Language> {
    let extension = file.extension()?.to_str()?.to_ascii_lowercase();
    LANGUAGES
        .iter()
        .copied()
        .find(|language| language.extensions().contains(&extension.as_str()))
}

pub fn default_language() -> &'static dyn Language {
    LANGUAGES[0]
}

/// Absolute directory that holds `file`.
pub(crate) fn parent_of(file: &Path) -> PathBuf {
    file.parent()
        .map(Path::to_path_buf)
        .unwrap_or_else(|| PathBuf::from("."))
}
