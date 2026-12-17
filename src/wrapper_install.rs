//! wrapper-install / wrapper-uninstall: put the agfix binaries on PATH and
//! take them back out. Everything lands in `%AGFIX_HOME%\bin` (shim `agy.exe`,
//! its source `agy-wrapper.exe`, the CLI `agfix.exe`) and that directory is
//! prepended to the user PATH (PowerShell, so the WM_SETTINGCHANGE broadcast
//! reaches running shells); uninstall reverses both.

#[cfg(test)]
mod wrapper_install_tests;

use crate::digests;
use crate::paths;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

/// Install directory: `%AGFIX_HOME%\bin`. Leads the user PATH after
/// `wrapper-install`, so `agy` (shim) and `agfix` (CLI) resolve from any
/// terminal without cd'ing to the build directory.
pub fn wrapper_bin_dir() -> PathBuf {
    paths::agfix_home().join("bin")
}

/// Where the shim is installed: `%AGFIX_HOME%\bin\agy.exe`.
pub fn wrapper_bin_path() -> PathBuf {
    wrapper_bin_dir().join("agy.exe")
}

/// Prepend `dir` to a Windows PATH string: idempotent, case-insensitive
/// dedupe, empty-safe.
pub fn path_prepend(current: &str, dir: &str) -> String {
    let mut parts: Vec<String> = current
        .split(';')
        .map(str::trim)
        .filter(|p| !p.is_empty())
        .map(str::to_string)
        .collect();
    parts.retain(|p| !p.eq_ignore_ascii_case(dir));
    let mut out = vec![dir.to_string()];
    out.extend(parts);
    out.join(";")
}

/// Remove every case-insensitive occurrence of `dir` from a PATH string.
pub fn path_strip(current: &str, dir: &str) -> String {
    current
        .split(';')
        .map(str::trim)
        .filter(|p| !p.is_empty() && !p.eq_ignore_ascii_case(dir))
        .collect::<Vec<_>>()
        .join(";")
}

/// Copy the shim binary into place: verified (sha-equal temp + rename),
/// skipped when the destination already hashes to the source.
pub fn install_copy() -> std::io::Result<()> {
    let exe = std::env::current_exe().unwrap_or_default();
    let src = exe.parent().unwrap_or(Path::new(".")).to_path_buf();
    install_files(&src, &wrapper_bin_dir())
}

/// Install all three files from `src` into `bin`: the shim (`agy.exe`), its
/// source copy (`agy-wrapper.exe`, so the installed directory can re-sync
/// itself later), and the CLI (`agfix.exe`, so `agfix` works from any
/// terminal). Each copy is sha-verified and skipped when already identical.
pub fn install_files(src: &Path, bin: &Path) -> std::io::Result<()> {
    let shim_src = src.join("agy-wrapper.exe");
    if !shim_src.is_file() {
        return Err(std::io::Error::new(
            std::io::ErrorKind::NotFound,
            format!(
                "wrapper source not found: {}; run wrapper-install from the build directory where agfix.exe and agy-wrapper.exe sit side by side (target\\release)",
                shim_src.display()
            ),
        ));
    }
    copy_wrapper_from(&shim_src, &bin.join("agy.exe"))?;
    copy_wrapper_from(&shim_src, &bin.join("agy-wrapper.exe"))?;
    copy_wrapper_from(&src.join("agfix.exe"), &bin.join("agfix.exe"))?;
    Ok(())
}

/// Delete the installed binaries. Best-effort per file: returns descriptions
/// of files that could not be removed (e.g. the running agfix.exe when
/// uninstall was invoked from the installed copy — Windows locks a running
/// image). Absent files are not an error.
pub(crate) fn remove_bin_files(dir: &Path) -> Vec<String> {
    let mut leftovers = Vec::new();
    for name in ["agy.exe", "agy-wrapper.exe", "agfix.exe"] {
        let p = dir.join(name);
        if p.is_file() && let Err(e) = std::fs::remove_file(&p) {
            leftovers.push(format!("{} ({e})", p.display()));
        }
    }
    leftovers
}

