//! Internal records for 1-to-1 base-projection unfolding.
use crate::lower::types::ProjectedColumns;
use ryo_operators::steps::types::StepNumber;
use ryo_table::table::types::Count;
use ryo_table::table::types::NameText;
use ryo_tree::tree_read::types::Presence;

/// Unfolded base-projection summary recorded for one unfiltered `Select(Base, ..., Every)` step.
pub(super) struct BaseProj {
    /// Underlying `Base` step.
    pub base_step: StepNumber,
    /// Mapping from projected output column name to underlying base column name.
    pub col_map: ProjectedColumns,
    /// Number of projected columns emitted by the intermediate step.
    pub mid_width: Count,
    /// Whether the projection emits all columns of the base relation.
    pub full_width: Presence,
    /// Optional unique key column name of the underlying native tree relation.
    pub unique_key: Option<NameText<'static>>,
}
