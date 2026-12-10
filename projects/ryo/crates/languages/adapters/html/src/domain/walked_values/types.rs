//! The types of the `walked_values` concept: whitespace gap state while walking prose runs.

/// Whether a space is owed before the next word of a run.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Gap {
    /// The next word follows the last directly.
    Closed,
    /// The next word follows a space.
    Open,
}
