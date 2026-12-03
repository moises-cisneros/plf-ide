//! End-to-end tests: the real window, headless, driven by shortcuts and dialog
//! answers, against the installed GHC.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use gpui::{Entity, TestAppContext, VisualTestContext};

use crate::ide::Ide;

/// Keeps settings and build output of the tests away from the user's.
fn isolate_settings() {
    static SETTINGS: OnceLock<tempfile::TempDir> = OnceLock::new();
    SETTINGS.get_or_init(|| {
        let folder = tempfile::tempdir().unwrap();
        std::env::set_var("LOCALAPPDATA", folder.path());
        folder
    });
}

struct Window<'a> {
    project: tempfile::TempDir,
    ide: Entity<Ide>,
    cx: &'a mut VisualTestContext,
}

impl Window<'_> {
    fn path(&self, name: &str) -> PathBuf {
        self.project.path().join(name)
    }

    fn press(&mut self, keys: &str) {
        self.cx.simulate_keystrokes(keys);
        self.cx.run_until_parked();
    }

    fn choose_path(&mut self, choose: impl FnOnce(&Path) -> PathBuf) {
        self.cx
            .simulate_new_path_selection(|folder| Some(choose(folder)));
        self.cx.run_until_parked();
    }

    fn console(&mut self) -> String {
        self.ide.read_with(self.cx, |ide, _| ide.console.clone())
    }

    fn active_path(&mut self) -> PathBuf {
        self.ide.read_with(self.cx, |ide, _| {
            ide.active_tab().unwrap().document.path.clone()
        })
    }

    /// Lets timers and real processes advance until `done`.
    fn wait_for(&mut self, what: &str, done: impl Fn(&Ide) -> bool) {
        let started = Instant::now();
        while !self.ide.read_with(self.cx, |ide, _| done(ide)) {
            assert!(
                started.elapsed() < Duration::from_secs(60),
                "timed out waiting for {what}; console:
{}",
                self.console()
            );
            std::thread::sleep(Duration::from_millis(20));
            self.cx.executor().advance_clock(Duration::from_millis(50));
            self.cx.run_until_parked();
        }
    }

    fn type_text(&mut self, text: &str) {
        self.cx.simulate_input(text);
        self.cx.run_until_parked();
    }

    fn answer(&mut self, button: &str) {
        assert!(self.cx.has_pending_prompt(), "no question on screen");
        self.cx.simulate_prompt_answer(button);
        self.cx.run_until_parked();
    }

    /// Leaves the window and comes back, as after editing in another program.
    fn refocus(&mut self) {
        self.cx.deactivate_window();
        self.cx.run_until_parked();
        self.cx.update(|window, _| window.activate_window());
        self.cx.run_until_parked();
    }

    fn editor_text(&mut self) -> String {
        self.ide.read_with(self.cx, |ide, cx| {
            ide.active_tab()
                .unwrap()
                .editor
                .read(cx)
                .value()
                .to_string()
        })
    }

    fn dirty(&mut self) -> bool {
        self.ide
            .read_with(self.cx, |ide, _| ide.active_tab().unwrap().dirty)
    }

    fn run_to_end(&mut self) -> String {
        self.press("f5");
        self.wait_for("the run to finish", |ide| !ide.is_busy());
        self.console()
    }
}

/// Opens the IDE on a new project holding `main` as `Main.hs`.
fn open<'a>(main: &str, cx: &'a mut TestAppContext) -> Window<'a> {
    isolate_settings();
    cx.executor().allow_parking();
    let project = tempfile::tempdir().unwrap();
    fs::write(project.path().join("Main.hs"), main).unwrap();
    cx.update(|cx| {
        gpui_kit::init(cx);
        crate::register_languages();
        crate::actions::bind_keys(cx);
    });
    let folder = project.path().to_path_buf();
    let (ide, cx) = cx.add_window_view(|window, cx| Ide::new(Some(folder), window, cx));
    cx.run_until_parked();
    Window { project, ide, cx }
}

const HELLO: &str = "main :: IO ()
main = putStrLn \"hello e2e\"
";

#[gpui::test]
fn runs_the_open_file(cx: &mut TestAppContext) {
    let mut window = open(HELLO, cx);

    assert!(window.run_to_end().contains("hello e2e"));
}

