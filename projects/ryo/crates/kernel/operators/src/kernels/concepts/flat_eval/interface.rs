//! Bind a SELECT projection once when its first output row is needed.
use super::schema::FlatProj;
use crate::compare::types::Scalar;
use ryo_table::column_read::interface::ColumnReadServicePort as ColumnRead;

/// Compile row expressions against the open worker cursors.
pub(crate) trait FlatEvalServicePort {
    /// Preserve the fallback expression when a direct cursor cannot be resolved.
    fn compile_projections<'a, C>(
        &self,
        values: &'a [Scalar],
        columns: &'a [Vec<C>],
    ) -> Vec<FlatProj<'a, C>>
    where
        C: ColumnRead;
}
