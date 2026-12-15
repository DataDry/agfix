//! wrapper-install / wrapper-uninstall: put the agy.exe PATH shim in place and
//! take it back out. The shim binary is copied into `%LOCALAPPDATA%\agfix\bin`
//! and that directory is prepended to the user PATH (PowerShell, so the
//! WM_SETTINGCHANGE broadcast reaches running shells); uninstall reverses both.

#[cfg(test)]
mod wrapper_install_tests;

use crate::digests;
use crate::paths;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

/// Where the shim is installed: `%AGFIX_HOME%\bin\agy.exe`.
pub fn wrapper_bin_path() -> PathBuf {
    paths::agfix_home().join("bin").join("agy.exe")
}

/// Where `wrapper-install` copies from: the agy-wrapper binary sitting next to
/// the running agfix executable (release builds ship both side by side).
pub fn wrapper_source_path() -> PathBuf {
    let exe = std::env::current_exe().unwrap_or_default();
    let dir = exe.parent().unwrap_or(Path::new(".")).to_path_buf();
    dir.join("agy-wrapper.exe")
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
    copy_wrapper_from(&wrapper_source_path(), &wrapper_bin_path())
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

/// Install the shim: copy binary, prepend user PATH.
pub fn run_install() -> Result<String, String> {
    install_copy().map_err(|e| format!("install copy failed: {e}"))?;
    let dir = wrapper_bin_path().parent().unwrap_or(Path::new(".")).to_path_buf();
    set_user_path(&dir, true).map_err(|e| format!("user PATH update failed: {e}"))?;
    Ok(format!(
        "wrapper installed at {}; its directory prepended to user PATH",
        wrapper_bin_path().display()
    ))
}

/// Remove the shim: strip user PATH entry first, then delete the binary.
pub fn run_uninstall() -> Result<String, String> {
    let dir = wrapper_bin_path().parent().unwrap_or(Path::new(".")).to_path_buf();
    set_user_path(&dir, false).map_err(|e| format!("user PATH update failed: {e}"))?;
    let bin = wrapper_bin_path();
    if bin.is_file() {
        std::fs::remove_file(&bin).map_err(|e| format!("removing {} failed: {e}", bin.display()))?;
    }
    Ok("wrapper removed from user PATH and uninstalled".to_string())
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