use super::{SIGNATURE_POS, STOCK_WORD, apply_rename, entropy_u64, pick_rename, Rename, count, replace_all_same_len};

#[test]
fn counts_occurrences() {
    assert_eq!(count(b"xxineligibleyyineligible", b"ineligible"), 2);
    assert_eq!(count(b"nothing here", b"ineligible"), 0);
    // overlapping start positions must not double-count non-overlapping matches
    assert_eq!(count(b"aa", b"a"), 2);
}

#[test]
fn replaces_all_same_length() {
    let mut data = b"pre.ineligible.mid.https_proxy.post.ineligible".to_vec();
    let n = replace_all_same_len(&mut data, b"ineligible", b"inexigible");
    assert_eq!(n, 2);
    assert_eq!(data, b"pre.inexigible.mid.https_proxy.post.inexigible");
}

#[test]
fn does_not_touch_longer_needles_sharing_a_prefix() {
    // "ineligible" is a prefix of "ineligible_tiers"; replacing it there would
    // corrupt the longer token and desync the state machine. Boundary check:
    // a match must not be followed by [A-Za-z0-9_].
    let mut data = b"ineligible_tiers stays".to_vec();
    let n = replace_all_same_len(&mut data, b"ineligible", b"inexigible");
    assert_eq!(n, 0);
    assert_eq!(data, b"ineligible_tiers stays");

    // standalone occurrence still replaced
    let mut data2 = b"xineligibley".to_vec();
    assert_eq!(replace_all_same_len(&mut data2, b"ineligible", b"inexigible"), 1);
    assert_eq!(data2, b"xinexigibley");
}

#[test]
fn empty_needle_is_noop() {
    let mut data = b"abc".to_vec();
    assert_eq!(replace_all_same_len(&mut data, b"", b""), 0);
    assert_eq!(data, b"abc");
}

// --- random rename (design change 2026-12-15: avoid the public `inexigible`
// signature — position 3 keeps the stock 'l', a different letter moves at a
// different random position on every patch) ---

#[test]
fn pick_rename_respects_user_rules() {
    // Rule 1: never touch SIGNATURE_POS (where the public signature puts 'x').
    // Rule 2: the letter differs from the stock one and is lowercase a-z.
    for seed in 0..10_000u64 {
        let r = pick_rename(seed);
        assert_ne!(r.pos, SIGNATURE_POS, "seed {seed} hit the signature position");
        assert!(r.letter.is_ascii_lowercase(), "seed {seed}: not a lowercase letter");
        assert_ne!(r.letter, STOCK_WORD[r.pos], "seed {seed}: letter equals stock");
    }
}

#[test]
fn pick_rename_covers_every_non_signature_position() {
    let mut got: Vec<usize> = (0..1_000u64).map(|s| pick_rename(s).pos).collect();
    got.sort_unstable();
    got.dedup();
    let expected: Vec<usize> = (0..STOCK_WORD.len()).filter(|p| *p != SIGNATURE_POS).collect();
    assert_eq!(got, expected);
}

#[test]
fn pick_rename_is_deterministic_for_a_seed() {
    assert_eq!(pick_rename(42), pick_rename(42));
}

#[test]
fn apply_rename_changes_exactly_one_byte_and_keeps_signature_position() {
    let out = apply_rename(STOCK_WORD, &Rename { pos: 6, letter: b'a' });
    assert_eq!(&out[..], b"ineligable");
    for seed in 0..1_000u64 {
        let r = pick_rename(seed);
        let out = apply_rename(STOCK_WORD, &r);
        assert_eq!(out.len(), STOCK_WORD.len());
        assert_eq!(
            out[SIGNATURE_POS], STOCK_WORD[SIGNATURE_POS],
            "seed {seed}: signature position must stay stock"
        );
        assert_eq!(
            out.iter().zip(STOCK_WORD).filter(|(a, b)| a != b).count(),
            1,
            "seed {seed}: must differ from stock at exactly one position"
        );
    }
}

#[test]
fn entropy_seed_produces_valid_rename() {
    let r = pick_rename(entropy_u64());
    assert_ne!(r.pos, SIGNATURE_POS);
    assert_ne!(r.letter, STOCK_WORD[r.pos]);
}
