//! Shared column lookup, step indexing, and select expression resolution helpers.

use crate::expansion::types::Steps;
use crate::partition::concepts::columns::types::Constantness;
use crate::partition::concepts::columns::types::EqualityPair;
use crate::partition::concepts::columns::types::Locality;
use crate::partition::concepts::columns::types::ResolvedColumn;
use crate::partition::concepts::columns::types::ShapeMatch;
use crate::partition::concepts::columns::types::StepReach;
use crate::partition::concepts::columns::types::SubjectUse;
use crate::partition::types::CrossingKey;
use ryo_operators::compare::types::ExpressionColumn;
use ryo_operators::compare::types::PlanExpression;
use ryo_operators::operands::types::RowCondition;
use ryo_operators::operator_catalog::types::SelectArguments;
use ryo_operators::prepare::types::RuleOrdinal;
use ryo_operators::steps::types::StepNumber;
use ryo_table::table::schema::ColumnNumber;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::CellKind;
use ryo_table::table::types::Count;
use ryo_table::table::types::NameText;
use ryo_table::table::types::ShapeColumn;
use std::collections::BTreeSet;

/// Shared column lookup, step indexing, and select expression resolution helpers.
pub trait ColumnsServicePort: Send + Sync {
    /// Borrow the admitted columns of a [`Shape`].
    fn shape_columns<'v>(&self, step_shape: &'v Shape) -> &'v [ShapeColumn];
    /// Borrow one admitted column by [`ColumnNumber`].
    fn shape_column<'v>(
        &self,
        step_shape: &'v Shape,
        col: ColumnNumber,
    ) -> Result<&'v ShapeColumn, UnresolvedColumns>;
    /// Borrow the direct input steps of `step`.
    fn step_inputs_of<'v>(&self, steps: &'v Steps, step: StepNumber) -> &'v [StepNumber];
    /// Read a step's locality classification without indexing panic.
    fn locality_at(&self, local: &[Locality], step: StepNumber) -> Locality;
    /// Read a step's reachability mark without indexing panic.
    fn reach_at(&self, reached: &[StepReach], step: StepNumber) -> StepReach;
    /// Read a step's constantness mark without indexing panic.
    fn constant_at(&self, literal: &[Constantness], step: StepNumber) -> Constantness;
    /// Flatten top-level `And` conjuncts of a select condition.
    fn flattened_condition<'v>(&self, condition: &'v RowCondition) -> Vec<&'v PlanExpression>;
    /// Match a column-to-column equality comparison and resolve both sides.
    fn equality_columns(
        &self,
        steps: &Steps,
        select: &SelectArguments,
        term: &PlanExpression,
    ) -> Result<EqualityPair, UnresolvedColumns>;
    /// Match `col = "text"` or `"text" = col` for a symbol column on source slot `target`.
    fn symbol_literal_equality(
        &self,
        steps: &Steps,
        select: &SelectArguments,
        term: &PlanExpression,
        target: Count,
    ) -> Result<CrossingKey, UnresolvedColumns>;
    /// Resolve a select's `col` output column if it directly copies a source column.
    fn select_output_column(
        &self,
        steps: &Steps,
        select: &SelectArguments,
        col: ColumnNumber,
    ) -> Result<ResolvedColumn, UnresolvedColumns>;
    /// Resolve an [`ExpressionColumn`] against `select.sources` and their admitted shapes.
    fn resolve_select_column(
        &self,
        steps: &Steps,
        select: &SelectArguments,
        col_ref: &ExpressionColumn,
    ) -> Result<ResolvedColumn, UnresolvedColumns>;
    /// Report whether two shapes declare the exact same column names in order.
    fn same_column_names(&self, left: &Shape, right: &Shape) -> ShapeMatch;
    /// Find the column ordinal of `name` in `step_shape`.
    fn find_column_index(
        &self,
        step_shape: &Shape,
        name: NameText<'_>,
    ) -> Result<ColumnNumber, UnresolvedColumns>;
    /// Find the cell kind of `name` in `step_shape`.
    fn find_column_kind(
        &self,
        step_shape: &Shape,
        name: NameText<'_>,
    ) -> Result<CellKind, UnresolvedColumns>;

    /// Propagate final file-subject column backward to crossing inputs.
    fn compute_subject_scopes(
        &self,
        steps: &Steps,
        rule: RuleOrdinal,
        cut: &BTreeSet<StepNumber>,
    ) -> Vec<SubjectUse>;
}

/// The requested columns fact could not be established.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UnresolvedColumns;
