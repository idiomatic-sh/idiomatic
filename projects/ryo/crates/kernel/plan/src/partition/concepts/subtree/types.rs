//! Data types for local `subtree-class` verification.

/// Whether every key column of a `subtree-class` step carries `CellKind::Node`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum NodeKeys {
    /// All key columns are node columns.
    AllNodes,
    /// At least one key column is missing or non-node.
    NonNode,
}

/// Whether a `subtree-class` step can run per file without leaking class identifiers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ClassCheck {
    /// Class stays confined to file-local selects and is dropped before emit.
    Local,
    /// Class escapes or relies on non-catalog inputs.
    Escapes,
}

/// Whether an expression or column carries a tracked subtree class value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ClassReference {
    /// References a tracked class column.
    Found,
    /// Does not reference any tracked class column.
    Absent,
}
