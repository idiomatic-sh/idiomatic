//! Source chain resolution for native pattern joins.
use crate::compare::types::{Comparator, Scalar};
use crate::operator_catalog::collections::operators::select::types::Selection;
use crate::prepare::concepts::prefix::schema::ChainState;
use crate::prepare::concepts::prefix::schema::Chains;
use crate::prepare::types::{BoundGraph, BoundNode};
use crate::steps::types::{RelationInput, SourceOrdinal};
use ryo_tree::tree_read::types::Presence;

/// Resolved input [`ChainState`] paired with whether it comes directly from a base tree relation.
#[derive(Debug, PartialEq, Eq)]
pub struct ResolvedInputChain {
    /// Compiled provenance chain for this input side.
    pub chain: ChainState,
    /// `Present` when the input is a direct `BoundSource::Tree` or single-hop `Base(Tree)`.
    pub is_direct: Presence,
}

/// Result of merging two optional native [`RelationInput`]s.
#[derive(Clone, Copy)]
pub(crate) enum MergedRel {
    /// Neither side carried this relation.
    Absent,
    /// Both sides agreed on this single relation (or only one side carried it).
    Same(RelationInput),
}

/// One scalar conjunct borrowed from the selected recipe.
#[derive(Clone, Copy, Debug)]
pub struct Conjunct<'a>(pub(crate) &'a Scalar);

/// The selected recipe borrowed for multi-register compilation.
#[derive(Clone, Copy, Debug)]
pub struct PatternSelection<'a>(pub(crate) &'a Selection);

impl From<MergedRel> for Option<RelationInput> {
    fn from(rel: MergedRel) -> Self {
        match rel {
            MergedRel::Absent => None,
            MergedRel::Same(input) => Some(input),
        }
    }
}
/// Source identities contributed by the left and right sides of a join.
pub(crate) struct RelationPair(pub Option<RelationInput>, pub Option<RelationInput>);
impl From<RelationPair> for Option<MergedRel> {
    fn from(RelationPair(left, right): RelationPair) -> Self {
        match (left, right) {
            (None, None) => Some(MergedRel::Absent),
            (None, Some(rel)) | (Some(rel), None) => Some(MergedRel::Same(rel)),
            (Some(lhs), Some(rhs)) if lhs == rhs => Some(MergedRel::Same(lhs)),
            (Some(_), Some(_)) => None,
        }
    }
}

/// Provenance of one physical input in the current prefix compilation.
pub(crate) struct ChainInput<'a>(
    pub &'a BoundGraph,
    pub &'a BoundNode,
    pub SourceOrdinal,
    pub Chains<'a>,
);

/// A comparison whose right-hand operand becomes the left-hand operand.
pub(crate) struct SwappedOperands(pub Comparator);

/// Crate-internal wrapper for a flipped [`Comparator`] built from [`SwappedOperands`].
pub(crate) struct SwappedComparator(pub(crate) Comparator);

/// Crate-internal wrapper for a deduped [`ChainState`].
pub(crate) struct DedupedChain(pub(crate) ChainState);
