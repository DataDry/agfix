//! Append-only JSONL journal of patch/unpatch actions.

use crate::paths;
use serde::{Deserialize, Serialize};
use std::io::Write;
use std::path::Path;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Entry {
    pub ts: String,
    pub action: String,
    pub file: String,
    pub sha_before: String,
    pub sha_after: String,
    /// For `patch` entries: the random renamed word written into the binary,
    /// so `status`/`plan_for` can find it later (the word is generated per
    /// run and no longer hardcoded). Absent in legacy entries and non-patch
    /// actions — hence Option + serde default.
    #[serde(default)]
    pub renamed_to: Option<String>,
}

pub fn append(e: &Entry) -> std::io::Result<()> {
    paths::ensure_dirs()?;
    let mut f = std::fs::OpenOptions::new().create(true).append(true).open(paths::journal_path())?;
    writeln!(f, "{}", serde_json::to_string(e).unwrap())
}

/// Read all valid entries; corrupt lines are skipped silently.
pub fn read_all() -> Vec<Entry> {
    read_all_at(&paths::journal_path())
}

/// [`read_all`] against an explicit path — lets callers with an injected
/// home (unit tests) avoid the env-dependent [`paths::journal_path`].
pub fn read_all_at(path: &Path) -> Vec<Entry> {
    let Ok(text) = std::fs::read_to_string(path) else {
        return Vec::new();
    };
    text.lines().filter_map(|l| serde_json::from_str::<Entry>(l).ok()).collect()
}

pub fn latest_for(file: &str) -> Option<Entry> {
    read_all().into_iter().rev().find(|e| e.file == file)
}
