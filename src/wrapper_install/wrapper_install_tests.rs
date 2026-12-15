//! Unit tests for wrapper install/uninstall: pure PATH string logic and the
//! verified copy. The user-PATH side effect (PowerShell broadcast) is not
//! unit-tested — it mutates the real environment.

use crate::wrapper_install::{copy_wrapper_from, path_prepend, path_strip};

#[test]
fn prepend_handles_empty_and_dedupes_case_insensitively() {
    assert_eq!(path_prepend("", r"C:\w"), r"C:\w");
    assert_eq!(path_prepend(r"C:\w", r"C:\w"), r"C:\w", "no duplicate entry");
    assert_eq!(path_prepend(r"c:\W;C:\a", r"C:\w"), r"C:\w;C:\a", "case-insensitive dedupe moves to front");
    assert_eq!(path_prepend(r"C:\a;C:\b", r"C:\w"), r"C:\w;C:\a;C:\b");
}

#[test]
fn strip_removes_all_occurrences_and_keeps_order() {
    assert_eq!(path_strip(r"C:\a;C:\w;C:\b", r"C:\w"), r"C:\a;C:\b");
    assert_eq!(path_strip(r"c:\W", r"C:\w"), "", "case-insensitive single entry");
    assert_eq!(path_strip("", r"C:\w"), "");
    assert_eq!(path_strip(r"C:\a;C:\b", r"C:\w"), r"C:\a;C:\b", "unrelated entries untouched");
}

#[test]
fn copy_wrapper_from_verifies_and_skips_identical() {
    let dir = std::env::temp_dir().join("agfix-wi-copy");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let src = dir.join("src.exe");
    let dst = dir.join("bin").join("agy.exe");
    std::fs::write(&src, b"payload-bytes").unwrap();

    copy_wrapper_from(&src, &dst).unwrap();
    assert_eq!(std::fs::read(&dst).unwrap(), b"payload-bytes");
    // Idempotent: identical source must not rewrite.
    copy_wrapper_from(&src, &dst).unwrap();
    assert_eq!(std::fs::read(&dst).unwrap(), b"payload-bytes");

    let missing = dir.join("no-such.exe");
    let err = copy_wrapper_from(&missing, &dst).unwrap_err();
    assert_eq!(err.kind(), std::io::ErrorKind::NotFound, "{err}");

    let _ = std::fs::remove_dir_all(&dir);
}