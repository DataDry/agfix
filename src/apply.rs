//! Patch application: plan, backup, atomic write, journal entry (IO layer).

use crate::clean;
use crate::digests;
use crate::journal;
use crate::patch::{self, count, replace_all_same_len, Rename};
use crate::paths;
use crate::state::{self, State};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

#[cfg(test)]
mod apply_tests;

pub const FROM_INELIGIBLE: &[u8] = b"ineligible";
pub const FROM_TIERS: &[u8] = b"ineligible_tiers";
// The target word is no longer a constant: every patch run generates a random
// single-letter rename (patch::pick_rename) and records it in the journal
// (`renamed_to`), so `status`/`plan_for` can find it later. Rationale:
// `inexigible` is the publicly known patched form — a
// signature scanner looking for that exact string would flag every binary.

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Plan {
    pub state: State,
    pub changes_ineligible: usize,
    pub changes_tiers: usize,
}

/// Derive a patch plan from raw bytes. `patched` is the expected renamed word
/// from the journal (None when unknown or absent). Refuses ambiguous states.
pub fn plan_for(data: &[u8], patched: Option<&[u8]>) -> Result<Plan, String> {
    let s_in = count(data, FROM_INELIGIBLE);
    let s_t = count(data, FROM_TIERS);
    let (p_i, p_t) = match patched {
        Some(w) => (count(data, w), count(data, &patch::tiers_of(w))),
        None => (0, 0),
    };
    let st = state::from_counts(s_in, s_t, p_i, p_t);
    match st {
        State::Stock => Ok(Plan { state: st, changes_ineligible: s_in, changes_tiers: s_t }),
        State::Patched => Err(format!("already patched ({} renamed occurrences present)", p_i + p_t)),
        State::PartiallyPatched => Err(format!(
            "partially patched / ambiguous state (stock={s_in}+{s_t}, patched={p_i}+{p_t}); refusing to write"
        )),
        State::NotApplicable => Err(
            "not applicable: neither stock nor renamed field names found — wrong file or unsupported build".to_string(),
        ),
        State::Unknown => Err("unknown state".to_string()),
    }
}

/// Write patched bytes atomically: verified backup of the original, then
/// temp+rename in the target dir. On Windows a running agy locks the image
/// and the rename fails with an error decorated by `lock_hint`.
pub fn write_patched(path: &Path, data: &[u8], original_sha: &str) -> std::io::Result<()> {
    paths::ensure_dirs()?;
    let backup_dir = paths::backups_dir().join(original_sha);
    std::fs::create_dir_all(&backup_dir)?;
    let backup = backup_dir.join("agy.exe.orig");

    // Never trust exists() alone: a truncated backup left by an interrupted
    // earlier run would later destroy the target during unpatch. The backup
    // must hash to its directory-name sha (review findings I-2/M-6).
    if !backup_matches(&backup, original_sha) {
        copy_file_verified(path, &backup_dir, original_sha)?;
    }

    let dir = path.parent().unwrap_or(Path::new("."));
    let tmp = dir.join(format!(".agfix-tmp-{}.tmp", std::process::id()));
    if let Err(e) = write_all_synced(&tmp, data) {
        let _ = std::fs::remove_file(&tmp); // no orphaned multi-hundred-MB temps (M-7)
        return Err(e);
    }

    // meta.json before the rename: unpatch matches backups against the
    // *current* file sha, so a meta left behind for an unpatched target is
    // harmless; removing it on failure keeps things tidy (M-5).
    let patched_sha = digests::bytes_sha256(data);
    let meta = serde_json::json!({ "patched_sha": patched_sha, "ts": now_ts() });
    let meta_path = backup_dir.join("meta.json");
    if let Err(e) = std::fs::write(&meta_path, serde_json::to_string_pretty(&meta).unwrap()) {
        let _ = std::fs::remove_file(&tmp);
        return Err(e);
    }

    if let Err(e) = replace_file(&tmp, path) {
        let _ = std::fs::remove_file(&tmp);
        let _ = std::fs::remove_file(&meta_path);
        return Err(lock_hint(e));
    }
    Ok(())
}

fn backup_matches(backup: &Path, expected_sha: &str) -> bool {
    backup.is_file()
        && digests::file_sha256(backup).map(|s| s == expected_sha).unwrap_or(false)
}

/// Copy `from` into backup_dir under a temp name, verify its sha256 equals
/// `expected_sha`, then rename into place. A file that changes between the
/// initial read and the copy fails verification loudly instead of silently
/// producing a wrong backup (M-6).
fn copy_file_verified(from: &Path, backup_dir: &Path, expected_sha: &str) -> std::io::Result<()> {
    let tmp = backup_dir.join(format!(".agfix-copy-{}.tmp", std::process::id()));
    let res = (|| -> std::io::Result<()> {
        copy_file(from, &tmp)?;
        let sha = digests::file_sha256(&tmp)?;
        if sha != expected_sha {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                format!(
                    "backup copy verification failed: copied {sha}, expected {expected_sha} (file changed during patch?)"
                ),
            ));
        }
        std::fs::rename(&tmp, backup_dir.join("agy.exe.orig"))?;
        Ok(())
    })();
    if res.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    res
}

