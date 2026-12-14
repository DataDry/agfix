//! Patch application: plan, backup, atomic write, journal hook (IO layer).

use crate::digests;
use crate::patch::{count, replace_all_same_len};
use crate::paths;
use crate::state::{self, State};
use std::io::{Read, Write};
use std::path::Path;

pub const FROM_INELIGIBLE: &[u8] = b"ineligible";
pub const TO_INELIGIBLE: &[u8] = b"inexigible";
pub const FROM_TIERS: &[u8] = b"ineligible_tiers";
pub const TO_TIERS: &[u8] = b"inexigible_tiers";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Plan {
    pub state: State,
    pub changes_ineligible: usize,
    pub changes_tiers: usize,
}

/// Derive a patch plan from raw bytes. Refuses ambiguous states.
pub fn plan_for(data: &[u8]) -> Result<Plan, String> {
    let s_in = count(data, FROM_INELIGIBLE);
    let s_t = count(data, FROM_TIERS);
    let p_i = count(data, TO_INELIGIBLE);
    let p_t = count(data, TO_TIERS);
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

/// Write patched bytes atomically: backup original, temp+rename in same dir.
/// Returns the sha256 of the original file. On Windows sharing violations
/// (file locked by a running agy), returns Err with a "close agy" hint.
pub fn write_patched(path: &Path, data: &[u8], original_sha: &str) -> std::io::Result<()> {
    paths::ensure_dirs()?;
    let backup_dir = paths::backups_dir().join(original_sha);
    std::fs::create_dir_all(&backup_dir)?;
    let backup = backup_dir.join("agy.exe.orig");
    if !backup.exists() {
        copy_file(path, &backup)?;
    }

    let dir = path.parent().unwrap_or(Path::new("."));
    let tmp = dir.join(format!(".agfix-tmp-{}.tmp", std::process::id()));
    {
        let mut f = std::fs::File::create(&tmp)?;
        f.write_all(data)?;
        f.sync_all()?;
    }
    match replace_file(&tmp, path) {
        Ok(()) => {}
        Err(e) => {
            let _ = std::fs::remove_file(&tmp);
            return Err(lock_hint(e));
        }
    }

    let patched_sha = digests::bytes_sha256(data);
    let meta = serde_json::json!({ "patched_sha": patched_sha, "ts": now_ts() });
    std::fs::write(backup_dir.join("meta.json"), serde_json::to_string_pretty(&meta).unwrap())?;
    Ok(())
}

fn lock_hint(e: std::io::Error) -> std::io::Error {
    // ERROR_SHARING_VIOLATION (32) / ERROR_LOCK_VIOLATION (33) surface as
    // ErrorKind::Other on Windows; append guidance for those.
    if e.raw_os_error() == Some(32) || e.raw_os_error() == Some(33) {
        std::io::Error::new(
            e.kind(),
            format!("{e} — close agy (or any process holding the file) and retry, or use --force-kill"),
        )
    } else {
        e
    }
}

/// Rename tmp over dst, replacing dst if it exists (Windows-safe via remove+rename).
fn replace_file(tmp: &Path, dst: &Path) -> std::io::Result<()> {
    match std::fs::rename(tmp, dst) {
        Ok(()) => Ok(()),
        Err(_e) if dst.exists() => {
            // Windows: rename over existing file fails; remove then rename.
            std::fs::remove_file(dst)?;
            std::fs::rename(tmp, dst)
        }
        Err(e) => Err(e),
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

fn now_ts() -> String {
    use std::time::{SystemTime, UNIX_EPOCH};
    let s = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs();
    format!("unix:{s}")
}

/// Full patch orchestration: read → plan → write → (journal appended by caller/main).
pub fn run_patch(target: &Path, _force_kill: bool) -> Result<String, String> {
    if !target.is_file() {
        return Err(format!("target not found: {}", target.display()));
    }
    let mut data = std::fs::read(target).map_err(|e| format!("read failed: {e}"))?;
    let original_sha = digests::bytes_sha256(&data);
    let plan = plan_for(&data)?;

    let n1 = replace_all_same_len(&mut data, FROM_INELIGIBLE, TO_INELIGIBLE);
    let n2 = replace_all_same_len(&mut data, FROM_TIERS, TO_TIERS);
    debug_assert_eq!(n1, plan.changes_ineligible);
    debug_assert_eq!(n2, plan.changes_tiers);

    write_patched(target, &data, &original_sha).map_err(|e| format!("write failed: {e}"))?;

    Ok(format!(
        "patched {}: {}x ineligible→inexigible, {}x ineligible_tiers→inexigible_tiers; backup at backups/{}",
        target.display(), n1, n2, original_sha
    ))
}
