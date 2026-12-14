//! Same-length byte replacement core (pure, no IO).

#[cfg(test)]
mod patch_tests;

/// Count non-overlapping occurrences of `needle` that are NOT immediately
/// followed by `_` (so that replacing `ineligible` does not corrupt the
/// longer field name `ineligible_tiers`). Ruling: boundary = `_` only —
/// protobuf field names in this binary are delimited by length prefixes, not
/// word characters, and `_` is the only suffix shared between our two needles.
pub fn count(data: &[u8], needle: &[u8]) -> usize {
    if needle.is_empty() {
        return 0;
    }
    let mut n = 0;
    let mut i = 0;
    while i + needle.len() <= data.len() {
        if &data[i..i + needle.len()] == needle {
            let after = data.get(i + needle.len());
            let boundary = match after {
                None => true,
                Some(&b) => b != b'_',
            };
            if boundary {
                n += 1;
                i += needle.len();
                continue;
            }
        }
        i += 1;
    }
    n
}

/// Replace every boundary-checked occurrence of `from` with `to` (same length
/// required). Returns the number of replacements.
pub fn replace_all_same_len(data: &mut [u8], from: &[u8], to: &[u8]) -> usize {
    debug_assert_eq!(from.len(), to.len());
    if from.is_empty() || from.len() != to.len() {
        return 0;
    }
    let mut count = 0;
    let mut i = 0;
    while i + from.len() <= data.len() {
        if &data[i..i + from.len()] == from {
            let after = data.get(i + from.len());
            let boundary = match after {
                None => true,
                Some(&b) => b != b'_',
            };
            if boundary {
                data[i..i + to.len()].copy_from_slice(to);
                count += 1;
                i += to.len();
                continue;
            }
        }
        i += 1;
    }
    count
}

// --- random single-letter rename (design change 2026-12-15) ---
//
// `inexigible` is the publicly known patched form. A scanner
// looking for that exact string would flag every binary we patch, so each
// `agfix patch` run now generates a different same-length word instead:
// one random position (never SIGNATURE_POS — there the letter stays `l`,
// exactly as in stock) and one random letter different from the stock one.

/// Stock field name the rename targets. Lives here so `pick_rename` /
/// `apply_rename` stay pure and self-contained.
pub const STOCK_WORD: &[u8] = b"ineligible";

/// Index of the letter the public `inexigible` signature changes ('l'→'x').
/// Our random rename never touches this position, so the produced word can
/// never equal the widely known patched form.
pub const SIGNATURE_POS: usize = 3;

/// A single-letter same-length rename: one position in the word, one letter.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rename {
    pub pos: usize,
    pub letter: u8,
}

/// Deterministic rename choice from a seed: position uniform over the word
/// excluding SIGNATURE_POS; letter uniform over the 25 letters that differ
/// from the stock letter at that position.
pub fn pick_rename(seed: u64) -> Rename {
    let slot = (seed % 9) as usize; // 9 positions other than SIGNATURE_POS
    let pos = if slot < SIGNATURE_POS { slot } else { slot + 1 };
    let stock_letter = STOCK_WORD[pos];
    let li = ((seed >> 16) % 25) as u8; // 25 letters other than the stock one
    let letter = b'a' + if li < stock_letter - b'a' { li } else { li + 1 };
    Rename { pos, letter }
}

/// Apply a rename to a word sharing the stock prefix. The same pos/letter
/// works for `ineligible_tiers` too: positions 0..10 are identical there.
pub fn apply_rename(word: &[u8], r: &Rename) -> Vec<u8> {
    debug_assert!(r.pos < word.len());
    let mut out = word.to_vec();
    out[r.pos] = r.letter;
    out
}

/// The `_tiers` companion of a renamed word (`ineligible_tiers`-shaped).
pub fn tiers_of(word: &[u8]) -> Vec<u8> {
    let mut v = word.to_vec();
    v.extend_from_slice(b"_tiers");
    v
}

/// Per-run entropy, std only (dependency whitelist unchanged): nanosecond
/// clock hashed with a randomly-seeded SipHash — RandomState keys are
/// regenerated per process, so consecutive runs diverge even at equal nanos.
pub fn entropy_u64() -> u64 {
    use std::collections::hash_map::RandomState;
    use std::hash::{BuildHasher, Hasher};
    use std::time::{SystemTime, UNIX_EPOCH};
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0);
    let state = RandomState::new();
    let mut h = state.build_hasher();
    h.write_u64(nanos);
    h.finish()
}
