//! Exact-certificate column types and proof descriptors.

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
