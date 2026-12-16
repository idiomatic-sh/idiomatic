//! Exclusive loans of the selected pair and reusable traversal state.
use crate::operator_catalog::collections::operators::ordered_dfs::types::Walk;
use crate::operator_catalog::collections::operators::worklist::types::WorkQueue;

/// One ordered traversal.
pub(crate) struct OrderedLoanService<'a, C> {
    /// Root and edge readers with the active writer.
    pub(crate) columns: C,
    /// Ordered frontier for this worker.
    pub(crate) walk: &'a mut Walk,
}
impl<'a, C> From<(C, &'a mut Walk)> for OrderedLoanService<'a, C> {
    fn from((columns, walk): (C, &'a mut Walk)) -> Self {
        Self { columns, walk }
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
    fn from((columns, lattice, queue): (C, &'a K, &'a mut WorkQueue)) -> Self {
        Self {
            columns,
            lattice,
            queue,
        }
    }
}
