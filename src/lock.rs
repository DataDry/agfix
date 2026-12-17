//! Cross-process serialization of patch writes (lockfile under AGFIX_HOME).
//!
//! Two wrapper invocations (or a wrapper and a manual `agfix patch`) can race
//! on the same binary; without serialization they would each generate a
//! different random rename word and fight over the file. Existence of the
//! lock file is the lock: created with `create_new`, its mtime detects crashed
//! holders (stale threshold), and the guard removes it on drop.

#[cfg(test)]
mod lock_tests;

use crate::paths;
use std::io::{Error, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const DEFAULT_DEADLINE: Duration = Duration::from_secs(15);
/// Stale threshold. Assumption (review M-1): a legitimate patch holds the
/// lock well under this — hashing plus a rename of a ~300 MB binary takes
/// well under a second — so a live holder is never reclaimed as stale. If a
/// holder ever exceeded it, a peer would reclaim the lock and both could
/// write; accepted, with huge margin.
const DEFAULT_STALE_AFTER: Duration = Duration::from_secs(60);
const POLL_INTERVAL: Duration = Duration::from_millis(250);

/// Run `f` while holding the patch lock under `paths::agfix_home()`.
pub fn with_patch_lock<R>(f: impl FnOnce() -> std::io::Result<R>) -> std::io::Result<R> {
    with_patch_lock_at(&paths::agfix_home(), f)
}

/// Same as [`with_patch_lock`] with the lock home injected (tests).
pub(crate) fn with_patch_lock_at<R>(
    home: &Path,
    f: impl FnOnce() -> std::io::Result<R>,
) -> std::io::Result<R> {
    let guard = acquire_at(home, DEFAULT_DEADLINE, DEFAULT_STALE_AFTER)?;
    let res = f();
    drop(guard);
    res
}

/// Acquire the lock file `home/patch.lock`, retrying until `deadline` and
/// reclaiming locks older than `stale_after`. A timeout is an Err mentioning
/// "patch lock held"; other filesystem errors propagate unchanged. The home
/// directory is created first: on a fresh machine it does not exist yet, and
/// the lock must not die with a bare os error 3 (review finding).
pub(crate) fn acquire_at(
    home: &Path,
    deadline: Duration,
    stale_after: Duration,
) -> std::io::Result<LockGuard> {
    std::fs::create_dir_all(home).map_err(|e| {
        Error::other(format!("cannot create agfix home {}: {e}", home.display()))
    })?;
    let path = home.join("patch.lock");
    let start = SystemTime::now();
    loop {
        match std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
        {
            Ok(mut f) => {
                let ts = SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .unwrap_or_default()
                    .as_secs();
                let _ = writeln!(f, "{} unix:{ts}", std::process::id());
                return Ok(LockGuard { path });
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                if is_stale(&path, stale_after) {
                    let _ = std::fs::remove_file(&path);
                    continue;
                }
                if start.elapsed().unwrap_or_default() >= deadline {
                    return Err(Error::other(format!(
                        "patch lock held: {} (deadline exceeded; if no agfix/agy process is running, remove the file)",
                        path.display()
                    )));
                }
                std::thread::sleep(POLL_INTERVAL);
            }
            Err(e) => return Err(e),
        }
    }
}

/// A lock file whose metadata cannot be read (gone or unparsable mtime) is
/// treated as stale: the caller retries creation, which fails loudly if the
/// file reappears legitimately.
fn is_stale(path: &Path, stale_after: Duration) -> bool {
    match std::fs::metadata(path).and_then(|m| m.modified()) {
        Ok(modified) => SystemTime::now()
            .duration_since(modified)
            .map(|age| age > stale_after)
            .unwrap_or(true),
        Err(_) => true,
    }
}

/// Removes the lock file when dropped.
#[derive(Debug)]
pub(crate) struct LockGuard {
    path: PathBuf,
}

impl Drop for LockGuard {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
    }
}
