//! Decode structured operator arguments from primitive values.

use crate::arguments::types::GivenArgs;
use crate::lower::errors::PlanLoweringError;
use ryo_operators::operands::types::AsOfBound;
use ryo_operators::operands::types::ConstantRow;
use ryo_operators::operands::types::Direction;
use ryo_operators::operands::types::ExtendedValue;
use ryo_operators::operands::types::OrderComparison;
use ryo_operators::operands::types::OutputColumn;
use ryo_operators::operator_catalog::types::EdgeArguments;
use ryo_operators::operator_catalog::types::GroupOrderArguments;
use ryo_table::table::types::ColumnName;

/// Parse relational, graph and ordering arguments.
pub trait ParsersServicePort: Send + Sync {
    /// Take an axis `direction` argument.
    ///
    /// # Errors
    ///
    /// Returns the operator and argument that failed validation.
    fn take_direction(&self, given: &mut GivenArgs<'_>) -> Result<Direction, PlanLoweringError>;
    /// Take an `as-of` `bound` argument.
    ///
    /// # Errors
    ///
    /// Returns the operator and argument that failed validation.
    fn take_bound(&self, given: &mut GivenArgs<'_>) -> Result<AsOfBound, PlanLoweringError>;
    /// Take an ordered join's `output` map (`{out: [side, col], ...}`).
    ///
    /// # Errors
    ///
    /// Returns the operator and argument that failed validation.
    fn take_output_columns(
        &self,
        given: &mut GivenArgs<'_>,
    ) -> Result<Vec<OutputColumn>, PlanLoweringError>;
    /// Take `extend`'s `values` map.
    ///
    /// # Errors
    ///
    /// Returns the operator and argument that failed validation.
    fn take_extended_values(
        &self,
        given: &mut GivenArgs<'_>,
    ) -> Result<Vec<ExtendedValue>, PlanLoweringError>;
    /// Take `rows`'s `from` list of constant rows (either lists or column-keyed maps).
    ///
    /// # Errors
    ///
    /// Returns the operator and argument that failed validation.
    fn take_constant_rows(
        &self,
        given: &mut GivenArgs<'_>,
        columns: &[ColumnName],
    ) -> Result<Vec<ConstantRow>, PlanLoweringError>;
    /// Take `closure` / `follow` edge arguments.
    ///
    /// # Errors
    ///
    /// Returns the operator and argument that failed validation.
    fn take_edges(&self, given: &mut GivenArgs<'_>) -> Result<EdgeArguments, PlanLoweringError>;
    /// Take `group-min` / `group-max` arguments.
    ///
    /// # Errors
    ///
    /// Returns the operator and argument that failed validation.
    fn take_group_order(
        &self,
        given: &mut GivenArgs<'_>,
    ) -> Result<GroupOrderArguments, PlanLoweringError>;
    /// Take `order`'s `by` list of `[column, comparison, direction?]`.
    ///
    /// # Errors
    ///
    /// Returns the operator and argument that failed validation.
    fn take_order_by(
        &self,
        given: &mut GivenArgs<'_>,
    ) -> Result<Vec<OrderComparison>, PlanLoweringError>;
}
