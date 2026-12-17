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

#[test]
fn install_files_copies_shim_source_and_cli() {
    let dir = std::env::temp_dir().join("agfix-wi-installfiles");
    let _ = std::fs::remove_dir_all(&dir);
    let src = dir.join("src");
    let bin = dir.join("bin");
    std::fs::create_dir_all(&src).unwrap();
    std::fs::write(src.join("agy-wrapper.exe"), b"shim-bytes").unwrap();
    std::fs::write(src.join("agfix.exe"), b"cli-bytes").unwrap();

    crate::wrapper_install::install_files(&src, &bin).unwrap();
    assert_eq!(std::fs::read(bin.join("agy.exe")).unwrap(), b"shim-bytes");
    assert_eq!(
        std::fs::read(bin.join("agy-wrapper.exe")).unwrap(),
        b"shim-bytes",
        "keep the wrapper source next to the installed copies so the directory re-syncs itself"
    );
    assert_eq!(std::fs::read(bin.join("agfix.exe")).unwrap(), b"cli-bytes");

    // Idempotent: a second run changes nothing.
    crate::wrapper_install::install_files(&src, &bin).unwrap();
    assert_eq!(std::fs::read(bin.join("agy.exe")).unwrap(), b"shim-bytes");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn install_files_missing_source_errors() {
    let dir = std::env::temp_dir().join("agfix-wi-installfiles-missing");
    let _ = std::fs::remove_dir_all(&dir);
    let src = dir.join("src");
    std::fs::create_dir_all(&src).unwrap();
    let err = crate::wrapper_install::install_files(&src, &dir.join("bin")).unwrap_err();
    assert_eq!(err.kind(), std::io::ErrorKind::NotFound);
    assert!(err.to_string().contains("agy-wrapper.exe"), "{err}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn remove_bin_files_deletes_known_names() {
    let dir = std::env::temp_dir().join("agfix-wi-removefiles");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    for name in ["agy.exe", "agy-wrapper.exe", "agfix.exe"] {
        std::fs::write(dir.join(name), b"x").unwrap();
    }
    let leftovers = crate::wrapper_install::remove_bin_files(&dir);
    assert!(leftovers.is_empty(), "{leftovers:?}");
    for name in ["agy.exe", "agy-wrapper.exe", "agfix.exe"] {
        assert!(!dir.join(name).exists(), "{name} must be gone");
    }
    // Absent files are not an error.
    assert!(crate::wrapper_install::remove_bin_files(&dir).is_empty());
    let _ = std::fs::remove_dir_all(&dir);
}