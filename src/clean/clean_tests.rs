//! Unit tests for the backup sweep. Homes are injected via parameters —
//! no env vars, per the repo test rule (same reasoning as lock_tests).

use super::{Report, RemovedBackup}; // types exercised through sweep_inner
use std::cell::Cell;
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};

#[allow(dead_code)]
fn _type_anchor(_: Report, _: RemovedBackup) {}

#[test]
fn fmt_bytes_units() {
    assert_eq!(super::fmt_bytes(308_200_680), "308.2 MB");
    assert_eq!(super::fmt_bytes(1_500_000_000), "1.5 GB");
    assert_eq!(super::fmt_bytes(999_000_000), "999.0 MB");
}

#[test]
fn fmt_bytes_gb_boundary() {
    // Review M-2: a value that rounds to 1000.0 MB must render as GB,
    // not as the misleading "1000.0 MB".
    assert_eq!(super::fmt_bytes(999_960_000), "1.0 GB");
    assert_eq!(super::fmt_bytes(999_940_000), "999.9 MB");
}

fn temp_home(name: &str) -> PathBuf {
    let home = std::env::temp_dir().join(format!("agfix-clean-unit-{name}"));
    let _ = std::fs::remove_dir_all(&home);
    std::fs::create_dir_all(home.join("backups")).unwrap();
    home
}

fn make_backup(home: &Path, dir_name: &str, patched_sha: &str, orig_bytes: usize) {
    let dir = home.join("backups").join(dir_name);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("agy.exe.orig"), vec![0xABu8; orig_bytes]).unwrap();
    std::fs::write(
        dir.join("meta.json"),
        format!("{{\"patched_sha\": \"{patched_sha}\"}}"),
    )
    .unwrap();
}

fn journal_entry(home: &Path, file: &str) {
    let e = crate::journal::Entry {
        ts: "unix:1".into(),
        action: "patch".into(),
        file: file.into(),
        sha_before: "b".into(),
        sha_after: "a".into(),
        renamed_to: None,
    };
    use std::io::Write;
    let mut f = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(home.join("journal.jsonl"))
        .unwrap();
    writeln!(f, "{}", serde_json::to_string(&e).unwrap()).unwrap();
}

fn backup_dir(home: &Path, name: &str) -> PathBuf {
    home.join("backups").join(name)
}

/// Oracle reporting everything as missing — the neutral default.
fn all_missing(p: &Path) -> io::Result<String> {
    let _ = p;
    Err(io::Error::new(ErrorKind::NotFound, "gone"))
}

#[test]
fn stale_pruned_live_kept() {
    let home = temp_home("stale-live");
    make_backup(&home, "stock1", "stale-sha", 100);
    make_backup(&home, "stock2", "live-sha", 200);
    // The journal path must be a real file: the sweep only consults the hash
    // oracle for paths that exist on disk.
    let live = home.join("live.exe");
    std::fs::write(&live, b"payload").unwrap();
    journal_entry(&home, &live.to_string_lossy());
    let oracle = |p: &Path| -> io::Result<String> {
        if p == live.as_path() {
            Ok("live-sha".into())
        } else {
            all_missing(p)
        }
    };
    let rep = super::sweep_inner(
        &home.join("backups"),
        &home.join("journal.jsonl"),
        &[],
        false,
        false,
        &oracle,
    )
    .unwrap();
    assert_eq!(rep.removed.len(), 1, "{rep:?}");
    assert_eq!(rep.removed[0].sha, "stock1");
    assert_eq!(rep.freed_bytes, 100);
    assert_eq!(rep.kept_in_use, 1);
    assert!(!backup_dir(&home, "stock1").exists(), "stale backup must be gone");
    assert!(backup_dir(&home, "stock2").exists(), "in-use backup must survive");
    let _ = std::fs::remove_dir_all(&home);
}

