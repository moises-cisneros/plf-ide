//! Files changed by another program while they are open.

use std::fs;

use plf_core::project::{moved_path, rename_target, sync_action, DiskState, Document, SyncAction};

#[test]
fn saving_never_overwrites_an_outside_change() {
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("Main.hs");
    fs::write(&path, "main = pure ()\n").unwrap();
    let mut document = Document::open(&path).unwrap();
    fs::write(&path, "-- edited outside\n").unwrap();

    let saved = document.save("-- edited in the IDE\n");

    assert!(saved.is_err());
    assert_eq!(fs::read_to_string(&path).unwrap(), "-- edited outside\n");
    assert_eq!(document.text, "main = pure ()\n");
}

fn opened(text: &str) -> (tempfile::TempDir, Document) {
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("Main.hs");
    fs::write(&path, text).unwrap();
    let document = Document::open(&path).unwrap();
    (root, document)
}

#[test]
fn saving_twice_without_outside_changes_works_and_keeps_the_format() {
    let (_root, mut document) = opened("\u{feff}a\r\nb\r\n");

    document.save("a\nc\n").unwrap();
    document.save("a\nd\n").unwrap();

    let written = fs::read_to_string(&document.path).unwrap();
    assert_eq!(written, "\u{feff}a\r\nd\r\n");
    assert!(matches!(document.disk_state(), DiskState::Unchanged));
}

#[test]
fn a_clean_tab_reloads_and_a_dirty_tab_asks() {
    let (_root, document) = opened("old\n");
    fs::write(&document.path, "new\n").unwrap();

    let clean = sync_action(document.disk_state(), false);
    let dirty = sync_action(document.disk_state(), true);

    assert!(matches!(clean, SyncAction::Reload(found) if found.text == "new\n"));
    assert!(matches!(dirty, SyncAction::Ask(found) if found.text == "new\n"));
}

#[test]
fn overwriting_is_explicit() {
    let (_root, mut document) = opened("old\n");
    fs::write(&document.path, "outside\n").unwrap();

    document.overwrite("mine\n").unwrap();

    assert_eq!(fs::read_to_string(&document.path).unwrap(), "mine\n");
}

#[test]
fn a_deleted_file_is_kept_as_unsaved_and_can_be_saved_again() {
    let (_root, mut document) = opened("only copy\n");
    fs::remove_file(&document.path).unwrap();

    let action = sync_action(document.disk_state(), false);
    document.save("only copy\n").unwrap();

    assert!(matches!(action, SyncAction::KeepAsUnsaved));
    assert_eq!(fs::read_to_string(&document.path).unwrap(), "only copy\n");
}

#[test]
fn a_file_that_stops_being_text_is_not_overwritten() {
    let (_root, mut document) = opened("text\n");
    fs::write(&document.path, [0xff, 0xfe, 0x00]).unwrap();

    assert!(matches!(
        sync_action(document.disk_state(), false),
        SyncAction::Warn(_)
    ));
    assert!(document.save("text\n").is_err());
    assert_eq!(fs::read(&document.path).unwrap(), [0xff, 0xfe, 0x00]);
}

#[test]
fn a_deleted_file_stays_unsaved_even_with_the_original_text() {
    let (_root, document) = opened("only copy\n");
    assert!(!document.has_unsaved_changes("only copy\n"));
    assert!(document.has_unsaved_changes("edited\n"));

    fs::remove_file(&document.path).unwrap();

    assert!(document.has_unsaved_changes("only copy\n"));
}

#[test]
fn a_chosen_overwrite_applies_only_to_versions_the_user_has_seen() {
    let (_root, mut document) = opened("old\n");
    fs::write(&document.path, "seen\n").unwrap();
    let DiskState::Changed(seen) = document.disk_state() else {
        panic!("expected a change");
    };

    fs::write(&document.path, "newer\n").unwrap();
    assert!(!document.overwrite_seen(&seen, "mine\n").unwrap());
    assert_eq!(fs::read_to_string(&document.path).unwrap(), "newer\n");

    for current in [Some("seen\n"), Some("old\n"), None] {
        match current {
            Some(text) => fs::write(&document.path, text).unwrap(),
            None => fs::remove_file(&document.path).unwrap(),
        }
        let mut chosen = document.clone();
        assert!(chosen.overwrite_seen(&seen, "mine\n").unwrap());
        assert_eq!(fs::read_to_string(&document.path).unwrap(), "mine\n");
    }
}

#[test]
fn renaming_moves_the_open_files_below_the_renamed_entry() {
    let from = std::path::Path::new("project/old");
    let to = std::path::Path::new("project/new");

    let file = moved_path(&from.join("A.hs"), from, to);
    let itself = moved_path(from, from, to);
    let other = moved_path(std::path::Path::new("project/older/A.hs"), from, to);

    assert_eq!(file, Some(to.join("A.hs")));
    assert_eq!(itself, Some(to.to_path_buf()));
    assert_eq!(other, None);
}

#[test]
fn a_renamed_file_keeps_its_extension_unless_a_new_one_is_given() {
    let (root, document) = opened("text\n");
    let from = &document.path;
    let folder = root.path().join("lib.v1");
    fs::create_dir(&folder).unwrap();

    let bare = rename_target(from, &root.path().join("Greeting"));
    let explicit = rename_target(from, &root.path().join("notes.txt"));
    let directory = rename_target(&folder, &root.path().join("lib"));

    assert_eq!(bare, root.path().join("Greeting.hs"));
    assert_eq!(explicit, root.path().join("notes.txt"));
    assert_eq!(directory, root.path().join("lib"));
}
