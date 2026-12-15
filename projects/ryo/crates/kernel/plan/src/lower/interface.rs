//! Use-case contract for lowering, logical merging, and judging RyoQL queries.

use crate::lower::errors::PlanError;
use crate::lower::types::{JudgedQuery, LowerRequest, Plan, StepNodes, WorkerRule};
use ryo_operators::LogicalProgram;
use ryo_relations::description::types::KindVocabularies;
use ryo_ryoql::CheckedQuery;

use crate::expansion::types::Steps;
use crate::lower::types::{
    MergeKeys, PreparedLogical, ProjectedColumns, RuleEmit, SharedPlanData, SplitRuleSteps,
};
use ryo_operators::{PlanExpression, RuleOrdinal, SelectArguments, SourceAlias, StepNumber};
use ryo_table::table::{schema::Shape, types::ColumnName};
use ryo_tree::tree_read::types::Presence;

/// The one plan interface: lower a load's packs, merge a worker's rule plans, judge one query.
pub trait LowerServicePort: Send + Sync {
    /// Lowers each compatible catalog group of a load into one plan per rule.
    fn lower(&self, request: LowerRequest<'_>) -> Plan;

    /// Merges the selected bindings' rule plans into one logical program.
    fn logical<T>(
        &self,
        plan: &Plan,
        rules: &[WorkerRule],
        then: impl FnOnce(&LogicalProgram<'_>, StepNodes) -> T,
    ) -> T;

    /// Lowers one checked query with placeholder parameters, runs full typed checks, and checks kinds.
    ///
    /// # Errors
    ///
    /// Returns [`PlanError`] when typed checks, lowering, admission, emit presence, or kind checks fail.
    fn judge(
        &self,
        query: &CheckedQuery,
        kinds: &KindVocabularies,
    ) -> Result<JudgedQuery, PlanError>;
}

/// Bind the selected components to a merge session.
pub trait MergeSessionsServicePort: Send + Sync {
    /// Borrow the graph and recorder supplied by the external caller.
    fn merge(&self) -> impl MergeServicePort;
}

/// Normalize step storage and share equivalent worker nodes.
pub trait MergeServicePort {
    /// Normalize a marked pack and retain its keys for later rule rewrites.
    fn normalize_pack(
        &self,
        steps: &mut Steps,
        plan: &Plan,
        shared: &mut SharedPlanData,
    ) -> MergeKeys;

    /// Normalize after filter pushdown and keep only steps reachable from this rule's emit.
    fn normalize_rewritten_rule(
        &self,
        steps: &mut Steps,
        plan: &Plan,
        keys: &MergeKeys,
        shared: &mut SharedPlanData,
        ordinal: RuleOrdinal,
        emit: &RuleEmit,
    ) -> SplitRuleSteps;

    /// Build the merged graph for worker bindings over the supplied plan.
    fn build_logical_plan<'p>(&self, plan: &'p Plan, rules: &[WorkerRule]) -> PreparedLogical<'p>;
}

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
        shape: &[ryo_table::table::types::ShapeColumn],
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
