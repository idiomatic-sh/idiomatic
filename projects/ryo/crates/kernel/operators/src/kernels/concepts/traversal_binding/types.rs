//! Exclusive loans of the selected pair and reusable traversal state.
use crate::operator_catalog::collections::operators::ordered_dfs::types::Walk;
use crate::operator_catalog::collections::operators::worklist::types::WorkQueue;

/// Root and edge columns with one exclusively borrowed frontier.
#[derive(Debug)]
pub struct OrderedLoan<'a, C> {
    /// Root and edge readers with the active writer.
    pub columns: C,
    /// Ordered frontier for this worker.
    pub walk: &'a mut Walk,
}
impl<'a, C> From<(C, &'a mut Walk)> for OrderedLoan<'a, C> {
    fn from(parts: (C, &'a mut Walk)) -> Self {
        Self {
            columns: parts.0,
            walk: parts.1,
        }
    }
}

/// One finite lattice traversal.
#[derive(Debug)]
pub struct QueueLoan<'a, C, K> {
    /// Root and edge readers with the active writer.
    pub columns: C,
    /// Independently opened lattice reader.
    pub lattice: &'a K,
    /// Borrowed order index, frontier and row buffer.
    pub queue: &'a mut WorkQueue,
}
impl<'a, C, K> From<(C, &'a K, &'a mut WorkQueue)> for QueueLoan<'a, C, K> {
    fn from(parts: (C, &'a K, &'a mut WorkQueue)) -> Self {
        Self {
            columns: parts.0,
            lattice: parts.1,
            queue: parts.2,
        }
    }
}
