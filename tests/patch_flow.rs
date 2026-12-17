//! Integration tests for the patch flow (Task 5).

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

fn write_fixture(path: &Path) {
    std::fs::write(path, fixture_bytes()).unwrap();
}

#[test]
fn locked_or_unwritable_target_errors() {
    let _g = ENV_LOCK.lock().unwrap();
    let home = setup_home("lock");
    // A directory cannot be overwritten: write_patched must return Err, not panic.
    let dir = home.join("adir");
    std::fs::create_dir_all(&dir).unwrap();
    let err = agfix::apply::write_patched(&dir, &fixture_bytes(), "origsha").unwrap_err();
    let _ = err; // any IO error is acceptable here
    unsafe { std::env::remove_var("AGFIX_HOME") };
    let _ = std::fs::remove_dir_all(&home);
}

#[test]
fn patch_on_fresh_home_works() {
    // Fresh machine: %LOCALAPPDATA%\agfix does not exist yet. The lock must
    // create it instead of failing with os error 3 (review finding). Covers
    // the whole chain: lock → backup → journal → prune hook.
    let _g = ENV_LOCK.lock().unwrap();
    let home = std::env::temp_dir().join("agfix-it-fresh-home");
    let work = std::env::temp_dir().join("agfix-it-fresh-patch-work");
    let _ = std::fs::remove_dir_all(&home);
    let _ = std::fs::remove_dir_all(&work);
    std::fs::create_dir_all(&work).unwrap();
    let target = work.join("agy.exe");
    write_fixture(&target);
    let original = fixture_bytes();
    unsafe { std::env::set_var("AGFIX_HOME", &home) };

    let msg = agfix::apply::run_patch(&target, false).unwrap();
    assert!(msg.contains("patched"), "{msg}");
    assert!(home.is_dir(), "the lock must create the home dir");
    let orig_sha = agfix::digests::bytes_sha256(&original);
    assert!(
        home.join("backups").join(&orig_sha).join("agy.exe.orig").is_file(),
        "backup missing on a fresh home"
    );
    assert!(!agfix::journal::read_all().is_empty(), "journal must hold the patch entry");

    unsafe { std::env::remove_var("AGFIX_HOME") };
    let _ = std::fs::remove_dir_all(&home);
    let _ = std::fs::remove_dir_all(&work);
}

#[test]
fn patch_flow_end_to_end() {
    let _g = ENV_LOCK.lock().unwrap();
    let home = setup_home("flow");
    let target = home.join("agy.exe");
    write_fixture(&target);
    let original = std::fs::read(&target).unwrap();

    let msg = agfix::apply::run_patch(&target, false).unwrap();
    assert!(msg.contains("ineligible"), "report should mention counts: {msg}");

    // The journal records the random word that was written into the binary.
    let entries = agfix::journal::read_all();
    let patch_entry = entries.iter().find(|e| e.action == "patch").expect("patch entry");
    let word = patch_entry.renamed_to.clone().expect("patch entry must record renamed_to");
    let word_b = word.as_bytes();

    // File is patched with exactly that word — and never the public signature.
    let data = std::fs::read(&target).unwrap();
    assert!(data.windows(10).any(|w| w == word_b), "binary must contain journal word {word}");
    assert!(data.windows(16).any(|w| w == agfix::patch::tiers_of(word_b).as_slice()));
    assert!(!data.windows(10).any(|w| w == b"inexigible"), "must not contain the public signature");
    assert_eq!(agfix::patch::count(&data, b"ineligible"), 0, "stock names must be gone");

    // User rules: same length, differs from stock at exactly one position,
    // never at SIGNATURE_POS (where the public signature puts 'x').
    assert_eq!(word.len(), 10);
    let diffs: Vec<usize> = word_b.iter().enumerate()
        .filter(|(i, c)| **c != b"ineligible"[*i])
        .map(|(i, _)| i)
        .collect();
    assert_eq!(diffs.len(), 1, "word must differ from stock at exactly one position: {word}");
    assert_ne!(diffs[0], agfix::patch::SIGNATURE_POS, "signature position must stay 'l': {word}");

    // Backup exists under backups/<orig-sha>/agy.exe.orig
    let orig_sha = agfix::digests::bytes_sha256(&original);
    let backup = home.join("backups").join(&orig_sha).join("agy.exe.orig");
    assert!(backup.is_file(), "backup missing at {backup:?}");
    assert_eq!(std::fs::read(&backup).unwrap(), original);

    // meta.json records patched sha
    let meta_path = home.join("backups").join(&orig_sha).join("meta.json");
    assert!(meta_path.is_file());
    let meta: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&meta_path).unwrap()).unwrap();
    assert_eq!(meta["patched_sha"], agfix::digests::bytes_sha256(&data));

    // Idempotency: second patch refuses (already patched)
    let err = agfix::apply::run_patch(&target, false).unwrap_err();
    assert!(err.to_lowercase().contains("patched") || err.to_lowercase().contains("already"), "got: {err}");

    unsafe { std::env::remove_var("AGFIX_HOME") };
    let _ = std::fs::remove_dir_all(&home);
}

