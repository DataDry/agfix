//! Unpatch: restore the original binary from backup with verification.

use crate::clean;
use crate::apply::lock_hint;
use crate::digests;
use crate::journal;
use crate::paths;
use std::io::{Read, Write};
use std::path::Path;

/// Find the newest backup whose meta.json patched_sha matches the current
/// file. Returns (current_sha, original_sha, backup_path).
fn find_backup_for(target: &Path) -> Result<(String, String, std::path::PathBuf), String> {
    let backups = paths::backups_dir();
    let Ok(rd) = std::fs::read_dir(&backups) else {
        return Err("no backup found — was the binary ever patched with agfix?".to_string());
    };
    let current_sha = digests::file_sha256(target).map_err(|e| format!("cannot hash target: {e}"))?;

    let mut candidates: Vec<(std::time::SystemTime, String)> = Vec::new();
    for entry in rd.flatten() {
        let sha = entry.file_name().to_string_lossy().into_owned();
        let meta_path = entry.path().join("meta.json");
        let backup_path = entry.path().join("agy.exe.orig");
        if !backup_path.is_file() {
            continue;
        }
        let Ok(meta_text) = std::fs::read_to_string(&meta_path) else { continue };
        let Ok(meta) = serde_json::from_str::<serde_json::Value>(&meta_text) else { continue };
        if meta["patched_sha"].as_str() == Some(current_sha.as_str()) {
            let mtime = entry.metadata().and_then(|m| m.modified()).unwrap_or(std::time::UNIX_EPOCH);
            candidates.push((mtime, sha));
        }
    }
    if candidates.is_empty() {
        return Err(format!(
            "no backup found — file changed externally or never patched (current sha {})",
            &current_sha[..16.min(current_sha.len())]
        ));
    }
    candidates.sort_unstable_by_key(|(t, _)| std::cmp::Reverse(*t));
    let (_, sha) = candidates.remove(0);
    Ok((current_sha, sha.clone(), backups.join(sha).join("agy.exe.orig")))
}

pub fn run_unpatch(target: &Path) -> Result<String, String> {
    if !target.is_file() {
        return Err(format!("target not found: {}", target.display()));
    }
    let (current_sha, orig_sha, backup) = find_backup_for(target)?;

    // Verify the backup itself before letting it touch the target: a
    // truncated backup from an interrupted run must never overwrite a
    // working binary (review I-2).
    let backup_sha = digests::file_sha256(&backup).map_err(|e| format!("cannot hash backup: {e}"))?;
    if backup_sha != orig_sha {
        return Err(format!(
            "backup integrity check FAILED (backup sha {backup_sha} != expected {orig_sha}) — refusing to restore; reinstall the Antigravity CLI instead"
        ));
    }

    // Copy backup → temp → rename over target (same atomic pattern as patch).
    let dir = target.parent().unwrap_or(Path::new("."));
    let tmp = dir.join(format!(".agfix-restore-{}.tmp", std::process::id()));
    if let Err(e) = copy_file(&backup, &tmp) {
        let _ = std::fs::remove_file(&tmp);
        return Err(format!("copy backup failed: {e}"));
    }
    if let Err(e) = replace_file(&tmp, target) {
        let _ = std::fs::remove_file(&tmp);
        return Err(format!("write failed: {}", lock_hint(e)));
    }

    // Verify restoration.
    let restored_sha = digests::file_sha256(target).map_err(|e| format!("verify failed: {e}"))?;
    if restored_sha != orig_sha {
        return Err(format!(
            "verification FAILED: restored sha {restored_sha} != original {orig_sha}"
        ));
    }

    let _ = journal::append(&journal::Entry {
        ts: now_ts(),
        action: "unpatch".into(),
        file: target.display().to_string(),
        sha_before: current_sha, // the real patched sha (review M-4)
        sha_after: orig_sha.clone(),
        renamed_to: None,
    });

    // Best-effort prune: the restored stock file no longer matches this
    // backup's patched_sha, so it is dead weight the moment it is back.
    // Cleanup must never fail unpatch.
    let _ = clean::prune_after(&paths::agfix_home(), &[(target, orig_sha.as_str())]);

    Ok(format!(
        "restored original binary (sha {}) from backup; verified byte-exact",
        &orig_sha[..16.min(orig_sha.len())]
    ))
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

/// Atomic replace; see apply::replace_file for why no remove+rename fallback.
fn replace_file(tmp: &Path, dst: &Path) -> std::io::Result<()> {
    std::fs::rename(tmp, dst)
}

fn now_ts() -> String {
    use std::time::{SystemTime, UNIX_EPOCH};
    let s = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs();
    format!("unix:{s}")
}