/// Windows fails rename/delete of a running executable image with
/// ERROR_ACCESS_DENIED (5); plain open handles produce sharing/lock
/// violations (32/33). All three mean "something holds this file" —
/// decorate each with guidance (review I-4: error 5 was missed).
pub fn lock_hint(e: std::io::Error) -> std::io::Error {
    match e.raw_os_error() {
        Some(5) | Some(32) | Some(33) => std::io::Error::new(
            e.kind(),
            format!("{e} — close agy (or any process holding the file) and retry, or use --force-kill"),
        ),
        _ => e,
    }
}

/// Rename tmp over dst. std::fs::rename uses MoveFileExW(MOVEFILE_REPLACE_EXISTING)
/// on Windows and rename(2) on Unix — both atomically replace an existing dst.
/// The old remove+rename fallback was based on a false premise: it masked the
/// real error and opened a window where dst was gone (review I-3).
fn replace_file(tmp: &Path, dst: &Path) -> std::io::Result<()> {
    std::fs::rename(tmp, dst)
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

fn write_all_synced(tmp: &Path, data: &[u8]) -> std::io::Result<()> {
    let mut f = std::fs::File::create(tmp)?;
    f.write_all(data)?;
    f.sync_all()
}

fn now_ts() -> String {
    use std::time::{SystemTime, UNIX_EPOCH};
    let s = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs();
    format!("unix:{s}")
}

/// Kill running agy.exe processes for --force-kill; returns the count killed.
/// Uses tasklist/taskkill so no extra dependencies are needed (review I-7:
/// the flag used to be accepted and then silently ignored).
fn kill_agy_processes() -> usize {
    let out = match std::process::Command::new("tasklist")
        .args(["/FI", "IMAGENAME eq agy.exe", "/FO", "CSV", "/NH"])
        .output()
    {
        Ok(o) if o.status.success() => o.stdout,
        _ => return 0,
    };
    let mut killed = 0;
    for pid in parse_tasklist_pids(&String::from_utf8_lossy(&out)) {
        let ok = std::process::Command::new("taskkill")
            .args(["/PID", &pid, "/F"])
            .status()
            .map(|s| s.success())
            .unwrap_or(false);
        if ok {
            killed += 1;
        }
    }
    killed
}

/// Extract PIDs from `tasklist /FO CSV` output. Each row looks like
/// "agy.exe","1234","Console","1","50,000 K"; splitting on the quote
/// character and dropping empties/commas yields the fields.
fn parse_tasklist_pids(csv: &str) -> Vec<String> {
    csv.lines()
        .filter_map(|line| {
            let fields: Vec<&str> = line
                .split('"')
                .map(str::trim)
                .filter(|f| !f.is_empty() && *f != ",")
                .collect();
            fields.get(1).map(|s| s.to_string())
        })
        .filter(|pid| !pid.is_empty() && pid.chars().all(|c| c.is_ascii_digit()))
        .collect()
}

/// Full patch orchestration: read → plan → generate random rename → write →
/// journal, serialized against concurrent writers by the cross-process lock
/// (see [`crate::lock`]): two racing patches would each pick a different
/// random word and fight over the file. After a successful patch, stale
/// backups are pruned best-effort (see [`crate::clean`]).
pub fn run_patch(target: &Path, force_kill: bool) -> Result<String, String> {
    // Make the target absolute BEFORE anything reaches the journal (review
    // C-1): a relative `--file` path would be resolved against whatever CWD
    // a later `clean` runs in, and a missed resolve = deletion of the only
    // rollback. Plain join, NOT canonicalize — see [`absolute_target`].
    let owned_target;
    let target: &Path = match std::env::current_dir() {
        Ok(cwd) if !target.is_absolute() => {
            owned_target = absolute_target(target, &cwd);
            &owned_target
        }
        _ => target,
    };
    if !target.is_file() {
        return Err(format!("target not found: {}", target.display()));
    }
    if force_kill {
        let killed = kill_agy_processes();
        if killed > 0 {
            // Give Windows a moment to release the image file.
            std::thread::sleep(std::time::Duration::from_millis(1500));
        }
    }
    let (msg, sha_after) = crate::lock::with_patch_lock(|| patch_locked(target))
        .map_err(|e| e.to_string())?;
    // Best-effort prune AFTER the lock is released. The pin (the fresh sha we
    // just computed) keeps the new backup even when the journal append itself
    // failed (review focus 1). Cleanup must never fail the host operation.
    let msg = match clean::prune_after(&paths::agfix_home(), &[(target, sha_after.as_str())]) {
        Ok(rep) if !rep.removed.is_empty() => format!(
            "{msg}; pruned {} stale backup(s), freed {}",
            rep.removed.len(),
            clean::fmt_bytes(rep.freed_bytes)
        ),
        _ => msg,
    };
    Ok(msg)
}

/// Join a possibly-relative target onto `cwd` — review C-1. Plain join, NOT
/// canonicalize: Windows canonicalization adds a `\\?\` verbatim prefix that
/// would desync the journal's exact-string matching (the wrapper and status
/// compare journal `file` strings verbatim).
fn absolute_target(target: &Path, cwd: &Path) -> PathBuf {
    if target.is_absolute() {
        target.to_path_buf()
    } else {
        cwd.join(target)
    }
}

/// Patch body, executed while holding the patch lock. Returns
/// `(message, sha_after)` so the caller can pin the fresh backup when
/// pruning; io::Result so the lock guard wraps it; user-facing messages keep
/// their `run_patch` prefixes via the map_err calls below.
fn patch_locked(target: &Path) -> std::io::Result<(String, String)> {
    let mut data = std::fs::read(target).map_err(|e| {
        let e = lock_hint(e);
        std::io::Error::new(e.kind(), format!("read failed: {e}"))
    })?;
    let original_sha = digests::bytes_sha256(&data);
    let file_s = target.display().to_string();

    // Word from a previous patch (if the newest entry for this file is a
    // patch): lets an already-patched binary be recognized (idempotency) and
    // mixed states be refused.
    let patched_word = journal::latest_for(&file_s)
        .filter(|e| e.action == "patch")
        .and_then(|e| e.renamed_to)
        .map(String::into_bytes);
    let plan = plan_for(&data, patched_word.as_deref())
        .map_err(std::io::Error::other)?;

    // Random same-length rename that does not already occur in the binary —
    // a collision would make the state machine unable to tell the patched
    // word from stock occurrences.
    let (rename, to_i, to_t) = pick_noncolliding(&data).map_err(std::io::Error::other)?;

    let n1 = replace_all_same_len(&mut data, FROM_INELIGIBLE, &to_i);
    let n2 = replace_all_same_len(&mut data, FROM_TIERS, &to_t);
    debug_assert_eq!(n1, plan.changes_ineligible);
    debug_assert_eq!(n2, plan.changes_tiers);

    write_patched(target, &data, &original_sha)
        .map_err(|e| std::io::Error::new(e.kind(), format!("write failed: {e}")))?;

    // The journal entry is what lets `status` detect a later auto-update
    // (review I-1: production never wrote one, so update detection was dead)
    // and lets `status` find the random word (design change 2026-12-15).
    let word = String::from_utf8_lossy(&to_i).into_owned();
    let sha_after = digests::bytes_sha256(&data);
    let mut journal_note = String::new();
    if let Err(e) = journal::append(&journal::Entry {
        ts: now_ts(),
        action: "patch".into(),
        file: file_s,
        sha_before: original_sha.clone(),
        sha_after: sha_after.clone(),
        renamed_to: Some(word.clone()),
    }) {
        journal_note = format!(" (warning: journal append failed: {e})");
    }

    Ok((
        format!(
            "patched {}: {}x ineligible→{word}, {}x ineligible_tiers→{word}_tiers (letter '{}'→'{}' at position {}); backup at backups/{}{journal_note}",
            target.display(), n1, n2,
            char::from(patch::STOCK_WORD[rename.pos]), char::from(rename.letter), rename.pos,
            original_sha
        ),
        sha_after,
    ))
}

/// Pick a rename whose result does not already occur in `data`. On collision
/// reseed deterministically (splitmix64 step); 32 attempts is far beyond any
/// realistic collision rate for 10-byte words inside a binary.
fn pick_noncolliding(data: &[u8]) -> Result<(Rename, Vec<u8>, Vec<u8>), String> {
    let base = patch::entropy_u64();
    for attempt in 0..32u64 {
        let seed = if attempt == 0 { base } else { splitmix64(base ^ attempt) };
        let rename = patch::pick_rename(seed);
        let to_i = patch::apply_rename(patch::STOCK_WORD, &rename);
        let to_t = patch::tiers_of(&to_i);
        if count(data, &to_i) == 0 && count(data, &to_t) == 0 {
            return Ok((rename, to_i, to_t));
        }
    }
    Err("could not generate a non-colliding rename word (32 attempts)".to_string())
}

fn splitmix64(x: u64) -> u64 {
    let mut z = x.wrapping_add(0x9E37_79B9_7F4A_7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}
