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
