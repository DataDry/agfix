//! Backup hygiene: prune superseded stock-binary backups.
//!
//! Criterion (conservative): a backup survives iff its `meta.patched_sha`
//! matches the current sha of a file on disk — journal paths plus, for the
//! manual sweep only, the default agy location (a lost-journal safety net).
//! Everything else can never serve `unpatch` again and is deleted.
//!
//! Sweeps run under the patch lock (review I-1): a patch mid-rename would
//! otherwise look like "target still stock" to the hash phase while its
//! fresh backup's meta.json is already on disk — and get pruned, losing the
//! only rollback. The unpatch direction needs no special care: a restored
//! target matches its own backup by definition. Hook callers ignore errors,
//! so a contended lock can only delay pruning, never fail patch/unpatch.

#[cfg(test)]
mod clean_tests;

use crate::{digests, journal, paths};
use std::collections::HashSet;
use std::io;
use std::path::{Path, PathBuf};

/// One backup removed by a sweep (dry runs report what WOULD be removed).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemovedBackup {
    pub sha: String,
    pub bytes: u64,
}

/// Outcome of one sweep. `removed` holds actual removals (or would-be
/// removals in dry mode); `failed` lists directories whose deletion errored
/// and are NOT counted in `removed`/`freed_bytes`.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Report {
    pub removed: Vec<RemovedBackup>,
    pub kept_in_use: usize,
    /// Backup dirs with unusable meta.json or a missing agy.exe.orig —
    /// cannot be judged, so never deleted.
    pub kept_unknown: Vec<String>,
    pub freed_bytes: u64,
    pub failed: Vec<String>,
}

/// Manual sweep (the `clean` command): journal paths + the default agy
/// location as a lost-journal safety net. Public API per the plan; the CLI
/// entry below shares [`sweep_locked`].
pub fn sweep(home: &Path) -> Result<Report, String> {
    sweep_locked(home, false)
}

/// The manual sweep body under the patch lock (review I-1), with `dry_run`
/// selecting preview mode.
fn sweep_locked(home: &Path, dry_run: bool) -> Result<Report, String> {
    crate::lock::with_patch_lock(|| {
        sweep_inner(
            &home.join("backups"),
            &home.join("journal.jsonl"),
            &[],
            true, // with_default: the lost-journal safety net
            dry_run,
            &digests::file_sha256,
        )
        .map_err(io::Error::other)
    })
    .map_err(|e| e.to_string())
}

/// Auto-prune hook (runs after a successful patch/unpatch): journal paths +
/// `pinned` only — no default-agy net, because the operation just touched
/// its target and passes its fresh sha as a pin. The pin keeps the new
/// backup even when the journal append itself failed. Best-effort: callers
/// ignore `Err` so cleanup can never fail the host operation. Serialized by
/// the patch lock like [`run`] (review I-1); under contention it waits out
/// the lock deadline and then reports Err, which the hooks swallow.
pub fn prune_after(home: &Path, pinned: &[(&Path, &str)]) -> Result<Report, String> {
    crate::lock::with_patch_lock(|| {
        sweep_inner(
            &home.join("backups"),
            &home.join("journal.jsonl"),
            pinned,
            false,
            false,
            &digests::file_sha256,
        )
        .map_err(io::Error::other)
    })
    .map_err(|e| e.to_string())
}

/// Human-readable size: decimal units, one decimal place ("308.2 MB", "1.5 GB").
pub fn fmt_bytes(b: u64) -> String {
    let f = b as f64;
    if f >= 1e9 {
        format!("{:.1} GB", f / 1e9)
    } else {
        let mb = f / 1e6;
        // Review M-2: just under 1 GB but rounding up to 1000.0 MB renders
        // as GB — "1000.0 MB" is a misleading display.
        if mb >= 999.95 {
            format!("{:.1} GB", mb / 1000.0)
        } else {
            format!("{:.1} MB", mb)
        }
    }
}

/// Summary tail of a report (review M-3: extracted for testability — a total
/// delete failure must not read as "nothing to prune").
fn tail(rep: &Report, dry_run: bool) -> String {
    if !rep.removed.is_empty() {
        if dry_run {
            format!(
                "{} backup(s) would be removed ({} kept in use)",
                rep.removed.len(),
                rep.kept_in_use
            )
        } else {
            format!(
                "pruned {} backup(s), freed {} ({} kept in use)",
                rep.removed.len(),
                fmt_bytes(rep.freed_bytes),
                rep.kept_in_use
            )
        }
    } else if !rep.failed.is_empty() {
        format!(
            "pruned nothing ({} removal(s) failed, {} kept in use)",
            rep.failed.len(),
            rep.kept_in_use
        )
    } else if rep.kept_in_use > 0 {
        format!("nothing to prune ({} backup(s) in use)", rep.kept_in_use)
    } else {
        "nothing to prune".to_string()
    }
}

