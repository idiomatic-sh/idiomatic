//! Projections of one captured relation.
use crate::scan::concepts::file_relations::types::EngineRelationKind;
use ryo_relations::catalog::types::{FactForm, NodeExtent, RowScope, TreeReading};
use ryo_relations::description::types::RelationName;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{CellKind, Count};

/// Cheap fields used by demand planning and syntax lending.
pub(crate) struct CatalogView {
    /// Slot or a sentinel outside the cache.
    pub number: Count,
    /// Cell kinds in column order.
    pub kinds: &'static [CellKind],
    /// Native or filled form if declared.
    pub fact_form: Option<FactForm>,
    /// Project or file scope.
    pub scope: RowScope,
    /// Syntax interpretation.
    pub tree_reading: TreeReading,
    /// Synthesized engine relation, if any.
    pub engine_kind: Option<EngineRelationKind>,
}

/// Allocate a table [`Shape`] only when a consumer actually fills or reads that relation.
pub(crate) struct CapturedShape<'a>(pub Option<&'a Shape>);

/// Allocate a diagnostic name only when a consumer needs one.
pub(crate) struct CapturedName(pub Option<RelationName>);

/// Effective node ownership for the selected expansion policy.
pub(crate) struct CapturedExtent(pub NodeExtent);
