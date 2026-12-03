//! Compile on save, run, stop and format.

use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::TryRecvError;
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use gpui_kit::component::highlighter::{Diagnostic as Underline, DiagnosticSeverity};
use gpui_kit::component::input::Position;
use gpui_kit::*;
use plf_core::diagnostics::char_column;
use plf_core::process::{RunEvent, RunningProgram};
use plf_core::project::same_path;
use plf_core::{language_for, CheckReport, Diagnostic, Severity};

use crate::ide::{file_name, Ide, Panel};

fn builds_root() -> PathBuf {
    plf_core::project::data_dir()
        .unwrap_or_else(std::env::temp_dir)
        .join("build")
}

/// Build output lives outside the project, so source folders stay clean.
fn check_dir(file: &Path) -> PathBuf {
    let mut hasher = DefaultHasher::new();
    file.hash(&mut hasher);
    builds_root().join(format!("check-{:016x}", hasher.finish()))
}

fn new_run_dir() -> PathBuf {
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_millis())
        .unwrap_or_default();
    builds_root().join(format!("run-{stamp}"))
}

/// Deletes run folders older than a day. Newer ones may belong to another
/// open window.
pub fn remove_old_builds() {
    let Ok(folders) = std::fs::read_dir(builds_root()) else {
        return;
    };
    for folder in folders.flatten() {
        let old = folder
            .metadata()
            .and_then(|data| data.modified())
            .ok()
            .and_then(|time| time.elapsed().ok())
            .is_some_and(|age| age > Duration::from_secs(24 * 60 * 60));
        if old {
            // Leftovers are retried on the next launch.
            let _ = std::fs::remove_dir_all(folder.path());
        }
    }
}

impl Ide {
    /// Ctrl+S: write the active file and compile it.
    pub fn save(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(index) = self.active else {
            return self.report("Open a file to save it.", cx);
        };
        if self.write_tab(index, window, cx) {
            self.refresh_tree(cx);
            self.check(index, cx);
        }
    }

    pub fn save_all(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.write_all(window, cx) {
            self.refresh_tree(cx);
            if let Some(index) = self.active {
                self.check(index, cx);
            }
        }
    }

    fn check(&mut self, index: usize, cx: &mut Context<Self>) {
        self.next_check_id += 1;
        let id = self.next_check_id;
        let Some(tab) = self.tabs.get_mut(index) else {
            return;
        };
        let file = tab.document.path.clone();
        let Some(language) = language_for(&file) else {
            self.status = format!("Saved {}", file_name(&file)).into();
            return cx.notify();
        };
        tab.check_id = id;
        self.status = format!("Compiling {}...", file_name(&file)).into();
        cx.notify();

        let project = self.project.clone();
        let task = cx.background_executor().spawn(async move {
            let work = check_dir(&file).join(id.to_string());
            let report = language.check(&project, &file, &work, &AtomicBool::new(false));
            // Only scratch output; the next launch removes leftovers.
            let _ = std::fs::remove_dir_all(&work);
            report
        });
        cx.spawn(async move |ide, cx| {
            let report = task.await;
            let _ = ide.update(cx, |ide, cx| ide.show_report(id, report, cx));
        })
        .detach();
    }

    fn show_report(&mut self, id: u64, report: CheckReport, cx: &mut Context<Self>) {
        let Some(index) = self.tabs.iter().position(|tab| tab.check_id == id) else {
            return;
        };
        let errors = report
            .diagnostics
            .iter()
            .filter(|d| d.severity == Severity::Error)
            .count();
        let warnings = report.diagnostics.len() - errors;
        let name = file_name(&self.tabs[index].document.path);
        self.set_diagnostics(index, report.diagnostics, cx);

        if report.ok {
            self.status = format!("{name}: compiled OK, {warnings} warning(s)").into();
            self.panel = if warnings > 0 {
                Panel::Problems
            } else {
                self.panel
            };
        } else if errors > 0 {
            self.status = format!("{name}: {errors} error(s), {warnings} warning(s)").into();
            self.panel = Panel::Problems;
        } else {
            self.report(report.raw, cx);
        }
        cx.notify();
    }

