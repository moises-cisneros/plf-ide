//! Haskell support built on GHC and Ormolu (or Fourmolu).

use std::env;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::AtomicBool;
use std::time::Duration;

use crate::diagnostics::{parse_ghc, Severity};
use crate::language::{parent_of, CheckReport, Language, RunPlan};
use crate::process::capture;

const COMPILE_TIMEOUT: Duration = Duration::from_secs(90);
const FORMAT_TIMEOUT: Duration = Duration::from_secs(20);

const HELLO_WORLD: &str = "main :: IO ()\nmain = putStrLn \"¡Hola, mundo!\"\n";

pub struct Haskell;

impl Language for Haskell {
    fn id(&self) -> &'static str {
        "haskell"
    }

    fn extensions(&self) -> &'static [&'static str] {
        &["hs"]
    }

    fn new_file_content(&self) -> &'static str {
        HELLO_WORLD
    }

    fn entry_file(&self) -> &'static str {
        "Main.hs"
    }

    fn check(
        &self,
        project_root: &Path,
        file: &Path,
        work_dir: &Path,
        cancel: &AtomicBool,
    ) -> CheckReport {
        let source = match fs::read_to_string(file) {
            Ok(source) => source,
            Err(error) => return CheckReport::failure(format!("Cannot read file: {error}")),
        };
        if let Err(error) = fs::create_dir_all(work_dir) {
            return CheckReport::failure(format!("Cannot create build folder: {error}"));
        }

        let mut command = ghc(project_root, file, &source);
        command
            .args(["-fno-code", "-Wall", "-outputdir"])
            .arg(work_dir);
        if !defines_main(&source) {
            // Exercise files without `main` must not fail with GHC-67120.
            command.args(["-main-is", "PlfNoMain.main"]);
        }
        command.arg(file);
        compile(&mut command, cancel)
    }

    fn prepare_run(
        &self,
        project_root: &Path,
        file: &Path,
        expression: &str,
        work_dir: &Path,
        cancel: &AtomicBool,
    ) -> Result<RunPlan, CheckReport> {
        let source = fs::read_to_string(file)
            .map_err(|error| CheckReport::failure(format!("Cannot read file: {error}")))?;
        let expression = expression.trim();
        if expression.is_empty() && !defines_main(&source) {
            return Err(CheckReport::failure(
                "This file has no `main`. Type an expression next to Run, \
                 or add a `main` function.",
            ));
        }

        let (target, module) = prepare_target(file, &source, expression, work_dir)
            .map_err(|error| CheckReport::failure(format!("Cannot prepare the build: {error}")))?;
        let runner = work_dir.join("PlfRunner.hs");
        fs::write(&runner, runner_source(&module, expression))
            .map_err(|error| CheckReport::failure(format!("Cannot prepare the build: {error}")))?;

        let executable = work_dir.join(format!("program{}", env::consts::EXE_SUFFIX));
        let mut command = ghc(project_root, file, &source);
        command
            .args([
                "-O0",
                "--make",
                "-main-is",
                "PlfRunner.plfMain",
                "-outputdir",
            ])
            .arg(work_dir.join("out"))
            .arg("-o")
            .arg(&executable)
            .arg(&runner)
            .arg(&target);
        let report = compile(&mut command, cancel);
        if !report.ok {
            return Err(report);
        }

        let mut program = Command::new(executable);
        program.current_dir(parent_of(file));
        Ok(RunPlan { command: program })
    }

    fn format(&self, file: &Path, source: &str) -> Result<String, String> {
        let formatter = find_formatter().ok_or_else(|| {
            "No formatter found. Run tools/plf-ide/install.ps1 to install Ormolu.".to_string()
        })?;
        let mut command = Command::new(formatter);
        command
            .arg("--stdin-input-file")
            .arg(file)
            .current_dir(parent_of(file));
        let never = AtomicBool::new(false);
        let result = capture(&mut command, Some(source), FORMAT_TIMEOUT, &never)
            .map_err(|error| format!("Formatter failed: {error}"))?;
        if result.status.success() {
            Ok(result.stdout.replace("\r\n", "\n"))
        } else {
            Err(result.stderr.trim().to_string())
        }
    }
}