#[test]
fn missing_or_corrupt_meta_kept_unknown() {
    let home = temp_home("meta");
    // A backup directory without meta.json at all.
    std::fs::create_dir_all(backup_dir(&home, "nometta")).unwrap();
    std::fs::write(backup_dir(&home, "nometta").join("agy.exe.orig"), b"x").unwrap();
    // A backup with corrupt meta.json.
    make_backup(&home, "badmeta", "whatever", 10);
    std::fs::write(backup_dir(&home, "badmeta").join("meta.json"), "{invalid").unwrap();

    let rep = super::sweep_inner(
        &home.join("backups"),
        &home.join("journal.jsonl"),
        &[],
        false,
        false,
        &all_missing,
    )
    .unwrap();
    assert_eq!(rep.kept_unknown.len(), 2, "{rep:?}");
    assert!(rep.removed.is_empty());
    assert!(backup_dir(&home, "nometta").exists());
    assert!(backup_dir(&home, "badmeta").exists());
    let _ = std::fs::remove_dir_all(&home);
}

#[test]
fn journal_path_missing_contributes_nothing() {
    let home = temp_home("missing-journal-path");
    make_backup(&home, "stock1", "stale-sha", 50);
    journal_entry(&home, r"C:\fake\gone.exe");
    let rep = super::sweep_inner(
        &home.join("backups"),
        &home.join("journal.jsonl"),
        &[],
        false,
        false,
        &all_missing,
    )
    .unwrap();
    assert_eq!(rep.removed.len(), 1, "stale pruned despite missing journal file: {rep:?}");
    assert!(!backup_dir(&home, "stock1").exists());
    let _ = std::fs::remove_dir_all(&home);
}

#[test]
fn hash_error_aborts_sweep_and_deletes_nothing() {
    let home = temp_home("hash-error");
    make_backup(&home, "stock1", "stale-sha", 50);
    // A real file the oracle refuses to hash with a non-NotFound error.
    let exists = home.join("exists.exe");
    std::fs::write(&exists, b"payload").unwrap();
    journal_entry(&home, &exists.to_string_lossy());
    let oracle = |p: &Path| -> io::Result<String> {
        if p == exists.as_path() {
            Err(io::Error::other("boom"))
        } else {
            all_missing(p)
        }
    };
    let err = super::sweep_inner(
        &home.join("backups"),
        &home.join("journal.jsonl"),
        &[],
        false,
        false,
        &oracle,
    )
    .unwrap_err();
    assert!(err.contains("aborted"), "got: {err}");
    assert!(backup_dir(&home, "stock1").exists(), "nothing may be deleted on abort");
    let _ = std::fs::remove_dir_all(&home);
}

#[test]
fn pinned_skips_hashing() {
    let home = temp_home("pinned");
    make_backup(&home, "stock1", "pinned-sha", 50);
    let pinned_path: &Path = Path::new(r"C:\fake\pinned.exe");
    let calls = Cell::new(0);
    let oracle = |p: &Path| -> io::Result<String> {
        calls.set(calls.get() + 1);
        let _ = p;
        Err(io::Error::other("must not be called"))
    };
    let rep = super::sweep_inner(
        &home.join("backups"),
        &home.join("journal.jsonl"),
        &[(pinned_path, "pinned-sha")],
        false,
        false,
        &oracle,
    )
    .unwrap();
    assert_eq!(calls.get(), 0, "pinned path must never be hashed");
    assert!(rep.removed.is_empty(), "{rep:?}");
    assert_eq!(rep.kept_in_use, 1);
    assert!(backup_dir(&home, "stock1").exists());
    let _ = std::fs::remove_dir_all(&home);
}