/// CLI entry (`agfix clean [--dry-run]`): sweep the default home and format
/// the report. `dry_run` previews without deleting. Runs under the patch
/// lock (review I-1) so a patch mid-rename is never raced by a deletion.
pub fn run(dry_run: bool) -> Result<String, String> {
    let rep = sweep_locked(&paths::agfix_home(), dry_run)?;
    let mut out = String::new();
    for r in &rep.removed {
        let verb = if dry_run { "would remove" } else { "removed" };
        out.push_str(&format!(
            "{verb} backups/{sha}… ({bytes})\n",
            sha = &r.sha[..16.min(r.sha.len())],
            bytes = fmt_bytes(r.bytes)
        ));
    }
    for name in &rep.kept_unknown {
        out.push_str(&format!("kept {name} (unverifiable meta — left in place)\n"));
    }
    out.push_str(&tail(&rep, dry_run));
    if !rep.failed.is_empty() {
        out.push_str(&format!(
            "\nWARNING: could not remove: {}",
            rep.failed.join(", ")
        ));
    }
    Ok(out)
}

/// The whole sweep with every dependency injected: `hash` is a test seam
/// (the real one is [`digests::file_sha256`]), `dry` reports without
/// deleting, `with_default` adds [`paths::agy_exe`] to the path set.
fn sweep_inner(
    backups_dir: &Path,
    journal_path: &Path,
    pinned: &[(&Path, &str)],
    with_default: bool,
    dry: bool,
    hash: &dyn Fn(&Path) -> io::Result<String>,
) -> Result<Report, String> {
    let mut on_disk: HashSet<String> = HashSet::new();
    let mut seen_paths: HashSet<String> = HashSet::new();
    for (p, sha) in pinned {
        on_disk.insert((*sha).to_string());
        seen_paths.insert(p.to_string_lossy().to_lowercase());
    }

    // Paths whose current shas decide usefulness: every journal file, plus
    // the default agy location when sweeping manually.
    let mut candidates: Vec<String> = Vec::new();
    for e in journal::read_all_at(journal_path) {
        // Review C-1 hardening: a legacy entry written from a relative
        // `--file` path cannot be resolved from this CWD — a missed resolve
        // would delete the only rollback. Refuse to prune anything.
        if !Path::new(&e.file).is_absolute() {
            return Err(format!(
                "journal entry with relative path '{}' cannot be resolved from this directory — refusing to prune; rerun `agfix patch` on that file to rewrite it absolute, or remove the stale line from journal.jsonl",
                e.file
            ));
        }
        if !candidates.contains(&e.file) {
            candidates.push(e.file);
        }
    }
    if with_default && let Some(p) = paths::agy_exe() {
        let s = p.to_string_lossy().into_owned();
        if !candidates.contains(&s) {
            candidates.push(s);
        }
    }

    for file in &candidates {
        let key = file.to_lowercase();
        if seen_paths.contains(&key) {
            continue;
        }
        let p = PathBuf::from(file);
        if !p.is_file() {
            continue; // missing files contribute nothing
        }
        match hash(&p) {
            Ok(sha) => {
                on_disk.insert(sha);
                seen_paths.insert(key);
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => {
                return Err(format!("cannot hash {file}: {e} — sweep aborted, nothing deleted"))
            }
        }
    }

    let mut report = Report::default();
    let rd = match std::fs::read_dir(backups_dir) {
        Ok(rd) => rd,
        // Review M-4: only a MISSING dir means "nothing to do"; any other
        // failure (a file in its place, access denied) must surface.
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(report),
        Err(e) => {
            return Err(format!(
                "cannot read backups dir {}: {e}",
                backups_dir.display()
            ))
        }
    };
    for entry in rd.flatten() {
        let dir = entry.path();
        if !dir.is_dir() {
            continue;
        }
        let name = entry.file_name().to_string_lossy().into_owned();
        let patched = std::fs::read_to_string(dir.join("meta.json"))
            .ok()
            .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok())
            .and_then(|v| v["patched_sha"].as_str().map(String::from));
        let Some(patched) = patched else {
            report.kept_unknown.push(name);
            continue;
        };
        let orig = dir.join("agy.exe.orig");
        if !orig.is_file() {
            report.kept_unknown.push(name);
            continue;
        }
        if on_disk.contains(&patched) {
            report.kept_in_use += 1;
            continue;
        }
        let bytes = std::fs::metadata(&orig).map(|m| m.len()).unwrap_or(0);
        report.removed.push(RemovedBackup { sha: name, bytes });
    }

    if dry {
        report.freed_bytes = report.removed.iter().map(|r| r.bytes).sum();
    } else {
        for r in &report.removed {
            match std::fs::remove_dir_all(backups_dir.join(&r.sha)) {
                Ok(()) => report.freed_bytes += r.bytes,
                Err(_) => report.failed.push(r.sha.clone()),
            }
        }
        // Only actual removals count; failed deletions stay visible in `failed`.
        report.removed.retain(|r| !report.failed.contains(&r.sha));
    }
    Ok(report)
}
