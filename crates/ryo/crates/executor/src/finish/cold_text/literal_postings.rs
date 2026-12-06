//! Per-file rows indexed by literal slot for cold-text predicates.

/// Keeps each literal's matching rows in their original source order.
#[derive(Default)]
pub struct LiteralPostings {
    /// Row lists in the order the plan bound its literals.
    pub postings: std::cell::RefCell<Vec<Vec<u32>>>,
}
