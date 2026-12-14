use super::{count, replace_all_same_len};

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
