//! Source chain resolution for native pattern joins.
use crate::compare::types::Scalar;
use crate::operator_catalog::collections::operators::select::types::Selection;
use crate::prepare::concepts::prefix::schema::ChainState;
use crate::steps::types::RelationInput;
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
impl TryFrom<(Option<RelationInput>, Option<RelationInput>)> for MergedRel {
    type Error = RelationInput;
    fn try_from(
        (left, right): (Option<RelationInput>, Option<RelationInput>),
    ) -> Result<Self, Self::Error> {
        match (left, right) {
            (None, None) => Ok(Self::Absent),
            (None, Some(rel)) | (Some(rel), None) => Ok(Self::Same(rel)),
            (Some(lhs), Some(rhs)) if lhs == rhs => Ok(Self::Same(lhs)),
            (Some(_), Some(conflict)) => Err(conflict),
        }
    }
}
