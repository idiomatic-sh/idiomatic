//! Results of testing a field role condition.

/// Whether what a role is chosen by holds of an element: it has no sibling of a kind before it, or it is of a kind.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Holding {
    /// It holds.
    Holds,
    /// It does not.
    Fails,
}
