//! Scratch build directory naming and cleanup.

use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// Build output lives outside the project, so source folders stay clean.
pub fn check_dir(root: &Path, file: &Path) -> PathBuf {
    let mut hasher = DefaultHasher::new();
    file.hash(&mut hasher);
    root.join(format!("check-{:016x}", hasher.finish()))
}

/// A folder no other run uses, in this window or another one.
pub fn new_run_dir(root: &Path) -> PathBuf {
    static RUNS: AtomicU64 = AtomicU64::new(0);
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_millis())
        .unwrap_or_default();
    let run = RUNS.fetch_add(1, Ordering::Relaxed);
    root.join(format!("run-{stamp}-{}-{run}", std::process::id()))
}

/// Deletes build folders under `root` older than `max_age`.
pub fn remove_old_builds(root: &Path, max_age: Duration) {
    let Ok(folders) = std::fs::read_dir(root) else {
        return;
    };
    for folder in folders.flatten() {
        let old = folder
            .metadata()
            .and_then(|data| data.modified())
            .ok()
            .and_then(|time| time.elapsed().ok())
            .is_some_and(|age| age > max_age);
        if old {
            // Leftovers are retried on the next launch.
            let _ = std::fs::remove_dir_all(folder.path());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::thread;
    use tempfile::tempdir;

    #[test]
    fn check_dir_is_deterministic_and_under_root() {
        let root = Path::new("builds");
        let a = check_dir(root, Path::new("src/Main.hs"));
        let b = check_dir(root, Path::new("src/Main.hs"));
        let c = check_dir(root, Path::new("src/Other.hs"));

        assert_eq!(a, b);
        assert_ne!(a, c);
        assert_eq!(a.parent(), Some(root));
        let name = a.file_name().unwrap().to_str().unwrap();
        assert!(name.starts_with("check-"));
        assert_eq!(name.len(), "check-".len() + 16);
    }

    #[test]
    fn runs_started_at_the_same_moment_get_their_own_folder() {
        let root = Path::new("builds");

        let folders: std::collections::HashSet<_> = (0..100).map(|_| new_run_dir(root)).collect();

        assert_eq!(folders.len(), 100);
    }

    #[test]
    fn remove_old_builds_ignores_missing_root() {
        let temp = tempdir().unwrap();
        remove_old_builds(&temp.path().join("missing"), Duration::from_secs(60));
    }

    #[test]
    fn remove_old_builds_deletes_only_expired_folders() {
        let temp = tempdir().unwrap();
        let old_dir = temp.path().join("run-old");
        fs::create_dir(&old_dir).unwrap();
        fs::write(old_dir.join("out.txt"), b"stale").unwrap();

        thread::sleep(Duration::from_millis(1500));

        let fresh_dir = temp.path().join("run-fresh");
        fs::create_dir(&fresh_dir).unwrap();

        remove_old_builds(temp.path(), Duration::from_millis(1000));

        assert!(!old_dir.exists());
        assert!(fresh_dir.exists());
    }
}
