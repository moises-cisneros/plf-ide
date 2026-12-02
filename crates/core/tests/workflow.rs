//! End-to-end behavior against the installed GHC.

use std::fs;
use std::path::Path;
use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant};

use plf_core::process::{RunEvent, RunningProgram};
use plf_core::project::{self, Document};
use plf_core::{language_for, Severity};

fn write(path: &Path, text: &str) {
    fs::write(path, text).unwrap();
}

fn run_to_end(file: &Path, expression: &str, input: &[&str]) -> (String, Option<i32>) {
    let work = tempfile::tempdir().unwrap();
    let language = language_for(file).unwrap();
    let plan = language
        .prepare_run(
            file.parent().unwrap(),
            file,
            expression,
            work.path(),
            &AtomicBool::new(false),
        )
        .unwrap_or_else(|report| panic!("build failed: {}", report.raw));
    let (mut program, events) = RunningProgram::start(plan.command).unwrap();
    for line in input {
        program.send_line(line).unwrap();
    }
    let mut output = String::new();
    loop {
        match events.recv_timeout(Duration::from_secs(30)).unwrap() {
            RunEvent::Output(text) => output.push_str(&text),
            RunEvent::Exited(code) => return (output, code),
        }
    }
}

#[test]
fn new_project_runs_hello_world_with_accents() {
    let root = tempfile::tempdir().unwrap();
    let main = project::create_project(&root.path().join("my project")).unwrap();

    let (output, code) = run_to_end(&main, "", &[]);

    assert_eq!(output, "¡Hola, mundo!\n");
    assert_eq!(code, Some(0));
}

#[test]
fn creating_a_project_keeps_an_existing_main() {
    let root = tempfile::tempdir().unwrap();
    write(&root.path().join("Main.hs"), "main = pure ()\n");

    project::create_project(root.path()).unwrap();

    assert_eq!(
        fs::read_to_string(root.path().join("Main.hs")).unwrap(),
        "main = pure ()\n"
    );
}

#[test]
fn check_reports_type_errors_with_their_position() {
    let root = tempfile::tempdir().unwrap();
    let file = root.path().join("Bad.hs");
    write(&file, "f :: Int -> Int\nf x = x ++ 1\n");
    let work = tempfile::tempdir().unwrap();

    let report = language_for(&file).unwrap().check(
        root.path(),
        &file,
        work.path(),
        &AtomicBool::new(false),
    );

    assert!(!report.ok);
    let error = report
        .diagnostics
        .iter()
        .find(|d| d.severity == Severity::Error)
        .expect("an error");
    assert_eq!((error.line, error.column), (2, 7));
}

#[test]
fn check_accepts_exercise_files_without_main_and_writes_nothing_beside_them() {
    let root = tempfile::tempdir().unwrap();
    let file = root.path().join("Clase.hs");
    write(&file, "doble :: Int -> Int\ndoble x = x * 2\n");
    let work = tempfile::tempdir().unwrap();

    let report = language_for(&file).unwrap().check(
        root.path(),
        &file,
        work.path(),
        &AtomicBool::new(false),
    );

    assert!(report.ok, "{}", report.raw);
    assert_eq!(fs::read_dir(root.path()).unwrap().count(), 1);
}

#[test]
fn evaluates_an_expression_in_a_file_without_header_or_main() {
    let root = tempfile::tempdir().unwrap();
    let file = root.path().join("Clase.hs");
    write(
        &file,
        "import Data.List (sort)\n\nordenar :: [Int] -> [Int]\nordenar = sort\n",
    );

    let (output, _) = run_to_end(&file, "ordenar [3,1,2]", &[]);

    assert_eq!(output, "[1,2,3]\n");
}

#[test]
fn runs_a_module_that_imports_a_sibling_and_reads_input() {
    let root = tempfile::tempdir().unwrap();
    write(
        &root.path().join("Greet.hs"),
        "module Greet where\ngreet n = \"Hola \" ++ n\n",
    );
    let main = root.path().join("Main.hs");
    write(
        &main,
        "import Greet\n\nmain :: IO ()\nmain = do\n  putStr \"Nombre? \"\n  n <- getLine\n  putStrLn (greet n)\n",
    );

    let (output, _) = run_to_end(&main, "", &["José"]);

    assert_eq!(output, "Nombre? Hola José\n");
}

#[test]
fn stop_ends_a_program_that_never_finishes() {
    let root = tempfile::tempdir().unwrap();
    let main = root.path().join("Main.hs");
    write(
        &main,
        "main :: IO ()\nmain = mapM_ print [1 :: Integer ..]\n",
    );
    let work = tempfile::tempdir().unwrap();
    let plan = language_for(&main)
        .unwrap()
        .prepare_run(root.path(), &main, "", work.path(), &AtomicBool::new(false))
        .unwrap();
    let (mut program, events) = RunningProgram::start(plan.command).unwrap();
    events.recv_timeout(Duration::from_secs(30)).unwrap();

    program.stop();

    let started = Instant::now();
    while !matches!(
        events.recv_timeout(Duration::from_secs(10)).unwrap(),
        RunEvent::Exited(_)
    ) {
        assert!(started.elapsed() < Duration::from_secs(20), "did not stop");
    }
}

