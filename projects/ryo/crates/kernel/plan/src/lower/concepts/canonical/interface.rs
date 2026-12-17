//! Canonical operations.
use crate::lower::types::ProjectedColumns;
use ryo_operators::compare::types::PlanExpression;
use ryo_operators::compare::types::SourceAlias;
use ryo_operators::operator_catalog::types::SelectArguments;
use ryo_operators::steps::types::StepNumber;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::ColumnName;
use ryo_table::table::types::ShapeColumn;
use ryo_tree::tree_read::types::Presence;

/// Normalize a select for execution before interning its expressions.
pub trait SelectNormalizationServicePort {
    /// Preserve unqualified literal fallbacks unless the input shape proves a column exists.
    fn normalize_select(&self, select: &mut SelectArguments, shapes: &[Shape]);
}

/// Normalize equivalent predicates and source names for graph merging.
pub trait MergeKeyServicePort {
    /// Normalize a copy intended solely for key comparison.
    fn normalize_key(&self, select: &mut SelectArguments);
    /// Identify previously normalized sources.
    fn has_canonical_aliases(&self, select: &SelectArguments) -> Presence;
    /// Simplify predicates without changing the source names used for execution.
    fn canonicalize_expr(&self, expr: &PlanExpression) -> PlanExpression;
}

/// Resolve columns against the projection being unfolded.
pub trait ProjectionColumnsServicePort {
    /// Check that every reference belongs to the sole source and names a projected column.
    fn projected_columns(&self, select: &SelectArguments, columns: &ProjectedColumns) -> Presence;
    /// Substitute base column names, preserving source aliases.
    fn rewrite_expr_columns(
        &self,
        expr: &PlanExpression,
        columns: &ProjectedColumns,
    ) -> PlanExpression;
}

/// Check and normalize references used for scan sharing.
pub trait ScanConditionServicePort {
    /// Source alias used for a shared scan.
    fn scan_alias(&self) -> SourceAlias;
    /// Check that every scan reference remains valid after widening.
    fn references_projected_columns(
        &self,
        select: &SelectArguments,
        step: StepNumber,
        columns: &[ColumnName],
    ) -> Presence;
    /// Check that all predicate columns resolve against the original source.
    fn resolves_condition(
        &self,
        expr: &PlanExpression,
        alias: &SourceAlias,
        shape: &[ShapeColumn],
    ) -> Presence;
    /// Normalize the predicate of a single-source scan.
    fn scan_condition(
        &self,
        select: &SelectArguments,
        expr: &PlanExpression,
        alias: &SourceAlias,
        canonical: &SourceAlias,
    ) -> PlanExpression;
}

/// Combine the operations required for a complete lowering session.
pub trait CanonicalServicePort:
    MergeKeyServicePort
    + SelectNormalizationServicePort
    + ScanConditionServicePort
    + ProjectionColumnsServicePort
{
}