/// `PLF_GHC` overrides the compiler found on `PATH`.
fn ghc(project_root: &Path, file: &Path, source: &str) -> Command {
    let mut command = Command::new(env::var_os("PLF_GHC").unwrap_or_else(|| "ghc".into()));
    command
        .env("GHC_CHARENC", "UTF-8")
        .args([
            "-fdiagnostics-color=never",
            "-fno-diagnostics-show-caret",
            "-ferror-spans",
        ])
        .arg(include_flag(&parent_of(file)))
        .arg(include_flag(project_root))
        .current_dir(project_root);
    if let Some(root) = module_name(source).and_then(|module| source_root(file, &module)) {
        command.arg(include_flag(&root));
    }
    command
}

/// For `module A.B` stored in `<root>/A/B.hs`, returns `<root>`.
fn source_root(file: &Path, module: &str) -> Option<PathBuf> {
    let mut folder = file.with_extension("");
    for part in module.rsplit('.') {
        if folder.file_name()?.to_str()? != part {
            return None;
        }
        folder.pop();
    }
    Some(folder)
}

fn include_flag(directory: &Path) -> std::ffi::OsString {
    let mut flag = std::ffi::OsString::from("-i");
    flag.push(directory);
    flag
}

fn compile(command: &mut Command, cancel: &AtomicBool) -> CheckReport {
    match capture(command, None, COMPILE_TIMEOUT, cancel) {
        Ok(result) => {
            let raw = format!("{}{}", result.stderr, result.stdout).replace('\r', "");
            let diagnostics = parse_ghc(&raw);
            let ok = result.status.success()
                && diagnostics.iter().all(|d| d.severity != Severity::Error);
            CheckReport {
                ok,
                diagnostics,
                raw: raw.trim().to_string(),
            }
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => CheckReport::failure(
            "GHC was not found. Install it with ghcup, or set PLF_GHC to the compiler path.",
        ),
        Err(error) => CheckReport::failure(format!("Compilation failed: {error}")),
    }
}

/// Chooses the file the runner imports, copying it only when an expression
/// needs the bindings of a file that has no module header.
fn prepare_target(
    file: &Path,
    source: &str,
    expression: &str,
    work_dir: &Path,
) -> io::Result<(PathBuf, String)> {
    fs::create_dir_all(work_dir)?;
    match module_name(source) {
        Some(module) => Ok((file.to_path_buf(), module)),
        None if expression.is_empty() => Ok((file.to_path_buf(), "Main".to_string())),
        None => {
            // A headerless module only exports `main`; a header exports all.
            let copy = work_dir.join("PlfUser.hs");
            fs::write(&copy, add_module_header(source, "PlfUser"))?;
            Ok((copy, "PlfUser".to_string()))
        }
    }
}

/// Entry point that forces UTF-8 and unbuffered output, so accents survive
/// Windows pipes and prompts appear before the program waits for input.
fn runner_source(module: &str, expression: &str) -> String {
    let (import, action) = if expression.is_empty() {
        (
            format!("import qualified {module}"),
            format!("{module}.main"),
        )
    } else {
        (format!("import {module}"), format!("print ({expression})"))
    };
    format!(
        "module PlfRunner (plfMain) where\n\
         import qualified System.IO as PlfIO\n\
         import qualified GHC.IO.Encoding as PlfEncoding\n\
         {import}\n\
         plfMain :: IO ()\n\
         plfMain = do\n\
         \x20 PlfEncoding.setLocaleEncoding PlfIO.utf8\n\
         \x20 mapM_ (`PlfIO.hSetEncoding` PlfIO.utf8) [PlfIO.stdin, PlfIO.stdout, PlfIO.stderr]\n\
         \x20 PlfIO.hSetBuffering PlfIO.stdout PlfIO.NoBuffering\n\
         \x20 PlfIO.hSetBuffering PlfIO.stderr PlfIO.NoBuffering\n\
         \x20 _ <- {action}\n\
         \x20 return ()\n"
    )
}

/// Source with comments blanked out, keeping line structure.
fn without_comments(source: &str) -> String {
    let mut result = String::with_capacity(source.len());
    let mut depth = 0usize;
    let mut in_line = false;
    let mut in_string = false;
    let mut chars = source.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\n' {
            in_line = false;
            in_string = false;
            result.push('\n');
            continue;
        }
        if in_line {
            continue;
        }
        if in_string {
            result.push(c);
            if c == '\\' {
                if let Some(next) = chars.next() {
                    result.push(next);
                }
            } else if c == '"' {
                in_string = false;
            }
            continue;
        }
        match (c, chars.peek()) {
            ('{', Some('-')) => {
                chars.next();
                depth += 1;
            }
            ('-', Some('}')) if depth > 0 => {
                chars.next();
                depth -= 1;
            }
            _ if depth > 0 => {}
            ('-', Some('-')) => in_line = true,
            _ => {
                in_string = c == '"';
                result.push(c);
            }
        }
    }
    result
}

