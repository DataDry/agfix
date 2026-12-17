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

/// Restores the process CWD on drop — set_current_dir is process-global,
/// so tests that change it must guarantee restoration even on panic.
struct CwdGuard(std::path::PathBuf);
impl Drop for CwdGuard {
    fn drop(&mut self) {
        let _ = std::env::set_current_dir(&self.0);
    }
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
fn clean_on_fresh_home_is_noop() {
    // Fresh machine: %LOCALAPPDATA%\agfix does not exist yet. clean must
    // report "nothing to prune" gracefully, not os error 3 from the lock
    // (review finding; side effect of I-1 putting the lock before any
    // ensure_dirs). Hashes the real agy via the safety net — read-only.
    let _g = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let home = std::env::temp_dir().join("agfix-it-fresh-clean-home");
    let _ = std::fs::remove_dir_all(&home);
    assert!(!home.exists());
    unsafe { std::env::set_var("AGFIX_HOME", &home) };

    let out = agfix::clean::run(false).unwrap();
    assert!(out.contains("nothing to prune"), "{out}");

    unsafe { std::env::remove_var("AGFIX_HOME") };
    let _ = std::fs::remove_dir_all(&home);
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

#[test]
fn clean_blocks_while_lock_held() {
    // Review I-1: the manual sweep must run under the patch lock, so a backup
    // can never be pruned while a patch is mid-rename. The holder simulates
    // an in-flight patch; clean must wait for it instead of racing.
    let _g = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let home = setup_home("clean-lock");
    // Keep the agy_exe() net fast and deterministic: point PATH at a tiny
    // fake agy instead of the real 310 MB binary (whose hash alone would
    // outlast the lock hold and mask a missing lock).
    let fakebin = std::env::temp_dir().join("agfix-it-clean-lock-bin");
    let _ = std::fs::remove_dir_all(&fakebin);
    std::fs::create_dir_all(&fakebin).unwrap();
    std::fs::write(fakebin.join("agy.exe"), b"fake").unwrap();
    let old_path = std::env::var_os("PATH");
    unsafe { std::env::set_var("PATH", &fakebin) };
    // The holder signals from INSIDE the lock closure: by the time the
    // signal arrives, the lock is definitely held. Without this handshake
    // the main thread can win the acquisition race and the timing assert
    // measures nothing.
    let (tx, rx) = std::sync::mpsc::channel();
    let holder = std::thread::spawn(move || {
        agfix::lock::with_patch_lock(|| {
            let _ = tx.send(());
            std::thread::sleep(std::time::Duration::from_millis(800));
            Ok(())
        })
        .unwrap();
    });
    rx.recv().unwrap();
    let start = std::time::Instant::now();
    let out = agfix::clean::run(false).unwrap();
    let elapsed = start.elapsed();
    unsafe {
        match old_path {
            Some(p) => std::env::set_var("PATH", p),
            None => std::env::remove_var("PATH"),
        }
    };
    let _ = std::fs::remove_dir_all(&fakebin);
    holder.join().unwrap();
    assert!(
        elapsed >= std::time::Duration::from_millis(700),
        "clean must wait for the patch lock: {elapsed:?}"
    );
    assert!(out.contains("nothing to prune"), "{out}");
    teardown(&home);
}

#[test]
fn prune_after_blocks_while_lock_held() {
    // Same serialization for the auto-prune hooks.
    let _g = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let home = setup_home("prune-lock");
    // Same in-closure handshake as clean_blocks_while_lock_held.
    let (tx, rx) = std::sync::mpsc::channel();
    let holder = std::thread::spawn(move || {
        agfix::lock::with_patch_lock(|| {
            let _ = tx.send(());
            std::thread::sleep(std::time::Duration::from_millis(800));
            Ok(())
        })
        .unwrap();
    });
    rx.recv().unwrap();
    let start = std::time::Instant::now();
    let _rep = agfix::clean::prune_after(&home, &[]).unwrap();
    let elapsed = start.elapsed();
    holder.join().unwrap();
    assert!(
        elapsed >= std::time::Duration::from_millis(700),
        "prune_after must wait for the patch lock: {elapsed:?}"
    );
    teardown(&home);
}

#[test]
fn relative_file_target_is_made_absolute_in_journal() {
    // Review C-1: `patch --file agy.exe` from some work dir must journal the
    // ABSOLUTE path, so a later `clean` from any other CWD still resolves it
    // and keeps the live backup instead of deleting the only rollback.
    let _g = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let home = setup_home("rel-file");
    let work = std::env::temp_dir().join("agfix-it-rel-file-work");
    let _ = std::fs::remove_dir_all(&work);
    std::fs::create_dir_all(&work).unwrap();
    std::fs::write(work.join("agy.exe"), fixture_bytes()).unwrap();

    let old_cwd = std::env::current_dir().unwrap();
    {
        let _cwd = CwdGuard(old_cwd.clone());
        std::env::set_current_dir(&work).unwrap();
        agfix::apply::run_patch(Path::new("agy.exe"), false).unwrap();
    } // CWD restored here, even on panic

    let entries = agfix::journal::read_all();
    let e = entries.iter().find(|x| x.action == "patch").expect("patch entry");
    assert!(Path::new(&e.file).is_absolute(), "journal must hold an absolute path, got {}", e.file);
    assert_eq!(
        Path::new(&e.file).to_string_lossy().to_lowercase(),
        work.join("agy.exe").to_string_lossy().to_lowercase()
    );

    // clean from the ORIGINAL cwd (a different one) must keep the live backup.
    let out = agfix::clean::run(false).unwrap();
    assert!(out.contains("nothing to prune"), "{out}");
    assert_eq!(backup_names(&home).len(), 1, "live backup must survive: {out}");
    teardown(&home);
    let _ = std::fs::remove_dir_all(&work);
}
