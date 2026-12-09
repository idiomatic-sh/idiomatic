//! Early-exit decisions for bound operator nodes.

/// What the worker should do after the early-empty check.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum StopAnswer {
    /// Evaluate the node normally.
    Proceed,
    /// The node is known to have no rows in this file.
    Empty,
}