fn defines_main(source: &str) -> bool {
    let code = without_comments(source);
    let lines: Vec<&str> = code.lines().collect();
    // Top-level declarations share the indentation of the first one, which
    // follows the `where` of the module header when there is one.
    let body = match lines.iter().position(|line| line.starts_with("module ")) {
        Some(header) => lines[header..]
            .iter()
            .position(|line| has_word(line, "where"))
            .map_or(lines.len(), |end| header + end + 1),
        None => 0,
    };
    let declarations = &lines[body..];
    let Some(first) = declarations.iter().find(|line| !line.trim().is_empty()) else {
        return false;
    };
    let indent = &first[..first.len() - first.trim_start().len()];
    declarations.iter().any(|line| {
        line.strip_prefix(indent)
            .and_then(|line| line.strip_prefix("main"))
            .is_some_and(|rest| rest.is_empty() || rest.starts_with([' ', '\t', ':', '=']))
    })
}

fn has_word(line: &str, word: &str) -> bool {
    line.split(|c: char| !(c.is_alphanumeric() || c == '_' || c == '\''))
        .any(|part| part == word)
}

fn module_name(source: &str) -> Option<String> {
    without_comments(source).lines().find_map(|line| {
        let rest = line.strip_prefix("module ")?.trim_start();
        let name: String = rest
            .chars()
            .take_while(|c| c.is_alphanumeric() || matches!(c, '.' | '_' | '\''))
            .collect();
        (!name.is_empty()).then_some(name)
    })
}

/// Inserts `module <name> where` before the first import or declaration,
/// after any leading pragmas and comments.
fn add_module_header(source: &str, name: &str) -> String {
    let code = without_comments(source);
    let first_code = code
        .lines()
        .position(|line| !line.trim().is_empty())
        .unwrap_or(0);
    let mut lines: Vec<&str> = source.lines().collect();
    let header = format!("module {name} where");
    lines.insert(first_code.min(lines.len()), &header);
    lines.join("\n") + "\n"
}

/// `PLF_FORMATTER` wins; otherwise Ormolu or Fourmolu is searched in the IDE
/// tool folder, next to the executable and finally on `PATH`.
pub fn find_formatter() -> Option<PathBuf> {
    let names = ["ormolu", "fourmolu"].map(|name| format!("{name}{}", env::consts::EXE_SUFFIX));
    if let Some(path) = env::var_os("PLF_FORMATTER") {
        return Some(PathBuf::from(path));
    }
    let tool_folder = crate::project::data_dir().map(|dir| dir.join("bin"));
    let beside_exe = env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(Path::to_path_buf));
    let path_folders = env::var_os("PATH")
        .map(|path| env::split_paths(&path).collect::<Vec<_>>())
        .unwrap_or_default();
    tool_folder
        .into_iter()
        .chain(beside_exe)
        .chain(path_folders)
        .flat_map(|folder| {
            names
                .iter()
                .map(move |name| folder.join(name))
                .collect::<Vec<_>>()
        })
        .find(|candidate| candidate.is_file())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_main_only_when_it_is_defined() {
        assert!(defines_main("main :: IO ()\nmain = pure ()\n"));
        assert!(!defines_main("-- main = 1\n{-\nmain = 2\n-}\nmainly = 3\n"));
        assert!(!defines_main("f x = x\n  where main = 1\n"));
    }

    #[test]
    fn reads_the_module_name() {
        assert_eq!(module_name("module A.B (f) where\n"), Some("A.B".into()));
        assert_eq!(module_name("-- module X\nf = 1\n"), None);
    }

    #[test]
    fn adds_the_header_after_pragmas_and_comments() {
        let source = "{-# LANGUAGE TupleSections #-}\n-- note\nimport Data.List\n";

        assert_eq!(
            add_module_header(source, "PlfUser"),
            "{-# LANGUAGE TupleSections #-}\n-- note\nmodule PlfUser where\nimport Data.List\n"
        );
    }
}
