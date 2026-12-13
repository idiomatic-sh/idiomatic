//! Complete an evaluation with an owned table or an unallocated empty result.

/// Complete an evaluation with an owned table or an unallocated empty result.
pub(crate) trait Publication {
    /// Owned table of this evaluation's store.
    type Table;
    /// Release a zero-row table immediately or install its handle.
    fn publish(&mut self, value: Self::Table);
    /// An unopened writer produces an empty output.
    fn publish_optional(&mut self, value: Option<Self::Table>);
}
