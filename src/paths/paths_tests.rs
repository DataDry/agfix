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

#[test]
fn agy_exe_skips_wrapper_install_dir() {
    // After `wrapper-install`, <agfix_home>/bin leads PATH and holds the shim,
    // not the real agy: agy_exe must skip it and find the next candidate.
    let _g = ENV_LOCK.lock().unwrap();
    let home = std::env::temp_dir().join("agfix-test-paths-shimdir");
    let shim_dir = home.join("bin");
    let real_dir = std::env::temp_dir().join("agfix-test-paths-shimdir-real");
    let empty_local = std::env::temp_dir().join("agfix-test-paths-shimdir-local");
    for d in [&home, &shim_dir, &real_dir, &empty_local] {
        let _ = std::fs::remove_dir_all(d);
        std::fs::create_dir_all(d).unwrap();
    }
    std::fs::write(shim_dir.join("agy.exe"), b"shim-not-real").unwrap();
    std::fs::write(real_dir.join("agy.exe"), b"real-agy").unwrap();

    let saved_path = std::env::var_os("PATH");
    let saved_local = std::env::var_os("LOCALAPPDATA");
    unsafe {
        std::env::set_var("AGFIX_HOME", &home);
        // Isolate the %LOCALAPPDATA% fallback so the test passes anywhere.
        std::env::set_var("LOCALAPPDATA", &empty_local);
        std::env::set_var(
            "PATH",
            format!("{};{}", shim_dir.display(), real_dir.display()),
        );
    }
    let found = super::agy_exe();
    unsafe {
        match saved_path {
            Some(p) => std::env::set_var("PATH", p),
            None => std::env::remove_var("PATH"),
        }
        match saved_local {
            Some(l) => std::env::set_var("LOCALAPPDATA", l),
            None => std::env::remove_var("LOCALAPPDATA"),
        }
        std::env::remove_var("AGFIX_HOME");
    }
    for d in [&home, &real_dir, &empty_local] {
        let _ = std::fs::remove_dir_all(d);
    }
    assert_eq!(found, Some(real_dir.join("agy.exe")));
}
