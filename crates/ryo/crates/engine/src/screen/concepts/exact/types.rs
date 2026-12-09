//! Exact-certificate column types, provenance classifications, and proof descriptors.

use crate::screen::concepts::compile::types::{DomainId, NeedId};
use ryo_relations::Relation;
use ryo_table::ColumnNumber;

/// A location column of a certified exact answer.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum LocationColumn {
    /// The file column.
    File,
    /// A node identifier column.
    Node,
    /// A byte span column.
    Span,
}

/// Ancestor depth of an exact column relative to the certified row's anchor node.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(crate) struct TreeDepth(pub u8);

/// Whether a certified row contains derived columns that must be projected away before emitting.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RowDerivation {
    /// Every projected column maps directly to a node location column.
    Pure,
    /// At least one non-location column is present and must be discarded before emit.
    HasDerived,
}

/// Location field tracked for an exact row column.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ExactField {
    /// Node location column (`File`, `Node`, or `Span`).
    Location(LocationColumn),
    /// Non-location column.
    Other,
}

/// Provenance of one column in an exact row candidate.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ExactColumn {
    /// Depth above the anchor node (`0` for the node itself, `1` for parent).
    pub depth: TreeDepth,
    /// Which location field this column carries.
    pub field: ExactField,
}

/// Provenance of a tested input column traced backwards through `ColumnOrigin`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ColumnProvenance {
    /// Unmodified own-tree source text (`TreeForm::Elements`, physical column 2).
    SourceText,
    /// Unmodified filled catalog relation column.
    FactColumn {
        /// Catalog relation supplying the column.
        relation: Relation,
        /// Physical column ordinal in that catalog relation.
        column: ColumnNumber,
    },
    /// Derived (`ColumnOrigin::Made`) or non-text/other column.
    Other,
}

/// Intermediate exact-row provenance for one prepared node.
#[derive(Clone, Debug)]
pub(crate) struct ExactRowState {
    /// Node domain equal to this step's exact anchor positions.
    pub nodes: DomainId,
    /// Optional exclusion guard that must fail for this exact set to hold.
    pub guard: NeedId,
    /// Per-column location provenance in output column order.
    pub columns: Box<[ExactColumn]>,
    /// Whether any non-location column is still present in the row.
    pub derivation: RowDerivation,
}
