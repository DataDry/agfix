//! Wrapper decision core: what the PATH-shim agy.exe does on every launch.
//!
//! The shim re-patches the real binary whenever the on-disk bytes no longer
//! match the journal's last patched sha (an auto-update replaced them), then
//! execs the real agy. Pure decision logic lives here so it stays testable
//! without touching the filesystem.

#[cfg(test)]
mod wrapper_tests;

use crate::journal;

/// What the wrapper must do before exec'ing the real agy.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    /// On-disk binary matches the journal's last patched sha: exec as-is.
    Skip,
    /// Binary changed (auto-update) or was never patched: re-patch first.
    Patch,
}

/// `Skip` iff the newest journal entry for this file is a patch whose
/// `sha_after` equals the current file sha; anything else (missing entry,
/// other action, stale sha) demands a re-patch.
pub fn classify(current_sha: &str, entry: Option<&journal::Entry>) -> Action {
    match entry {
        Some(e) if e.action == "patch" && e.sha_after == current_sha => Action::Skip,
        _ => Action::Patch,
    }
}

/// True when a failed `run_patch` should be treated as "a peer already
/// healed the binary": between our journal read and our lock acquisition, a
/// concurrent wrapper may have patched the file and appended its entry. Only
/// a newest entry whose `sha_after` matches the on-disk sha counts — a stale
/// sha or a non-patch action means the state is genuinely unknown and the
/// caller must keep its fail-closed behavior.
pub fn peer_healed(current_sha: &str, entry: Option<&journal::Entry>) -> bool {
    classify(current_sha, entry) == Action::Skip
}
