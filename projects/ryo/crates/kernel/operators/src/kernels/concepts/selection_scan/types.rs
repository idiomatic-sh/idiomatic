//! Bound selection metadata preserved across every projected row.
use crate::operator_catalog::collections::operators::select::types::Selection;
use crate::operator_catalog::types::SelectArguments;
/// Bundled recipe, arguments, and bucket/phase metadata for one select execution.
#[derive(Clone, Copy)]
pub(crate) struct SelectSpec<'a> {
    /// Bound selection recipe.
    pub(crate) select: &'a Selection,
    /// Authored select arguments (probe mark, count mark).
    pub(crate) args: &'a SelectArguments,
    /// Logical column already bucket-filtered by `select_bucket` for each source, if any.
    pub(crate) bucketed: [Option<ryo_table::table::schema::ColumnNumber>; 2],
    /// Single-file vs cross-file execution phase.
    pub(crate) phase: crate::kernels::concepts::band::schema::PairPhase,
    /// Piece-routing reach for each candidate key column (`EveryPiece` on single-file).
    pub(crate) reaches: [ryo_table::table::types::KeyReach; 2],
}
