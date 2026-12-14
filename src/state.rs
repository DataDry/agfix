//! Patch-state machine derived from occurrence counts.

#[cfg(test)]
mod state_tests;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    /// Original binary: stock field names present, renamed ones absent.
    Stock,
    /// Patched: renamed names present, stock absent.
    Patched,
    /// Mixed — ambiguous, refuse to write.
    PartiallyPatched,
    /// Neither set of names present — wrong file or future format change.
    NotApplicable,
    /// Unexpected combination.
    Unknown,
}

/// Counts: (stock `ineligible`, stock `ineligible_tiers`,
///         patched word, patched word + `_tiers`). The patched word is random
///         per run and recovered from the journal by the caller.
pub fn from_counts(stock_ineligible: usize, stock_tiers: usize, patched_word: usize, patched_tiers: usize) -> State {
    let stock = stock_ineligible + stock_tiers;
    let patched = patched_word + patched_tiers;
    match (stock, patched) {
        (0, 0) => State::NotApplicable,
        (s, 0) if s > 0 => State::Stock,
        (0, p) if p > 0 => State::Patched,
        _ => State::PartiallyPatched,
    }
}