#[gpui::test]
fn a_file_renamed_without_typing_an_extension_still_runs(cx: &mut TestAppContext) {
    let mut window = open(HELLO, cx);

    window.press("f2");
    window.choose_path(|folder| folder.join("Greeting"));

    assert_eq!(window.active_path(), window.path("Greeting.hs"));
    assert!(window.path("Greeting.hs").is_file());
    assert!(!window.path("Main.hs").exists());
    assert!(window.run_to_end().contains("hello e2e"));
}

fn read(path: &Path) -> String {
    fs::read_to_string(path).unwrap()
}

#[gpui::test]
fn a_renamed_file_is_saved_under_its_new_name(cx: &mut TestAppContext) {
    let mut window = open(HELLO, cx);

    window.press("f2");
    window.choose_path(|folder| folder.join("Greeting.hs"));
    window.type_text("-- edited\n");
    window.press("ctrl-s");

    assert!(read(&window.path("Greeting.hs")).starts_with("-- edited\n"));
    assert!(!window.path("Main.hs").exists());
    assert!(!window.dirty());
}

#[gpui::test]
fn a_new_file_is_created_with_the_template_and_runs(cx: &mut TestAppContext) {
    let mut window = open(HELLO, cx);

    window.press("ctrl-n");
    window.choose_path(|folder| folder.join("Other"));

    assert_eq!(window.active_path(), window.path("Other.hs"));
    assert!(window.run_to_end().contains("Hola"));
}

#[gpui::test]
fn a_deleted_entry_leaves_the_disk_and_closes_its_tab(cx: &mut TestAppContext) {
    let mut window = open(HELLO, cx);

    window.press("ctrl-shift-delete");
    window.answer("Delete");

    assert!(!window.path("Main.hs").exists());
    assert!(window
        .ide
        .read_with(window.cx, |ide, _| ide.tabs.is_empty()));
}

#[gpui::test]
fn a_program_receives_the_typed_input(cx: &mut TestAppContext) {
    let echo = "main :: IO ()\nmain = getLine >>= \\name -> putStrLn (\"hi \" ++ name)\n";
    let mut window = open(echo, cx);

    window.press("f5");
    window.wait_for("the program to start", |ide| ide.program.is_some());
    window.cx.update(|window_handle, cx| {
        window.ide.update(cx, |ide, cx| {
            ide.program_input
                .update(cx, |input, cx| input.set_value("Ada", window_handle, cx));
            ide.send_input(window_handle, cx);
        });
    });
    window.wait_for("the program to finish", |ide| !ide.is_busy());

    assert!(window.console().contains("hi Ada"));
}

#[gpui::test]
fn stop_ends_a_program_that_does_not_finish(cx: &mut TestAppContext) {
    let sleeper = "import Control.Concurrent\nmain :: IO ()\nmain = threadDelay 600000000\n";
    let mut window = open(sleeper, cx);

    window.press("f5");
    window.wait_for("the program to start", |ide| ide.program.is_some());
    window.press("shift-f5");

    assert!(!window.ide.read_with(window.cx, |ide, _| ide.is_busy()));
    assert!(window.console().contains("[Program stopped]"));
}

#[gpui::test]
fn a_clean_tab_reloads_an_outside_change(cx: &mut TestAppContext) {
    let mut window = open(HELLO, cx);

    fs::write(window.path("Main.hs"), "-- outside\n").unwrap();
    window.refocus();

    assert_eq!(window.editor_text(), "-- outside\n");
    assert!(!window.dirty());
}

#[gpui::test]
fn a_dirty_tab_asks_before_losing_either_version(cx: &mut TestAppContext) {
    let mut window = open(HELLO, cx);
    window.type_text("-- mine\n");

    fs::write(window.path("Main.hs"), "-- first\n").unwrap();
    window.refocus();
    window.answer("Cancel");
    assert_eq!(read(&window.path("Main.hs")), "-- first\n");
    assert!(window.editor_text().starts_with("-- mine\n"));

    window.press("ctrl-s");
    window.answer("Overwrite");
    assert!(read(&window.path("Main.hs")).starts_with("-- mine\n"));

    window.type_text("-- more\n");
    fs::write(window.path("Main.hs"), "-- second\n").unwrap();
    window.refocus();
    window.answer("Reload");
    assert_eq!(window.editor_text(), "-- second\n");
    assert!(!window.dirty());
}

#[gpui::test]
fn a_file_deleted_outside_can_be_saved_again(cx: &mut TestAppContext) {
    let mut window = open(HELLO, cx);

    fs::remove_file(window.path("Main.hs")).unwrap();
    window.refocus();
    assert!(window.dirty());
    window.press("ctrl-s");

    assert_eq!(read(&window.path("Main.hs")), HELLO);
}