    /// Stores the diagnostics of a tab and underlines those of its file.
    fn set_diagnostics(&mut self, index: usize, found: Vec<Diagnostic>, cx: &mut Context<Self>) {
        let tab = &mut self.tabs[index];
        let source = tab.editor.read(cx).value();
        let underlines: Vec<Underline> = found
            .iter()
            .filter(|d| same_file(&self.project, &d.file, &tab.document.path))
            .map(|d| {
                let start = position(&source, d.line, d.column);
                let end = position(&source, d.end_line, d.end_column);
                let severity = match d.severity {
                    Severity::Error => DiagnosticSeverity::Error,
                    Severity::Warning => DiagnosticSeverity::Warning,
                };
                Underline::new(start..end, verbatim(&d.message)).with_severity(severity)
            })
            .collect();
        tab.editor.update(cx, |editor, cx| {
            let text = editor.text().clone();
            if let Some(set) = editor.diagnostics_mut() {
                set.reset(&text);
                for underline in underlines {
                    set.push(underline);
                }
            }
            cx.notify();
        });
        tab.diagnostics = found;
    }

    /// Opens the file of a problem and places the cursor on it.
    pub fn go_to(&mut self, problem: &Diagnostic, window: &mut Window, cx: &mut Context<Self>) {
        let path = if problem.file.is_absolute() {
            problem.file.clone()
        } else {
            self.project.join(&problem.file)
        };
        let open = self
            .tabs
            .iter()
            .position(|tab| same_file(&self.project, &path, &tab.document.path));
        match open {
            Some(index) => self.activate(index, window, cx),
            None => self.open_file(&path, window, cx),
        }
        if let Some(tab) = self.active_tab() {
            let source = tab.editor.read(cx).value();
            let target = position(&source, problem.line, problem.column);
            tab.editor.update(cx, |editor, cx| {
                editor.set_cursor_position(target, window, cx)
            });
        }
    }

    pub fn is_busy(&self) -> bool {
        self.building || self.program.is_some()
    }