#[test]
fn case_insensitive_dedup() {
    let home = temp_home("dedup");
    make_backup(&home, "stock1", "case-sha", 50);
    // Journal path differs from the pinned path only in letter case.
    journal_entry(&home, r"c:\fake\file.exe");
    let pinned_path: &Path = Path::new(r"C:\FAKE\File.EXE");
    let calls = Cell::new(0);
    let oracle = |p: &Path| -> io::Result<String> {
        calls.set(calls.get() + 1);
        let _ = p;
        Err(io::Error::other("boom"))
    };
    let rep = super::sweep_inner(
        &home.join("backups"),
        &home.join("journal.jsonl"),
        &[(pinned_path, "case-sha")],
        false,
        false,
        &oracle,
    )
    .unwrap();
    assert_eq!(calls.get(), 0, "deduped journal path must not be re-hashed");
    assert!(rep.removed.is_empty(), "{rep:?}");
    assert_eq!(rep.kept_in_use, 1);
    let _ = std::fs::remove_dir_all(&home);
}

#[test]
fn dry_run_deletes_nothing() {
    let home = temp_home("dry");
    make_backup(&home, "stock1", "stale-sha", 100);
    let rep = super::sweep_inner(
        &home.join("backups"),
        &home.join("journal.jsonl"),
        &[],
        false,
        true,
        &all_missing,
    )
    .unwrap();
    assert_eq!(rep.removed.len(), 1);
    assert_eq!(rep.freed_bytes, 100, "dry run still reports what would be freed");
    assert!(backup_dir(&home, "stock1").exists(), "dry run must not delete");
    let _ = std::fs::remove_dir_all(&home);
}

#[test]
fn relative_journal_entry_aborts_sweep() {
    // Review C-1 hardening: a legacy journal entry written from a relative
    // `--file` path cannot be resolved from an arbitrary CWD — a missed
    // resolve would delete the only rollback. Refuse instead.
    let home = temp_home("relative-entry");
    make_backup(&home, "stock1", "stale-sha", 50);
    journal_entry(&home, "agy.exe");
    let err = super::sweep_inner(
        &home.join("backups"),
        &home.join("journal.jsonl"),
        &[],
        false,
        false,
        &all_missing,
    )
    .unwrap_err();
    assert!(err.contains("relative"), "{err}");
    assert!(backup_dir(&home, "stock1").exists(), "nothing may be deleted on abort");
    let _ = std::fs::remove_dir_all(&home);
}

#[test]
fn unreadable_backups_dir_aborts() {
    // Review M-4: a read_dir failure that is NOT "missing" (e.g. backups
    // exists but as a file, or access denied) must surface as an error,
    // not masquerade as "nothing to prune".
    let home = std::env::temp_dir().join("agfix-clean-unit-backups-file");
    let _ = std::fs::remove_dir_all(&home);
    std::fs::create_dir_all(&home).unwrap();
    std::fs::write(home.join("backups"), b"not a directory").unwrap();
    let err = super::sweep_inner(
        &home.join("backups"),
        &home.join("journal.jsonl"),
        &[],
        false,
        false,
        &all_missing,
    )
    .unwrap_err();
    assert!(err.contains("backups"), "{err}");
    let _ = std::fs::remove_dir_all(&home);
}

#[test]
fn tail_reports_total_delete_failure() {
    // Review M-3: when every removal failed, the tail must not claim
    // "nothing to prune" — that reads as an empty store, not a failure.
    let mut rep = Report::default();
    rep.failed.push("stock1".into());
    rep.kept_in_use = 2;
    let t = super::tail(&rep, false);
    assert!(t.contains("failed"), "{t}");
    assert!(!t.contains("nothing to prune"), "{t}");
    // Sanity: the ordinary tails are unchanged.
    let rep2 = Report { kept_in_use: 1, ..Default::default() };
    assert_eq!(super::tail(&rep2, false), "nothing to prune (1 backup(s) in use)");
    let rep3 = Report {
        removed: vec![RemovedBackup { sha: "abc".into(), bytes: 10 }],
        freed_bytes: 10,
        ..Default::default()
    };
    assert_eq!(
        super::tail(&rep3, false),
        "pruned 1 backup(s), freed 0.0 MB (0 kept in use)"
    );
}
