//! Exact-certificate column types, provenance classifications, and proof descriptors.

use crate::screen::concepts::clauses::types::{ClauseList, WordClauseOrigin};
use crate::screen::concepts::compile::types::{
    DomainId, ExactRowState, FactSlot, NeedId, TargetOffer,
};
use rustc_hash::FxHashMap;
use ryo_language::SourceWords;
use ryo_operators::{InputNumber, PlanNodeId, PreparedProgram};
use ryo_relations::Relation;
use ryo_symbols::FrozenDictionary;
use ryo_table::{CellKind, ColumnNumber};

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
pub(crate) enum DomainColumnAlignment {
    /// Tested column and tracked `domain_column` originate from the exact same node position.
    SameNode,
    /// Tested column is an own-tree `syntax-child` field, and `domain_column` tracks that same
    /// edge's `parent` node position rather than its `child` position.
    EdgeParent,
    /// Tracked `domain_column` is absent, comes from a different join branch, or tracks another node.
    Different,
}

/// Borrowed immutable inputs for bottom-up rule clause collection.
#[derive(Clone, Copy)]
pub(crate) struct ClauseCollectionInput<'a> {
    /// Prepared rule plan being walked.
    pub plan: &'a PreparedProgram,
    /// Dictionary resolving symbol `TextId`s.
    pub symbols: &'a FrozenDictionary,
    /// Target relation offers controlling own-tree coverage.
    pub offers: &'a FxHashMap<Relation, TargetOffer>,
    /// Language-declared source-word columns.
    pub source_words: SourceWords,
}

/// Combined unbound shape and word clauses collected bottom-up for one prepared node.
#[derive(Clone, Debug, Default)]
pub(crate) struct CollectedClauses {
    /// Kind (`k:<kind>`) and field (`f:<field>`) prerequisite clauses.
    pub shape: ClauseList,
    /// Candidate source-word prerequisite clauses prior to identifier filtering.
    pub words: ClauseList,
    /// Provenance of `words` (`FactColumn` if any contributing clause came from a declared fact column).
    pub word_origin: WordClauseOrigin,
}

/// Resolved logical column ordinal and cell kind for one input source column.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct SourceColumnInfo {
    /// Logical column ordinal in the input source.
    pub column: ColumnNumber,
    /// Declared cell kind of that column.
    pub kind: CellKind,
}

/// Parameters for projecting an input's [`ExactRowState`] across a `Select` or guarded `Antijoin`.
pub(crate) struct ExactProjectionSpec<'a> {
    /// Plan node performing the projection.
    pub node: PlanNodeId,
    /// Surviving input ordinal supplying projected columns.
    pub kept_input: InputNumber,
    /// Upstream exact row state of `kept_input`.
    pub parent_row: &'a ExactRowState,
    /// Output node domain proving exact anchor positions.
    pub out_domain: DomainId,
    /// Guard need that must evaluate empty for the certificate to hold.
    pub guard: NeedId,
    /// Additional catalog fact slots required complete for guarded certification.
    pub extra_facts: Box<[FactSlot]>,
    /// Whether output columns must contain a depth-0 node identity column (`LocationColumn::Node`).
    pub require_node_id: ryo_tree::Presence,
}
