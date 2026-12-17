//! Integration tests for the `clean` command (Task 2).

use std::path::{Path, PathBuf};
use std::sync::Mutex;

static ENV_LOCK: Mutex<()> = Mutex::new(());

fn fixture_bytes() -> Vec<u8> {
    let mut v = vec![0xABu8; 4096];
    // stock field names, boundary-delimited by non-alnum bytes
    v.extend_from_slice(b"\x00ineligible\x00payload");
    v.extend_from_slice(b"\x00ineligible_tiers\x00more");
    v.extend_from_slice(b"\x00https_proxy\x00noise");
    v
}

fn setup_home(name: &str) -> PathBuf {
    let home = std::env::temp_dir().join(format!("agfix-it-{name}"));
    let _ = std::fs::remove_dir_all(&home);
    std::fs::create_dir_all(&home).unwrap();
    unsafe { std::env::set_var("AGFIX_HOME", &home) };
    home
}

fn teardown(home: &Path) {
    unsafe { std::env::remove_var("AGFIX_HOME") };
    let _ = std::fs::remove_dir_all(home);
}

/// A backup that can never match anything on disk — pure garbage.
fn make_stale_backup(home: &Path, sha: &str) {
    let dir = home.join("backups").join(sha);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("agy.exe.orig"), vec![0u8; 1234]).unwrap();
    std::fs::write(dir.join("meta.json"), format!("{{\"patched_sha\": \"{sha}\"}}")).unwrap();
}

fn backup_names(home: &Path) -> Vec<String> {
    std::fs::read_dir(home.join("backups"))
        .unwrap()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect()
}

const STALE: &str = "0000000000000000000000000000000000000000000000000000000000000000";

#[test]
fn clean_removes_stale_keeps_live() {
    let _g = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let home = setup_home("clean-live");
    let target = home.join("agy.exe");
    std::fs::write(&target, fixture_bytes()).unwrap();
    agfix::apply::run_patch(&target, false).unwrap();
    make_stale_backup(&home, STALE);

    let out = agfix::clean::run(false).unwrap();
    assert!(out.contains("removed backups/"), "{out}");
    assert!(out.contains("pruned 1"), "{out}");
    assert!(!home.join("backups").join(STALE).exists(), "stale backup must be gone");
    let names = backup_names(&home);
    assert_eq!(names.len(), 1, "live backup must survive: {names:?}");
    assert_ne!(names[0], STALE);
    teardown(&home);
}

#[test]
fn clean_dry_run_removes_nothing() {
    let _g = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let home = setup_home("clean-dry");
    let target = home.join("agy.exe");
    std::fs::write(&target, fixture_bytes()).unwrap();
    agfix::apply::run_patch(&target, false).unwrap();
    make_stale_backup(&home, STALE);

    let out = agfix::clean::run(true).unwrap();
    assert!(out.contains("would remove"), "{out}");
    let names = backup_names(&home);
    assert_eq!(names.len(), 2, "dry run must not delete: {out} names={names:?}");
    assert!(home.join("backups").join(STALE).exists());
    teardown(&home);
}

#[test]
fn clean_without_backups_dir_is_noop() {
    let _g = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let home = setup_home("clean-noop");
    let out = agfix::clean::run(false).unwrap();
    assert!(out.contains("nothing to prune"), "{out}");
    teardown(&home);
}

#[test]
fn parse_clean_and_dry_run() {
    let a = agfix::parse(&["agfix".into(), "clean".into()]).unwrap();
    assert_eq!(a.command, agfix::Command::Clean { dry_run: false });
    let a = agfix::parse(&["agfix".into(), "clean".into(), "--dry-run".into()]).unwrap();
    assert_eq!(a.command, agfix::Command::Clean { dry_run: true });
    let err = agfix::parse(&["agfix".into(), "patch".into(), "--dry-run".into()]).unwrap_err();
    assert!(err.contains("--dry-run"), "{err}");
}

#[test]
fn auto_prune_after_rep_patch() {
    let _g = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let home = setup_home("auto-prune");
    let target = home.join("agy.exe");
    std::fs::write(&target, fixture_bytes()).unwrap();
    agfix::apply::run_patch(&target, false).unwrap();
    let first = backup_names(&home);
    assert_eq!(first.len(), 1);

    // Simulate an auto-update: a fresh stock build lands on the same path.
    let mut updated = fixture_bytes();
    updated.extend_from_slice(b"\x00build-2\x00");
    std::fs::write(&target, &updated).unwrap();
    let msg = agfix::apply::run_patch(&target, false).unwrap();

    assert!(msg.contains("pruned 1"), "{msg}");
    let names = backup_names(&home);
    assert_eq!(names.len(), 1, "stale backup must be pruned: {names:?}");
    assert_ne!(names[0], first[0], "the fresh backup must remain");
    teardown(&home);
}

#[test]
fn unpatch_prunes_restored_backup() {
    let _g = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let home = setup_home("unpatch-prune");
    let target = home.join("agy.exe");
    std::fs::write(&target, fixture_bytes()).unwrap();
    agfix::apply::run_patch(&target, false).unwrap();
    assert_eq!(backup_names(&home).len(), 1);

    agfix::restore::run_unpatch(&target).unwrap();
    // The restored stock file no longer matches the backup's patched_sha —
    // the hook must leave nothing behind.
    let names = backup_names(&home);
    assert!(names.is_empty(), "backup must be pruned after unpatch: {names:?}");
    teardown(&home);
}

#[test]
fn journal_append_failure_keeps_fresh_backup() {
    let _g = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let home = setup_home("journal-fail");
    // Make the journal unwritable: a directory where the file should be.
    std::fs::create_dir_all(home.join("journal.jsonl")).unwrap();
    let target = home.join("agy.exe");
    std::fs::write(&target, fixture_bytes()).unwrap();

    let msg = agfix::apply::run_patch(&target, false).unwrap();
    assert!(msg.contains("journal append failed"), "{msg}");
    // Review focus 1: the pin keeps the fresh backup even though the journal
    // entry never landed — the auto-prune must not eat it.
    assert_eq!(backup_names(&home).len(), 1, "fresh backup must survive: {msg}");
    let _ = std::fs::remove_dir_all(home.join("journal.jsonl"));
    teardown(&home);
}
