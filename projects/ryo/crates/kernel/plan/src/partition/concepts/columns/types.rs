//! Data types for column lookup, step indexing, and select expression resolution.

use ryo_table::table::{
    schema::ColumnNumber,
    types::{CellKind, Count},
};

/// Locality classification for one step.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Locality {
    /// Step runs per file.
    Local,
    /// Step runs across files.
    Wide,
}

/// Reachability of a step during backward graph walks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum StepReach {
    /// Not yet reached from the walk roots.
    Unreached,
    /// Reached from a walk root.
    Reached,
}

/// Whether a step produces source-independent constant rows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Constantness {
    /// Output is independent of file rows.
    Constant,
    /// Output depends on file or project rows.
    Varied,
}

/// Whether two shapes share identical column names in order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ShapeMatch {
    /// Exact same column names in order.
    Same,
    /// Column counts or names differ.
    Different,
}

/// Resolved source slot, column ordinal, and kind for a select column reference.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ResolvedColumn {
    /// Position in `SelectArguments::sources`.
    pub source: Count,
    /// Column ordinal in that source's output shape.
    pub column: ColumnNumber,
    /// Cell kind of that column.
    pub kind: CellKind,
}

/// Two resolved columns compared for equality in a select filter.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct EqualityPair {
    /// Left operand column.
    pub left: ResolvedColumn,
    /// Right operand column.
    pub right: ResolvedColumn,
}

/// File-subject propagation lattice for one step.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SubjectUse {
    /// No downstream consumer observed yet.
    Unseen,
    /// Multiple or non-file uses require every row.
    Whole,
    /// Every downstream use preserves this file column.
    File(ColumnNumber),
}