    pub fn run(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.building {
            return;
        }
        let Some(index) = self.active else {
            return self.report("Open a file to run it.", cx);
        };
        let file = self.tabs[index].document.path.clone();
        let Some(language) = language_for(&file) else {
            return self.report("This file type cannot be run.", cx);
        };
        // Outside changes come first, so the editor shows what gets compiled.
        self.sync_with_disk(window, cx);
        if self.tabs.iter().any(|tab| tab.asking) {
            return;
        }
        // Imported modules are read from disk, so everything must be saved.
        if !self.write_all(window, cx) {
            return;
        }

        self.program = None;
        self.building = true;
        self.run_id += 1;
        let id = self.run_id;
        let check_id = {
            self.next_check_id += 1;
            self.tabs[index].check_id = self.next_check_id;
            self.next_check_id
        };
        self.console.clear();
        self.panel = Panel::Console;
        self.status = format!("Building {}...", file_name(&file)).into();
        cx.notify();

        let project = self.project.clone();
        let cancel = Arc::new(AtomicBool::new(false));
        self.cancel = Arc::clone(&cancel);
        let expression = self.expression.read(cx).value().to_string();
        let task = cx.background_executor().spawn(async move {
            let work = new_run_dir();
            // Checking first gives positions that refer to the user's file.
            let report = language.check(&project, &file, &work.join("check"), &cancel);
            let plan = report
                .ok
                .then(|| language.prepare_run(&project, &file, &expression, &work, &cancel));
            if cancel.load(Ordering::Relaxed) {
                // Only scratch output; the next launch removes leftovers.
                let _ = std::fs::remove_dir_all(&work);
            }
            (report, plan)
        });
        cx.spawn(async move |ide, cx| {
            let (report, plan) = task.await;
            let started = ide.update(cx, |ide, cx| {
                // A cancelled build must not touch the state of a newer one.
                if ide.run_id != id {
                    return None;
                }
                ide.building = false;
                let raw = report.raw.clone();
                ide.show_report(check_id, report, cx);
                match plan {
                    None => {
                        ide.append_console(&format!("{raw}\n"));
                        None
                    }
                    Some(Err(failure)) => {
                        ide.report(failure.raw, cx);
                        None
                    }
                    Some(Ok(plan)) => match RunningProgram::start(plan.command) {
                        Ok((program, events)) => {
                            ide.program = Some(program);
                            ide.panel = Panel::Console;
                            ide.status = "Running...".into();
                            cx.notify();
                            Some(events)
                        }
                        Err(error) => {
                            ide.report(format!("Cannot start the program: {error}"), cx);
                            None
                        }
                    },
                }
            });
            let Ok(Some(events)) = started else { return };

            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(30))
                    .await;
                let mut output = String::new();
                let mut exit = None;
                // Bounded per frame so a chatty program keeps the UI alive.
                for _ in 0..256 {
                    match events.try_recv() {
                        Ok(RunEvent::Output(text)) => output.push_str(&text),
                        Ok(RunEvent::Exited(code)) => exit = Some(code),
                        Err(TryRecvError::Empty) => break,
                        Err(TryRecvError::Disconnected) => {
                            exit = exit.or(Some(None));
                            break;
                        }
                    }
                }
                let alive = ide.update(cx, |ide, cx| {
                    if ide.run_id != id {
                        return false;
                    }
                    if !output.is_empty() {
                        ide.append_console(&output);
                        cx.notify();
                    }
                    if let Some(code) = exit {
                        ide.program = None;
                        let end = match code {
                            Some(code) => format!("Program finished with code {code}"),
                            None => "Program stopped".to_string(),
                        };
                        ide.append_console(&format!("\n[{end}]\n"));
                        ide.status = end.into();
                        cx.notify();
                    }
                    exit.is_none()
                });
                if !matches!(alive, Ok(true)) {
                    return;
                }
            }
        })
        .detach();
    }

    pub fn stop(&mut self, cx: &mut Context<Self>) {
        if !self.is_busy() {
            return;
        }
        self.run_id += 1;
        self.cancel.store(true, Ordering::Relaxed);
        self.building = false;
        self.program = None;
        self.append_console("\n[Program stopped]\n");
        self.status = "Stopped".into();
        cx.notify();
    }

    pub fn send_input(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let line = self.program_input.read(cx).value().to_string();
        let Some(program) = self.program.as_mut() else {
            return self.report("No program is waiting for input.", cx);
        };
        match program.send_line(&line) {
            Ok(()) => {
                self.append_console(&format!("{line}\n"));
                self.program_input
                    .update(cx, |input, cx| input.set_value("", window, cx));
                cx.notify();
            }
            Err(error) => self.report(format!("Cannot send input: {error}"), cx),
        }
    }

    pub fn end_input(&mut self, cx: &mut Context<Self>) {
        if let Some(program) = self.program.as_mut() {
            program.close_input();
            cx.notify();
        }
    }

    pub fn format(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(tab) = self.active_tab() else {
            return self.report("Open a file to format it.", cx);
        };
        let file = tab.document.path.clone();
        let editor = tab.editor.clone();
        let Some(language) = language_for(&file) else {
            return self.report("There is no formatter for this file type.", cx);
        };
        let source = editor.read(cx).value();
        self.status = "Formatting...".into();
        cx.notify();

        let input = source.clone();
        let task = cx
            .background_executor()
            .spawn(async move { language.format(&file, &input) });
        cx.spawn_in(window, async move |ide, cx| {
            let result = task.await;
            let _ = ide.update_in(cx, |ide, window, cx| match result {
                Ok(formatted) => {
                    // Typing while the formatter ran wins over its result.
                    if editor.read(cx).value() != source {
                        ide.status = "Not formatted: the file changed meanwhile".into();
                    } else {
                        if formatted != source.as_ref() {
                            editor.update(cx, |editor, cx| {
                                let cursor = editor.cursor_position();
                                editor.replace_all(formatted.clone(), window, cx);
                                editor.set_cursor_position(cursor, window, cx);
                            });
                            if let Some(tab) = ide.tabs.iter_mut().find(|tab| tab.editor == editor)
                            {
                                tab.dirty = tab.document.has_unsaved_changes(&formatted);
                            }
                        }
                        ide.status = "Formatted. Press Ctrl+S to save and compile".into();
                    }
                    cx.notify();
                }
                Err(message) => ide.report(message, cx),
            });
        })
        .detach();
    }
}

/// The hover popup renders Markdown, which would mangle GHC's `quoted' names.
fn verbatim(message: &str) -> String {
    format!("```text\n{message}\n```")
}

/// Editor position of a 1-based GHC line and column.
fn position(source: &str, line: u32, column: u32) -> Position {
    let row = line.saturating_sub(1);
    let text = source.split('\n').nth(row as usize).unwrap_or_default();
    Position::new(row, char_column(text, column))
}

/// GHC may report a path relative to the project.
fn same_file(project: &Path, reported: &Path, open: &Path) -> bool {
    same_path(&project.join(reported), open)
}