#[gpui::test]
fn a_new_folder_appears_on_disk_and_in_the_tree(cx: &mut TestAppContext) {
    let mut window = open(HELLO, cx);

    window.cx.update(|handle, cx| {
        window.ide.update(cx, |ide, cx| ide.new_folder(handle, cx));
    });
    window.choose_path(|folder| folder.join("exercises"));

    assert!(window.path("exercises").is_dir());
    assert!(window.ide.read_with(window.cx, |ide, _| {
        ide.entries.iter().any(|entry| entry.name == "exercises")
    }));
}

#[gpui::test]
fn running_or_saving_all_never_restores_a_file_deleted_outside(cx: &mut TestAppContext) {
    let mut window = open(HELLO, cx);
    window.press("ctrl-n");
    window.choose_path(|folder| folder.join("Other"));

    fs::remove_file(window.path("Main.hs")).unwrap();
    window.refocus();
    let output = window.run_to_end();
    window.press("ctrl-shift-s");

    assert!(output.contains("Hola"));
    assert!(!window.path("Main.hs").exists());
}

#[gpui::test]
fn running_a_file_deleted_outside_asks_to_save_it_first(cx: &mut TestAppContext) {
    let mut window = open(HELLO, cx);

    fs::remove_file(window.path("Main.hs")).unwrap();
    window.press("f5");

    assert!(!window.path("Main.hs").exists());
    assert!(window.console().contains("Save it (Ctrl+S) to restore it"));
}

impl Window<'_> {
    fn status(&mut self) -> String {
        self.ide.read_with(self.cx, |ide, _| ide.status.to_string())
    }
}

#[gpui::test]
fn overwriting_an_outside_change_also_compiles(cx: &mut TestAppContext) {
    let mut window = open(HELLO, cx);
    window.type_text("-- mine\n");
    fs::write(window.path("Main.hs"), "-- outside\n").unwrap();

    window.press("ctrl-s");
    window.answer("Overwrite");

    assert!(
        window.status().contains("compiled OK"),
        "{}",
        window.status()
    );
}

#[gpui::test]
fn an_unedited_file_that_comes_back_changed_just_reloads(cx: &mut TestAppContext) {
    let mut window = open(HELLO, cx);
    fs::remove_file(window.path("Main.hs")).unwrap();
    window.refocus();

    fs::write(window.path("Main.hs"), "-- another branch\n").unwrap();
    window.refocus();

    assert!(!window.cx.has_pending_prompt());
    assert_eq!(window.editor_text(), "-- another branch\n");
    assert!(!window.dirty());
}

#[gpui::test]
fn a_check_started_before_a_reload_is_discarded(cx: &mut TestAppContext) {
    let mut window = open(HELLO, cx);
    let file = window.path("Main.hs");

    window.cx.update(|handle, cx| {
        window.ide.update(cx, |ide, cx| {
            ide.save(handle, cx);
            fs::write(&file, "-- outside\n").unwrap();
            ide.sync_with_disk(handle, cx);
        });
    });
    window.cx.run_until_parked();

    assert!(
        window.status().starts_with("Reloaded"),
        "{}",
        window.status()
    );
}

#[gpui::test]
fn keeping_the_extension_on_rename_is_announced(cx: &mut TestAppContext) {
    let mut window = open(HELLO, cx);

    window.press("f2");
    window.choose_path(|folder| folder.join("Main"));
    assert!(
        window.status().contains("Kept the .hs extension"),
        "{}",
        window.status()
    );

    window.press("f2");
    window.choose_path(|folder| folder.join("Greeting"));
    assert!(
        window.status().contains("Kept the .hs extension"),
        "{}",
        window.status()
    );
    assert!(window.path("Greeting.hs").is_file());
}

#[gpui::test]
fn an_edited_file_that_comes_back_changed_still_asks(cx: &mut TestAppContext) {
    let mut window = open(HELLO, cx);
    window.type_text("-- mine\n");
    fs::remove_file(window.path("Main.hs")).unwrap();
    window.refocus();

    fs::write(window.path("Main.hs"), "-- another branch\n").unwrap();
    window.refocus();
    window.answer("Cancel");

    assert!(window.editor_text().starts_with("-- mine\n"));
    assert_eq!(read(&window.path("Main.hs")), "-- another branch\n");
}
