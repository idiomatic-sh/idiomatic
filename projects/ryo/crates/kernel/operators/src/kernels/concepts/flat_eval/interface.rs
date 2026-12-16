//! Bind a SELECT projection once when its first output row is needed.
use super::schema::{FlatCheck, FlatCol, FlatProj};
use crate::compare::types::Comparator;
use crate::compare::types::Scalar;
use crate::steps::types::SourceOrdinal;
use ryo_table::column_read::interface::ColumnReadServicePort as ColumnRead;
use ryo_table::table::schema::ColumnNumber;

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

/// A projection's open columns resolve all predicates against the same reader set.
pub(crate) trait FlatColumnsServicePort<C: ColumnRead> {
    /// Resolve a pre-bound column accessor from `columns[source][col]`, hoisting contiguous slices.
    fn cursor(&self, source: SourceOrdinal, col: ColumnNumber) -> Option<FlatCol<'_, C>>;
    /// Compile a same-kind column-to-column comparison into a `FlatCheck`, if eligible.
    fn compile_col_col<'a>(
        &'a self,
        op: Comparator,
        left: &'a Scalar,
        right: &'a Scalar,
    ) -> Option<FlatCheck<'a, C>>;
    /// Compile a same-kind column-to-constant comparison into a `FlatCheck`, if eligible.
    fn compile_col_val<'a>(
        &'a self,
        op: Comparator,
        left: &'a Scalar,
        right: &'a Scalar,
    ) -> Option<FlatCheck<'a, C>>;
    /// Compile one comparison `Scalar::Compare(op, left, right)` into a `FlatCheck`.
    fn compile_compare<'a>(
        &'a self,
        op: Comparator,
        left: &'a Scalar,
        right: &'a Scalar,
        original: &'a Scalar,
    ) -> FlatCheck<'a, C>;
    /// Compile a slice of flattened `Scalar` conjuncts into a `Vec<FlatCheck>`, eliding constant true terms.
    fn compile_checks<'a>(&'a self, preds: &[&'a Scalar]) -> Vec<FlatCheck<'a, C>>;
}
