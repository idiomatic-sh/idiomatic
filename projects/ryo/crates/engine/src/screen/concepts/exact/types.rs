//! Exact-certificate column types, provenance classifications, and proof descriptors.
use super::constants::INLINE_EXACT_COLUMNS;
use crate::screen::concepts::clauses::types::{ClauseList, WordClauseOrigin};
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

/// Ancestor depth of an exact column relative to the certified row's anchor node.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct TreeDepth(pub u8);

/// Whether a certified row contains derived columns that must be projected away before emitting.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RowDerivation {
    /// Every projected column maps directly to a node location column.
    Pure,
    /// At least one non-location column is present and must be discarded before emit.
    HasDerived,
}

/// Location field tracked for an exact row column.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExactField {
    /// Node location column (`File`, `Node`, or `Span`).
    Location(LocationColumn),
    /// Non-location column.
    Other,
}

/// Provenance of one column in an exact row candidate.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ExactColumn {
    /// Depth above the anchor node (`0` for the node itself, `1` for parent).
    pub depth: TreeDepth,
    /// Which location field this column carries.
    pub field: ExactField,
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

/// Per-node memoization table used during bottom-up rule clause collection.
#[repr(transparent)]
#[derive(Clone, Debug, Default)]
pub struct ClauseCollectionMemo(
    pub rustc_hash::FxHashMap<ryo_operators::steps::types::PlanNodeId, CollectedClauses>,
);

impl core::ops::Deref for ClauseCollectionMemo {
    type Target = rustc_hash::FxHashMap<ryo_operators::steps::types::PlanNodeId, CollectedClauses>;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl core::ops::DerefMut for ClauseCollectionMemo {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

/// Active DFS recursion stack guarding cycles during bottom-up rule clause collection.
#[repr(transparent)]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ActivePlanNodes(pub rustc_hash::FxHashSet<ryo_operators::steps::types::PlanNodeId>);

impl core::ops::Deref for ActivePlanNodes {
    type Target = rustc_hash::FxHashSet<ryo_operators::steps::types::PlanNodeId>;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl core::ops::DerefMut for ActivePlanNodes {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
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