#[test]
fn not_applicable_fixture_refuses() {
    let _g = ENV_LOCK.lock().unwrap();
    let home = setup_home("na");
    let target = home.join("other.exe");
    std::fs::write(&target, b"nothing to see here").unwrap();
    let err = agfix::apply::run_patch(&target, false).unwrap_err();
    assert!(err.to_lowercase().contains("not applicable") || err.to_lowercase().contains("field"), "got: {err}");
    unsafe { std::env::remove_var("AGFIX_HOME") };
    let _ = std::fs::remove_dir_all(&home);
}

#[test]
fn partially_patched_refuses() {
    let _g = ENV_LOCK.lock().unwrap();
    let home = setup_home("pp");
    let target = home.join("agy.exe");
    let mut data = fixture_bytes();
    // doctor: rename one occurrence only — to a word the journal knows about
    let pos = data.windows(10).position(|w| w == b"ineligible").unwrap();
    data[pos..pos + 10].copy_from_slice(b"ineligable");
    std::fs::write(&target, data).unwrap();
    agfix::journal::append(&agfix::journal::Entry {
        ts: "unix:1".into(),
        action: "patch".into(),
        file: target.display().to_string(),
        sha_before: "old".into(),
        sha_after: "new".into(),
        renamed_to: Some("ineligable".into()),
    })
    .unwrap();
    let err = agfix::apply::run_patch(&target, false).unwrap_err();
    assert!(err.to_lowercase().contains("partial") || err.to_lowercase().contains("ambiguous"), "got: {err}");
    unsafe { std::env::remove_var("AGFIX_HOME") };
    let _ = std::fs::remove_dir_all(&home);
}

#[test]
fn patch_writes_journal_and_status_detects_update() {
    let _g = ENV_LOCK.lock().unwrap();
    let home = setup_home("journal");
    let target = home.join("agy.exe");
    write_fixture(&target);

    agfix::apply::run_patch(&target, false).unwrap();

    // Production run_patch must append the journal entry itself
    // (review I-1: previously only tests hand-wrote it, so update
    // detection never fired in real use).
    let entries = agfix::journal::read_all();
    let patches: Vec<_> = entries.iter().filter(|e| e.action == "patch").collect();
    assert_eq!(patches.len(), 1, "expected one journal entry, got {entries:?}");
    assert_eq!(patches[0].file, target.display().to_string());
    assert!(patches[0].renamed_to.is_some(), "patch entry must record the word");
    let data = std::fs::read(&target).unwrap();
    assert_eq!(patches[0].sha_after, agfix::digests::bytes_sha256(&data));

    // Simulate an auto-update replacing the binary → status must demand
    // a re-patch (the whole point of the journal entry).
    let mut updated = fixture_bytes();
    updated.extend_from_slice(b"\x00build-2\x00");
    std::fs::write(&target, &updated).unwrap();
    let report = agfix::status::run(&target);
    assert!(report.contains("re-patch required"), "report: {report}");

    unsafe { std::env::remove_var("AGFIX_HOME") };
    let _ = std::fs::remove_dir_all(&home);
}
