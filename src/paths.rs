//! Filesystem layout: where agy.exe lives and where agfix keeps state.

#[cfg(test)]
mod paths_tests;

use std::path::{Path, PathBuf};

/// Override root for tests; defaults to %LOCALAPPDATA%\agfix.
pub fn agfix_home() -> PathBuf {
    if let Some(v) = std::env::var_os("AGFIX_HOME") {
        return PathBuf::from(v);
    }
    let base = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    base.join("agfix")
}

pub fn backups_dir() -> PathBuf {
    agfix_home().join("backups")
}

/// `backups/<sha256-of-original>/agy.exe.orig`
pub fn backup_file(sha: &str) -> PathBuf {
    backups_dir().join(sha).join("agy.exe.orig")
}

pub fn journal_path() -> PathBuf {
    agfix_home().join("journal.jsonl")
}

pub fn ensure_dirs() -> std::io::Result<()> {
    std::fs::create_dir_all(backups_dir())?;
    Ok(())
}

/// Locate agy.exe: PATH entries first, then %LOCALAPPDATA%\agy\bin\agy.exe.
/// The wrapper's own install directory (`<agfix_home>\bin`) is skipped: after
/// `wrapper-install` it leads PATH and holds the shim, not the real agy —
/// patching or inspecting the shim as if it were the target would be wrong.
pub fn agy_exe() -> Option<PathBuf> {
    let shim_dir = agfix_home().join("bin");
    if let Some(path) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&path) {
            if dir
                .as_os_str()
                .to_string_lossy()
                .eq_ignore_ascii_case(shim_dir.as_os_str().to_string_lossy().as_ref())
            {
                continue;
            }
            let cand = dir.join("agy.exe");
            if cand.is_file() {
                return Some(cand);
            }
        }
    }
    let fallback = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)?
        .join("agy")
        .join("bin")
        .join("agy.exe");
    if fallback.is_file() {
        Some(fallback)
    } else {
        None
    }
}

/// The real agy.exe the wrapper execs: %LOCALAPPDATA%\agy\bin\agy.exe.
/// Env override AGY_REAL_EXE (tests); deliberately NOT [`agy_exe`]: once
/// wrapper-install runs, PATH resolves `agy` to the wrapper itself.
pub fn agy_real_exe() -> Option<PathBuf> {
    if let Some(v) = std::env::var_os("AGY_REAL_EXE") {
        return Some(PathBuf::from(v));
    }
    let fallback = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)?
        .join("agy")
        .join("bin")
        .join("agy.exe");
    fallback.is_file().then_some(fallback)
}

/// Test helper: assert a path is inside agfix_home (used by integration tests).
#[allow(dead_code)]
pub fn is_within_home(p: &Path) -> bool {
    p.starts_with(agfix_home())
}
