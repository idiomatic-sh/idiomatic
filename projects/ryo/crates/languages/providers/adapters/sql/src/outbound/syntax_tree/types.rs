//! Shared borrowed session state for outbound SQL syntax-tree sessions.

/// Per-file mutable consumer and reusable worker storage bundled into a single session state.
#[derive(Debug, PartialEq)]
pub(crate) struct SessionState<'a, C, S> {
    /// Engine consumer receiving the tree walk.
    pub(crate) consumer: &'a mut C,
    /// Reusable worker parser storage.
    pub(crate) storage: &'a mut S,
}
