//! Borrowed session inputs passed to `SyntaxTreeOutboundPort` sessions.

/// Borrowed consumer and reusable worker storage passed into a Go syntax-tree session.
#[derive(Debug, PartialEq)]
pub(crate) struct GoSessionState<'a, C, S> {
    /// Downstream engine consumer receiving the syntax-tree walk.
    pub(crate) consumer: &'a mut C,
    /// Reusable worker-local parser and scratch storage.
    pub(crate) storage: &'a mut S,
}
