//! A relation and the extent of its declared schema.
use ryo_relations::catalog::types::Relation;
use ryo_table::table::types::Count;

/// Identifies the relation and its captured width for whole-relation demand.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DemandRelation {
    /// Identity within the captured catalog.
    pub target: Relation,
    /// Number of columns to request for a complete fill.
    pub width: Count,
}
