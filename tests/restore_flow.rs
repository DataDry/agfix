//! Integration tests for unpatch (Task 7).

use std::sync::Mutex;

static ENV_LOCK: Mutex<()> = Mutex::new(());

fn setup_home(name: &str) -> std::path::PathBuf {
    let home = std::env::temp_dir().join(format!("agfix-ut-{name}"));
    let _ = std::fs::remove_dir_all(&home);
    std::fs::create_dir_all(&home).unwrap();
    unsafe { std::env::set_var("AGFIX_HOME", &home) };
    home
}

fn fixture_bytes() -> Vec<u8> {
    let mut v = vec![0xABu8; 4096];
    v.extend_from_slice(b"\x00ineligible\x00payload");
    v.extend_from_slice(b"\x00ineligible_tiers\x00more");
    v
}

#[test]
fn unpatch_restores_original_and_logs() {
    let _g = ENV_LOCK.lock().unwrap();
    let home = setup_home("up");
    let target = home.join("agy.exe");
    let original = fixture_bytes();
    std::fs::write(&target, &original).unwrap();

    agfix::apply::run_patch(&target, false).unwrap();
    let msg = agfix::restore::run_unpatch(&target).unwrap();
    assert!(msg.to_lowercase().contains("restored") || msg.to_lowercase().contains("original"), "msg: {msg}");

    assert_eq!(std::fs::read(&target).unwrap(), original, "bytes must be restored exactly");

    let entries = agfix::journal::read_all();
    assert!(entries.iter().any(|e| e.action == "unpatch"), "journal must log unpatch: {entries:?}");

    unsafe { std::env::remove_var("AGFIX_HOME") };
    let _ = std::fs::remove_dir_all(&home);
}

#[test]
fn unpatch_refuses_when_file_changed_externally() {
    let _g = ENV_LOCK.lock().unwrap();
    let home = setup_home("up2");
    let target = home.join("agy.exe");
    std::fs::write(&target, fixture_bytes()).unwrap();
    agfix::apply::run_patch(&target, false).unwrap();

    // doctor the file
    let mut data = std::fs::read(&target).unwrap();
    data.push(0xFF);
    std::fs::write(&target, &data).unwrap();

    let err = agfix::restore::run_unpatch(&target).unwrap_err();
    assert!(err.to_lowercase().contains("changed") || err.to_lowercase().contains("refus"), "err: {err}");

    unsafe { std::env::remove_var("AGFIX_HOME") };
    let _ = std::fs::remove_dir_all(&home);
}

#[test]
fn unpatch_without_backup_errors() {
    let _g = ENV_LOCK.lock().unwrap();
    let home = setup_home("up3");
    let target = home.join("agy.exe");
    std::fs::write(&target, fixture_bytes()).unwrap();
    let err = agfix::restore::run_unpatch(&target).unwrap_err();
    assert!(err.to_lowercase().contains("backup") || err.to_lowercase().contains("no "), "err: {err}");
    unsafe { std::env::remove_var("AGFIX_HOME") };
    let _ = std::fs::remove_dir_all(&home);
}
