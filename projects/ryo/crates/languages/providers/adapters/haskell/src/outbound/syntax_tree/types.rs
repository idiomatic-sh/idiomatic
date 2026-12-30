//! Shared value types for the Haskell `syntax_tree` outbound port.

/// Co-borrowed consumer and worker-local scratch state for one Haskell syntax-tree session.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct HsSessionState<'a, C, S> {
    /// Downstream engine consumer receiving the native tree.
    pub(crate) consumer: &'a mut C,
    /// Worker-local reusable parse scratch.
    pub(crate) storage: &'a mut S,
}
