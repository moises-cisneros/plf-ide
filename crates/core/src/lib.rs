//! UI-independent logic of the PLF IDE: documents, projects, language tooling.

pub mod builds;
pub mod console;
pub mod diagnostics;
pub mod haskell;
pub mod language;
pub mod process;
pub mod project;

pub use diagnostics::{Diagnostic, Severity};
pub use language::{language_for, CheckReport, Language, RunPlan};
