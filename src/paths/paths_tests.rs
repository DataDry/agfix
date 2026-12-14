//! Unit tests for paths layout. AGFIX_HOME overrides %LOCALAPPDATA%\agfix.

use std::path::PathBuf;

fn with_home<T>(dir: &PathBuf, f: impl FnOnce() -> T) -> T {
    // SAFETY-free approach: we cannot set env per-thread reliably; instead tests
    // run serially via a mutex guard in each test.
    unsafe { std::env::set_var("AGFIX_HOME", dir) };
    let r = f();
    unsafe { std::env::remove_var("AGFIX_HOME") };
    r
}

static ENV_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

#[test]
fn agfix_home_uses_override_and_creates_dirs() {
    let _g = ENV_LOCK.lock().unwrap();
    let tmp = std::env::temp_dir().join("agfix-test-paths-home");
    let _ = std::fs::remove_dir_all(&tmp);
    with_home(&tmp, || {
        assert_eq!(super::agfix_home(), tmp);
        super::ensure_dirs().unwrap();
        assert!(tmp.join("backups").is_dir());
    });
    let _ = std::fs::remove_dir_all(&tmp);
}

#[test]
fn backup_path_layout() {
    let sha = "abc123";
    let p = super::backup_file(sha);
    assert!(p.ends_with(PathBuf::from("backups").join(sha).join("agy.exe.orig")));
}

#[test]
fn journal_path_is_under_home() {
    let _g = ENV_LOCK.lock().unwrap();
    let tmp = std::env::temp_dir().join("agfix-test-paths-journal");
    with_home(&tmp, || {
        assert_eq!(super::journal_path(), tmp.join("journal.jsonl"));
    });
    let _ = std::fs::remove_dir_all(&tmp);
}

#[test]
fn agy_exe_returns_option() {
    // On this machine agy.exe exists; test only asserts the type contract,
    // not a specific value, so it passes anywhere.
    let r: Option<PathBuf> = super::agy_exe();
    if let Some(p) = &r {
        assert!(p.ends_with("agy.exe"));
    }
}
