//! Source chain resolution for native pattern joins.
use crate::prepare::concepts::prefix::schema::ChainState;
use crate::steps::types::RelationInput;
use ryo_tree::tree_read::types::Presence;

/// Resolved input [`ChainState`] paired with whether it comes directly from a base tree relation.
pub(crate) struct ResolvedInputChain {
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