#[test]
fn document_preserves_windows_line_endings_and_bom() {
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("a.hs");
    write(&path, "\u{feff}a = 1\r\n");

    let mut document = Document::open(&path).unwrap();
    assert_eq!(document.text, "a = 1\n");
    document.save("a = 2\nb = 3\n").unwrap();

    assert_eq!(
        fs::read_to_string(&path).unwrap(),
        "\u{feff}a = 2\r\nb = 3\r\n"
    );
}

#[test]
fn file_operations_never_overwrite() {
    let root = tempfile::tempdir().unwrap();
    let first = root.path().join("A.hs");
    let second = root.path().join("B.hs");
    project::create_file(&first).unwrap();
    project::create_file(&second).unwrap();

    assert!(project::create_file(&first).is_err());
    assert!(project::rename(&first, &second).is_err());
    assert!(project::create_folder(&first).is_err());
}

#[test]
fn tree_lists_folders_first_and_hides_build_output() {
    let root = tempfile::tempdir().unwrap();
    for folder in ["src", ".git", "target"] {
        fs::create_dir(root.path().join(folder)).unwrap();
    }
    write(&root.path().join("Main.hs"), "");
    write(&root.path().join("src").join("A.hs"), "");

    let tree = project::list_tree(root.path()).unwrap();

    let names: Vec<_> = tree.iter().map(|e| e.name.as_str()).collect();
    assert_eq!(names, ["src", "Main.hs"]);
    assert_eq!(tree[0].children[0].name, "A.hs");
}

/// Needs the formatter installed by `install.ps1`.
#[test]
fn formats_haskell_and_reports_syntax_errors() {
    let root = tempfile::tempdir().unwrap();
    let file = root.path().join("Main.hs");
    let language = language_for(&file).unwrap();

    let formatted = language
        .format(&file, "main=do\n      putStrLn   \"¡Hola!\"\n")
        .unwrap();

    assert_eq!(formatted, "main = do\n  putStrLn \"¡Hola!\"\n");
    assert!(language.format(&file, "main = (\n").is_err());
}

#[test]
fn evaluates_an_expression_in_files_that_also_define_main() {
    for header in ["", "module Main where\n", "module Clase where\n"] {
        let root = tempfile::tempdir().unwrap();
        let file = root.path().join("Clase.hs");
        write(
            &file,
            &format!("{header}doble x = x * 2\nmain :: IO ()\nmain = putStrLn \"main\"\n"),
        );

        let (output, _) = run_to_end(&file, "doble 5", &[]);

        assert_eq!(output, "10\n", "header: {header:?}");
    }
}

#[test]
fn builds_hierarchical_modules_from_any_depth() {
    let root = tempfile::tempdir().unwrap();
    let folder = root.path().join("src").join("A");
    fs::create_dir_all(&folder).unwrap();
    write(&folder.join("C.hs"), "module A.C where\nvalor = 7\n");
    let file = folder.join("B.hs");
    write(&file, "module A.B where\nimport A.C\ndoble = valor * 2\n");

    let (output, _) = run_to_end(&file, "doble", &[]);

    assert_eq!(output, "14\n");
}

#[test]
fn runs_a_module_whose_body_is_indented() {
    let root = tempfile::tempdir().unwrap();
    let file = root.path().join("Foo.hs");
    write(
        &file,
        "module Foo where\n  main :: IO ()\n  main = putStrLn \"ok\"\n",
    );

    let (output, _) = run_to_end(&file, "", &[]);

    assert_eq!(output, "ok\n");
}

#[test]
fn a_cancelled_build_stops_the_compiler() {
    let root = tempfile::tempdir().unwrap();
    let main = root.path().join("Main.hs");
    write(&main, "main = pure ()\n");
    let work = tempfile::tempdir().unwrap();

    let report =
        language_for(&main)
            .unwrap()
            .check(root.path(), &main, work.path(), &AtomicBool::new(true));

    assert!(!report.ok);
    assert!(report.raw.contains("cancelled"), "{}", report.raw);
}

#[cfg(windows)]
#[test]
fn paths_match_ignoring_case_and_separators() {
    let tab = Path::new("D:\\Proj\\src\\Main.hs");

    assert!(project::same_path(tab, Path::new("d:/proj/SRC/main.hs")));
    assert_eq!(
        project::relative_to(tab, Path::new("d:\\proj")),
        Some("src\\Main.hs".into())
    );
    assert_eq!(project::relative_to(tab, Path::new("d:\\pro")), None);
}
