//! Probed syntax join inputs.
use crate::operator_catalog::collections::operators::select::types::Selection;
use crate::operator_catalog::concepts::tokens::types::SourceOrdinal;
use crate::prepare::concepts::prefix::schema::ChainState;
use crate::prepare::types::RelationInput;
use ryo_tree::Presence;

/// Kept and probed inputs with the resolved native relations.
pub(crate) struct ProbedJoinSpec<'a> {
    /// Left input chain (source 0).
    pub left: &'a ChainState,
    /// Right input chain (source 1).
    pub right: &'a ChainState,
    /// Probed source ordinal (`0` or `1`).
    pub probed_side: SourceOrdinal,
    /// Bound `Select` recipe.
    pub selection: &'a Selection,
    /// Merged `Elements` relation input.
    pub elements_rel: Option<RelationInput>,
    /// Merged `Edges` relation input.
    pub edges_rel: Option<RelationInput>,
    /// Whether the probed side came directly from a `BoundSource::Tree` or `Base(Tree)`.
    pub probed_direct: Presence,
}
