//! Integration tests for the agy-wrapper PATH shim.
//!
//! The "real agy" is stood in by agfix.exe itself: invoked with no args it
//! fails argument parsing and exits 2, which is enough to observe that the
//! wrapper forwarded the exec and propagated the exit code.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Mutex;

static ENV_LOCK: Mutex<()> = Mutex::new(());

const WRAPPER: &str = env!("CARGO_BIN_EXE_agy-wrapper");
const STANDIN_AGY: &str = env!("CARGO_BIN_EXE_agfix");

fn setup_home(name: &str) -> PathBuf {
    let home = std::env::temp_dir().join(format!("agfix-it-{name}"));
    let _ = std::fs::remove_dir_all(&home);
    std::fs::create_dir_all(&home).unwrap();
    home
}

fn cleanup(home: &Path) {
    unsafe {
        std::env::remove_var("AGFIX_HOME");
        std::env::remove_var("AGY_REAL_EXE");
    }
    let _ = std::fs::remove_dir_all(home);
}

fn run_wrapper() -> std::process::Output {
    Command::new(WRAPPER).output().unwrap()
}

/// Stand-in "real agy": a copy of the agfix binary. It is a valid executable
/// (no args → parse error → exit 2) AND carries our own `ineligible`
/// literals, so run_patch can genuinely patch it. The wrapper keys the journal
/// by the real path, so the stand-in must be a distinct file, not the harness.
fn stock_copy(home: &Path) -> PathBuf {
    let dst = home.join("agy.exe");
    std::fs::copy(Path::new(STANDIN_AGY), &dst).unwrap();
    dst
}

#[test]
fn skip_when_journal_matches() {
    let _g = ENV_LOCK.lock().unwrap();
    let home = setup_home("w-skip");
    unsafe {
        std::env::set_var("AGFIX_HOME", &home);
    }
    let target = stock_copy(&home);
    unsafe { std::env::set_var("AGY_REAL_EXE", &target) };
    agfix::apply::run_patch(&target, false).unwrap();

    let out = run_wrapper();
    assert_eq!(out.status.code(), Some(2), "wrapper must forward the stand-in exit code: {}", String::from_utf8_lossy(&out.stderr));
    assert!(out.stdout.is_empty(), "wrapper diagnostics must stay on stderr");
    let patches = agfix::journal::read_all().into_iter().filter(|e| e.action == "patch").count();
    assert_eq!(patches, 1, "up-to-date binary must not be re-patched: journal has {patches} patch entries");
    cleanup(&home);
}

#[test]
fn repatches_when_binary_changed() {
    let _g = ENV_LOCK.lock().unwrap();
    let home = setup_home("w-update");
    unsafe {
        std::env::set_var("AGFIX_HOME", &home);
    }
    let target = stock_copy(&home);
    unsafe { std::env::set_var("AGY_REAL_EXE", &target) };
    agfix::apply::run_patch(&target, false).unwrap();

    // Simulate an auto-update replacing the binary with a fresh stock build.
    std::fs::copy(Path::new(STANDIN_AGY), &target).unwrap();

    let out = run_wrapper();
    assert_eq!(out.status.code(), Some(2), "wrapper must still exec after re-patching: {}", String::from_utf8_lossy(&out.stderr));
    assert!(String::from_utf8_lossy(&out.stderr).contains("re-patched"), "wrapper must announce the re-patch on stderr: {}", String::from_utf8_lossy(&out.stderr));

    let entries = agfix::journal::read_all();
    let patches: Vec<_> = entries.iter().filter(|e| e.action == "patch").collect();
    assert_eq!(patches.len(), 2, "expected exactly one re-patch entry: {entries:?}");
    let data = std::fs::read(&target).unwrap();
    assert_eq!(patches[1].sha_after, agfix::digests::bytes_sha256(&data));
    let word = patches[1].renamed_to.clone().expect("patch entry must record renamed_to");
    assert!(data.windows(10).any(|w| w == word.as_bytes()), "binary must contain the new word {word}");
    cleanup(&home);
}

#[test]
fn missing_real_fails_cleanly() {
    let _g = ENV_LOCK.lock().unwrap();
    let home = setup_home("w-missing");
    unsafe {
        std::env::set_var("AGFIX_HOME", &home);
        std::env::set_var("AGY_REAL_EXE", home.join("no-such-agy.exe"));
    }
    let out = run_wrapper();
    assert_ne!(out.status.code(), Some(0), "missing real agy must not succeed: {out:?}");
    assert!(String::from_utf8_lossy(&out.stderr).contains("not found"), "stderr must explain: {}", String::from_utf8_lossy(&out.stderr));
    cleanup(&home);
}

#[test]
fn two_racing_wrappers_both_proceed() {
    // Review R-3/I-1: two wrappers launched together on a stock binary must
    // both end by exec'ing it — the lock loser re-verifies the journal instead
    // of failing closed with "refusing to run stock binary" over a peer's
    // fresh patch. The race window is small, so this test is best-effort: its
    // assertions hold whether the loser takes the Skip path or the re-verify
    // path, and it fails only on a genuine concurrent false-failure.
    let _g = ENV_LOCK.lock().unwrap();
    let home = setup_home("w-race");
    unsafe {
        std::env::set_var("AGFIX_HOME", &home);
    }
    let target = stock_copy(&home);
    unsafe { std::env::set_var("AGY_REAL_EXE", &target) };

    let child_a = Command::new(WRAPPER)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let child_b = Command::new(WRAPPER)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let out_a = child_a.wait_with_output().unwrap();
    let out_b = child_b.wait_with_output().unwrap();

    for (name, out) in [("a", &out_a), ("b", &out_b)] {
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert_eq!(out.status.code(), Some(2), "wrapper {name} must exec the stand-in: {stderr}");
        assert!(
            !stderr.contains("refusing to run stock binary"),
            "wrapper {name} false-failed on a concurrently patched binary: {stderr}"
        );
    }
    let patches: Vec<_> = agfix::journal::read_all()
        .into_iter()
        .filter(|e| e.action == "patch")
        .collect();
    assert_eq!(patches.len(), 1, "exactly one re-patch may land: {patches:?}");
    let data = std::fs::read(&target).unwrap();
    let word = patches[0]
        .renamed_to
        .clone()
        .expect("patch entry must record renamed_to");
    assert!(data.windows(10).any(|w| w == word.as_bytes()), "binary must contain the word {word}");
    cleanup(&home);
}
