use super::{State, from_counts};

#[test]
fn stock_counts() {
    assert_eq!(from_counts(3, 2, 0, 0), State::Stock);
}

#[test]
fn patched_counts() {
    assert_eq!(from_counts(0, 0, 3, 2), State::Patched);
}

#[test]
fn partially_patched_is_mixed() {
    assert_eq!(from_counts(1, 0, 0, 1), State::PartiallyPatched);
    assert_eq!(from_counts(0, 1, 1, 0), State::PartiallyPatched);
}

#[test]
fn nothing_present_is_not_applicable() {
    assert_eq!(from_counts(0, 0, 0, 0), State::NotApplicable);
}
