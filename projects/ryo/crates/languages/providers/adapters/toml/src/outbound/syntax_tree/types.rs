//! Shared value types for the TOML `syntax_tree` outbound port.

/// Co-borrowed consumer and worker-local scratch state for one TOML syntax-tree session.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct TomlSessionState<'a, C, S> {
    /// Downstream engine consumer receiving the native tree.
    pub(crate) consumer: &'a mut C,
    /// Worker-local reusable parse scratch.
    pub(crate) storage: &'a mut S,
}
