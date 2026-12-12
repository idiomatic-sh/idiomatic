//! Exact-certificate column types, provenance classifications, and proof descriptors.

use crate::screen::concepts::patterns::types::PatternText;
use ryo_operators::WholeNumber;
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

/// Boolean flag value carried by a constant column in an exact certificate.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(crate) enum ExactFlag {
    /// Boolean `false` (`0`).
    False,
    /// Boolean `true` (`1`).
    True,
}

/// Constant scalar literal carried by a certified exact column (`Extend` or `Select`).
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(crate) enum ExactConstant {
    /// Constant symbol text literal.
    Symbol(PatternText),
    /// Constant signed 64-bit whole integer.
    Number(WholeNumber),
    /// Constant boolean flag.
    Flag(ExactFlag),
}

/// One output column of a certified exact answer.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(crate) enum ExactOutputColumn {
    /// Node location column (`File`, `Node`, or `Span`).
    Location(LocationColumn),
    /// Own-tree node grammar kind (`syntax-tree.kind`).
    NodeKind,
    /// Own-tree node source text (`syntax-tree.text`).
    NodeText,
    /// Constant scalar literal column.
    Constant(ExactConstant),
}

/// Ancestor depth of an exact column relative to the certified row's anchor node.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(crate) struct TreeDepth(pub u8);

/// Whether a certified row contains derived columns that must be projected away before emitting.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RowDerivation {
    /// Every projected column maps directly to a certifiable exact output column.
    Pure,
    /// At least one non-certifiable column is present and must be discarded before emit.
    HasDerived,
}

/// Provenance field tracked for an exact row column.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum ExactField {
    /// Node location column (`File`, `Node`, or `Span`).
    Location(LocationColumn),
    /// Own-tree node grammar kind (`syntax-tree.kind`).
    NodeKind,
    /// Own-tree node source text (`syntax-tree.text`).
    NodeText,
    /// Constant scalar literal column.
    Constant(ExactConstant),
    /// Non-certifiable column.
    Other,
}

/// Provenance of one column in an exact row candidate.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ExactColumn {
    /// Depth above the anchor node (`0` for the node itself, `1` for parent).
    pub depth: TreeDepth,
    /// Which exact field this column carries.
    pub field: ExactField,
}

/// Provenance of a tested input column traced backwards through `ColumnOrigin`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ColumnProvenance {
    /// Unmodified own-tree syntax kind (`TreeForm::Elements`, physical column 1).
    SyntaxKind,
    /// Unmodified own-tree source text (`TreeForm::Elements`, physical column 2).
    SourceText,
    /// Unmodified own-tree child field (`TreeForm::Edges`, physical column 3).
    ChildField,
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

/// Tracked node-domain and own-tree anchor columns for one compiled input witness.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct NodeColumnAnchor {
    /// Logical column tracking the node `id` domain, when present.
    pub domain: Option<ColumnNumber>,
    /// Fallback own-tree `Elements` column anchoring the row when `id` was projected away.
    pub anchor: Option<ColumnNumber>,
}

/// Relationship between a tested tree column and the input's tracked node-domain column.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum DomainColumnAlignment {
    /// Tested column and tracked `domain_column` originate from the exact same node position.
    SameNode,
    /// Tested column is an own-tree `syntax-child` field, and `domain_column` tracks that same
    /// edge's `parent` node position rather than its `child` position.
    EdgeParent,
    /// Tracked `domain_column` is absent, comes from a different join branch, or tracks another node.
    Different,
}