pub(crate) fn copy_wrapper_from(src: &Path, dst: &Path) -> std::io::Result<()> {
    if !src.is_file() {
        return Err(std::io::Error::new(
            std::io::ErrorKind::NotFound,
            format!("wrapper source not found: {}", src.display()),
        ));
    }
    let src_sha = digests::file_sha256(src)?;
    if digests::file_sha256(dst).ok().as_deref() == Some(src_sha.as_str()) {
        return Ok(());
    }
    if let Some(parent) = dst.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let tmp = dst.with_file_name(".agy-wrapper-copy-tmp.exe");
    copy_file(src, &tmp)?;
    let tmp_sha = digests::file_sha256(&tmp)?;
    if tmp_sha != src_sha {
        let _ = std::fs::remove_file(&tmp);
        return Err(std::io::Error::other(format!(
            "copy verification failed: copied {tmp_sha}, expected {src_sha}"
        )));
    }
    std::fs::rename(&tmp, dst).map_err(|e| {
        std::io::Error::new(
            e.kind(),
            format!("{e} — a wrapper instance may be running from that path; close it and retry"),
        )
    })
}

/// Rewrite the user PATH (registry-backed environment) via PowerShell so the
/// change broadcasts to running shells. `prepend` puts `dir` first, otherwise
/// removes it. Not unit-tested: it mutates the real environment.
pub fn set_user_path(dir: &Path, prepend: bool) -> std::io::Result<()> {
    let d = dir.display().to_string().replace('\'', "''");
    let join = if prepend {
        "([string[]]@($d) + $parts) -join ';'".to_string()
    } else {
        "($parts) -join ';'".to_string()
    };
    let script = format!(
        "$ErrorActionPreference='Stop'; \
         $d='{d}'; \
         $cur=[Environment]::GetEnvironmentVariable('Path','User'); \
         if($null -eq $cur){{$cur=''}}; \
         $parts=$cur -split ';' | Where-Object {{ $_ -and ($_ -ine '$d') }}; \
         $new={join}; \
         [Environment]::SetEnvironmentVariable('Path',$new,'User')"
    );
    let st = std::process::Command::new("powershell")
        .args(["-NoProfile", "-NonInteractive", "-Command", &script])
        .status()?;
    if !st.success() {
        return Err(std::io::Error::other(format!(
            "powershell PATH update exited with {st}"
        )));
    }
    Ok(())
}

/// Install: copy the binaries, prepend the directory to the user PATH.
pub fn run_install() -> Result<String, String> {
    install_copy().map_err(|e| format!("install copy failed: {e}"))?;
    let dir = wrapper_bin_dir();
    set_user_path(&dir, true).map_err(|e| format!("user PATH update failed: {e}"))?;
    Ok(format!(
        "installed into {}; agy.exe (shim) and agfix.exe (CLI) resolve from PATH in new terminals",
        dir.display()
    ))
}

/// Remove: strip the user PATH entry first, then delete the installed files.
/// A file locked by a running process (e.g. this very agfix.exe when uninstall
/// was invoked from the installed copy) is reported as a leftover instead of
/// failing the whole uninstall — the PATH entry is already gone.
pub fn run_uninstall() -> Result<String, String> {
    let dir = wrapper_bin_dir();
    set_user_path(&dir, false).map_err(|e| format!("user PATH update failed: {e}"))?;
    let leftovers = remove_bin_files(&dir);
    if leftovers.is_empty() {
        Ok("wrapper removed from user PATH and uninstalled".to_string())
    } else {
        Ok(format!(
            "wrapper removed from user PATH; could not remove: {} — close any running agfix/agy and delete {} manually",
            leftovers.join(", "),
            dir.display()
        ))
    }
}

fn copy_file(from: &Path, to: &Path) -> std::io::Result<()> {
    let mut src = std::fs::File::open(from)?;
    let mut out = std::fs::File::create(to)?;
    let mut buf = vec![0u8; 8 * 1024 * 1024];
    loop {
        let n = src.read(&mut buf)?;
        if n == 0 {
            break;
        }
        out.write_all(&buf[..n])?;
    }
    out.sync_all()?;
    Ok(())
}