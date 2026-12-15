//! Probed syntax join inputs.
use crate::operator_catalog::collections::operators::select::types::Selection;
use crate::prepare::concepts::prefix::schema::ChainState;
use crate::steps::types::RelationInput;
use crate::steps::types::SourceOrdinal;
use ryo_tree::tree_read::types::Presence;

/// Kept and probed inputs with the resolved native relations.
#[derive(Debug)]
pub struct ProbedJoinSpec<'a> {
    /// Left input chain (source 0).
    pub(crate) left: &'a ChainState,
    /// Right input chain (source 1).
    pub(crate) right: &'a ChainState,
    /// Probed source ordinal (`0` or `1`).
    pub(crate) probed_side: SourceOrdinal,
    /// Bound `Select` recipe.
    pub(crate) selection: &'a Selection,
    /// Merged `Elements` relation input.
    pub(crate) elements_rel: Option<RelationInput>,
    /// Merged `Edges` relation input.
    pub(crate) edges_rel: Option<RelationInput>,
    /// Whether the probed side came directly from a `BoundSource::Tree` or `Base(Tree)`.
    pub(crate) probed_direct: Presence,
}
