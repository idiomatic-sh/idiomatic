//! Shared session-binding input record for `SyntaxTreeOutboundPort`.

/// Mutable per-file session state bundling the tree consumer and reusable worker storage.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct YamlSessionState<'a, C, S> {
    /// Engine consumer walking the parsed YAML tree.
    pub(crate) consumer: &'a mut C,
    /// Reusable worker-local parser and scratch storage.
    pub(crate) storage: &'a mut S,
}
