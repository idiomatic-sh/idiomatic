//! Bound selection metadata preserved across every projected row.
use crate::kernels::concepts::band::schema::PairPhase;
use crate::operator_catalog::collections::operators::select::types::Selection;
use crate::operator_catalog::types::SelectArguments;
use ryo_table::table::schema::ColumnNumber;
use ryo_table::table::types::KeyReach;

/// Bundled recipe, arguments, and bucket/phase metadata for one select execution.
#[derive(Clone, Copy)]
pub(crate) struct SelectSpec<'a> {
    /// Bound selection recipe.
    pub(crate) select: &'a Selection,
    /// Authored select arguments (probe mark, count mark).
    pub(crate) args: &'a SelectArguments,
    /// Logical column already bucket-filtered by `select_bucket` for each source, if any.
    pub(crate) bucketed: [Option<ColumnNumber>; 2],
    /// Single-file vs cross-file execution phase.
    pub(crate) phase: PairPhase,
    /// Piece-routing reach for each candidate key column (`EveryPiece` on single-file).
    pub(crate) reaches: [KeyReach; 2],
}
