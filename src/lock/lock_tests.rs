//! Unit tests for the cross-process patch lock. The lock home is injected
//! explicitly (no AGFIX_HOME env vars): unit tests share one process with
//! paths_tests, which owns the env var, so touching it here would race.

use crate::lock::{acquire_at, with_patch_lock_at};
use std::io::Error;
use std::path::Path;
use std::time::{Duration, UNIX_EPOCH};

fn temp_home(name: &str) -> std::path::PathBuf {
    let home = std::env::temp_dir().join(format!("agfix-lock-{name}"));
    let _ = std::fs::remove_dir_all(&home);
    std::fs::create_dir_all(&home).unwrap();
    home
}

fn lock_path(home: &Path) -> std::path::PathBuf {
    home.join("patch.lock")
}

#[test]
fn acquire_creates_missing_home() {
    // Fresh-machine first run: the home dir does not exist yet; creating the
    // lock file must not fail with os error 3 (review finding). Catches a
    // regression where acquire_at stops ensuring the home directory.
    let home = std::env::temp_dir().join("agfix-lock-fresh-home");
    let _ = std::fs::remove_dir_all(&home);
    assert!(!home.exists());
    let guard = acquire_at(&home, Duration::from_secs(1), Duration::from_secs(60));
    assert!(guard.is_ok(), "lock on a missing home must create it: {guard:?}");
    drop(guard);
    assert!(!lock_path(&home).exists(), "guard drop must remove the lock file");
    let _ = std::fs::remove_dir_all(&home);
}

#[test]
fn second_acquire_times_out_while_lock_held() {
    let home = temp_home("held");
    // Fresh lock file held by "another process".
    std::fs::write(lock_path(&home), b"99999 unix:0").unwrap();
    let err = acquire_at(&home, Duration::from_millis(300), Duration::from_secs(60)).unwrap_err();
    assert!(err.to_string().contains("patch lock held"), "{err}");
    std::fs::remove_file(lock_path(&home)).unwrap();
    let guard = acquire_at(&home, Duration::from_millis(300), Duration::from_secs(60)).unwrap();
    assert!(lock_path(&home).exists(), "lock file must exist while held");
    drop(guard);
    assert!(!lock_path(&home).exists(), "guard drop must remove the lock file");
    let _ = std::fs::remove_dir_all(&home);
}

#[test]
fn stale_lock_is_replaced() {
    let home = temp_home("stale");
    let p = lock_path(&home);
    std::fs::write(&p, b"99999 unix:0").unwrap();
    // Age the mtime far past the stale threshold.
    let f = std::fs::OpenOptions::new().write(true).open(&p).unwrap();
    f.set_modified(UNIX_EPOCH + Duration::from_secs(1_000_000)).unwrap();
    drop(f);
    let guard = acquire_at(&home, Duration::from_secs(1), Duration::from_secs(60));
    assert!(guard.is_ok(), "stale lock must be reclaimed: {guard:?}");
    drop(guard);
    assert!(!p.exists());
    let _ = std::fs::remove_dir_all(&home);
}

#[test]
fn lock_released_after_use_and_on_error() {
    let home = temp_home("released");
    with_patch_lock_at(&home, || Ok::<(), Error>(())).unwrap();
    assert!(!lock_path(&home).exists(), "lock file must be gone after success");
    let err = with_patch_lock_at(&home, || Err::<(), _>(Error::other("boom"))).unwrap_err();
    assert_eq!(err.to_string(), "boom", "inner error must propagate unchanged");
    assert!(!lock_path(&home).exists(), "lock file must be gone after inner error");
    with_patch_lock_at(&home, || Ok::<(), Error>(())).unwrap();
    let _ = std::fs::remove_dir_all(&home);
}
