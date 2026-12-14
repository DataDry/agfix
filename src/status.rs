//! Human-readable state report for a target binary.

use crate::digests;
use crate::journal;
use crate::patch::{self, count};
use crate::state::{self, State};
use std::path::Path;

pub fn run(target: &Path) -> String {
    let mut out = String::new();
    out.push_str(&format!("target: {}\n", target.display()));

    let Ok(data) = std::fs::read(target) else {
        out.push_str("state: unreadable\n");
        return out;
    };

    let file_s = target.display().to_string();
    let last = journal::latest_for(&file_s);
    // The patched word is random per run — recover it from the newest patch
    // entry for this file (design change 2026-12-15). If the journal is gone,
    // a patched binary reads as NotApplicable; `unpatch` still works because
    // it matches backups by sha, not by word.
    let patched_word = last
        .as_ref()
        .filter(|e| e.action == "patch")
        .and_then(|e| e.renamed_to.as_deref())
        .map(str::as_bytes);
    let s_in = count(&data, b"ineligible");
    let s_t = count(&data, b"ineligible_tiers");
    let (p_i, p_t) = match patched_word {
        Some(w) => (count(&data, w), count(&data, &patch::tiers_of(w))),
        None => (0, 0),
    };
    let st = state::from_counts(s_in, s_t, p_i, p_t);
    out.push_str(&format!(
        "state: {:?} (stock {}+{}, renamed {}+{})\n",
        st, s_in, s_t, p_i, p_t
    ));

    if let Some(v) = digests::go_version(&data) {
        out.push_str(&format!("go: {v}\n"));
    }
    out.push_str(&format!("sha256: {}\n", digests::bytes_sha256(&data)));

    match last {
        Some(l) => {
            out.push_str(&format!("last action: {} at {}\n", l.action, l.ts));
            if l.action == "patch" && l.sha_after != digests::bytes_sha256(&data) {
                out.push_str("note: file changed since patch (updated?) — re-patch required\n");
            }
        }
        None => out.push_str("journal: no entries for this file\n"),
    }

    // Journal tail (last 3 entries for this file)
    let entries: Vec<_> = journal::read_all().into_iter().filter(|e| e.file == file_s).collect();
    if !entries.is_empty() {
        out.push_str("recent journal:\n");
        for e in entries.iter().rev().take(3) {
            out.push_str(&format!("  {} {} {}→{}\n", e.ts, e.action, short8(&e.sha_before), short8(&e.sha_after)));
        }
    }

    match st {
        State::Stock => out.push_str("verdict: stock binary — `agfix patch` to apply\n"),
        State::Patched => out.push_str("verdict: patched\n"),
        State::PartiallyPatched => out.push_str("verdict: PARTIALLY patched — ambiguous, do not patch; restore from backup or reinstall\n"),
        State::NotApplicable => out.push_str("verdict: not applicable (field names not found)\n"),
        State::Unknown => out.push_str("verdict: unknown\n"),
    }
    out
}

/// First 8 characters, char-boundary safe — journal entries can be
/// hand-edited, and byte-slicing a multibyte sha panicked (review M-1).
fn short8(s: &str) -> String {
    s.chars().take(8).collect()
}
