//! Exact-certificate column types, provenance classifications, and proof descriptors.
use super::constants::INLINE_EXACT_COLUMNS;
use crate::screen::concepts::clauses::types::{ClauseList, WordClauseOrigin};
use crate::screen::concepts::word_patterns::types::PatternText;
use ryo_operators::compare::types::WholeNumber;
use ryo_relations::catalog::types::Relation;
use ryo_table::table::types::Count;
use ryo_table::table::{schema::ColumnNumber, types::CellKind};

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

/// Boolean flag value carried by a certified constant column.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum ExactFlag {
    /// Boolean `false` (`0`).
    False,
    /// Boolean `true` (`1`).
    True,
}

/// Constant scalar literal carried by a certified exact column (`Extend` or `Select`).
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum ExactConstant {
    /// Constant symbol text literal.
    Symbol(PatternText),
    /// Constant signed 64-bit whole integer.
    Number(WholeNumber),
    /// Constant boolean flag.
    Flag(ExactFlag),
}

/// One output column of a certified exact answer.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum ExactOutputColumn {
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
pub struct TreeDepth(pub u8);

/// Whether a certified row contains derived columns that must be projected away before emitting.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RowDerivation {
    /// Every projected column maps directly to a certifiable exact output column.
    Pure,
    /// At least one non-certifiable column is present and must be discarded before emit.
    HasDerived,
}

/// Provenance field tracked for an exact row column.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ExactField {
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
pub struct ExactColumn {
    /// Depth above the anchor node (`0` for the node itself, `1` for parent).
    pub depth: TreeDepth,
    /// Which exact field this column carries.
    pub field: ExactField,
}

/// Tracked node-domain and own-tree anchor columns for one compiled input witness.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NodeColumnAnchor {
    /// Logical column tracking the node `id` domain, when present.
    pub domain: Option<ColumnNumber>,
    /// Fallback own-tree `Elements` column anchoring the row when `id` was projected away.
    pub anchor: Option<ColumnNumber>,
}

/// Provenance of a tested input column traced backwards through `ColumnOrigin`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ColumnProvenance {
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

/// Relationship between a tested tree column and the input's tracked node-domain column.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DomainColumnAlignment {
    /// Tested column and tracked `domain_column` originate from the exact same node position.
    SameNode,
    /// Tested column is an own-tree `syntax-child` field, and `domain_column` tracks that same
    /// edge's `parent` node position rather than its `child` position.
    EdgeParent,
    /// Tested column and tracked `domain_column` originate from two own-tree `Elements` branches
    /// joined by an exact `span = span` equality conjunct.
    SameSpan,
    /// Tracked `domain_column` is absent, comes from a different join branch, or tracks another node.
    Different,
}

/// Combined unbound shape and word clauses collected bottom-up for one prepared node.
#[derive(Clone, Debug, Default)]
pub struct CollectedClauses {
    /// Kind (`k:<kind>`) and field (`f:<field>`) prerequisite clauses.
    pub shape: ClauseList,
    /// Candidate source-word prerequisite clauses prior to identifier filtering.
    pub words: ClauseList,
    /// Provenance of `words` (`FactColumn` if any contributing clause came from a declared fact column).
    pub word_origin: WordClauseOrigin,
}

/// Resolved logical column ordinal and cell kind for one input source column.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SourceColumnInfo {
    /// Logical column ordinal in the input source.
    pub column: ColumnNumber,
    /// Declared cell kind of that column.
    pub kind: CellKind,
}

/// Usable physical key for a fact relation during node-domain evaluation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FactKeyColumn {
    /// Use this physical column to index rows by node.
    Indexed(ColumnNumber),
    /// No physical key is available for indexing this relation.
    Unindexed,
}

/// Evidence established by exact analysis. An unproved property cannot justify skipping work.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Proof<T> {
    /// The input establishes this property.
    Proven(T),
    /// Keep the conservative evaluation path.
    Unproven,
}

/// Stack-first accumulator producing `Arc<[ExactColumn]>` in one allocation for schemas up to 16 columns.
pub(super) struct ExactColumnsBuf {
    /// Inline stack storage covering ordinary catalog and syntax schemas without a temporary `Vec`.
    pub(super) inline: [ExactColumn; INLINE_EXACT_COLUMNS],
    /// Number of columns written into `inline`.
    pub(super) inline_len: Count,
    /// Fallback heap vector used only when a schema exceeds 16 columns.
    pub(super) overflow: Vec<ExactColumn>,
}

/// Collaborators retained by [`super::service::ExactService`].
pub(super) struct ExactPolicies<Cat, Op, I> {
    /// Relation shapes and scopes.
    pub(super) catalog: Cat,
    /// Resolves calls to operator identities.
    pub(super) operators: Op,
    /// Recorder used during clause derivation.
    pub(super) instruments: I,
}
