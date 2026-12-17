//! Unit tests for the wrapper decision core and the real-agy path helper.

use crate::journal;
use crate::wrapper::{Action, classify, peer_healed};

fn entry(action: &str, sha_after: &str) -> journal::Entry {
    journal::Entry {
        ts: "unix:1".into(),
        action: action.into(),
        file: "x".into(),
        sha_before: "old".into(),
        sha_after: sha_after.into(),
        renamed_to: None,
    }
}

#[test]
fn skip_when_journal_matches_current_sha() {
    let e = entry("patch", "abc");
    assert_eq!(classify("abc", Some(&e)), Action::Skip);
}

#[test]
fn patch_when_entry_is_not_a_patch_action() {
    let e = entry("unpatch", "abc");
    assert_eq!(classify("abc", Some(&e)), Action::Patch);
}

#[test]
fn patch_when_sha_after_differs() {
    let e = entry("patch", "other");
    assert_eq!(classify("abc", Some(&e)), Action::Patch);
}

#[test]
fn patch_without_journal_entry() {
    assert_eq!(classify("abc", None), Action::Patch);
}

#[test]
fn peer_healed_only_when_journal_now_matches_disk() {
    // The race rescue: after run_patch fails, a peer wrapper's patch entry may
    // have appeared between our journal read and our lock acquisition. Only a
    // newest-entry sha that matches the on-disk sha counts as healed.
    let e = entry("patch", "abc");
    assert!(peer_healed("abc", Some(&e)), "matching patch entry = healed");
    let unpatch = entry("unpatch", "abc");
    assert!(!peer_healed("abc", Some(&unpatch)), "unpatch entry is not a heal");
    assert!(!peer_healed("xyz", Some(&e)), "stale sha is not a heal");
    assert!(!peer_healed("abc", None), "missing entry is not a heal");
}

#[test]
fn real_exe_honors_override_env() {
    static ENV_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _g = ENV_LOCK.lock().unwrap();
    unsafe { std::env::set_var("AGY_REAL_EXE", r"Z:\fixture\agy.exe") };
    let p = crate::paths::agy_real_exe().expect("override must be returned");
    assert_eq!(p, std::path::PathBuf::from(r"Z:\fixture\agy.exe"));
    unsafe { std::env::remove_var("AGY_REAL_EXE") };
}
