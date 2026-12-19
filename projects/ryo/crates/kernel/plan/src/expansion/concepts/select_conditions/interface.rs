//! Scalar expressions, filters, projections, and constant argument lowering.
use crate::lower::errors::PlanLoweringError;
use hashbrown::HashMap;
use ryo_operators::compare::types::PlanConstant;
use ryo_operators::compare::types::PlanExpression;
use ryo_operators::operands::types::ParameterName;
use ryo_operators::operands::types::RowCondition;
use ryo_operators::operands::types::SelectedColumns;
use ryo_ryoql::query_syntax::types::ArgumentValue;
use ryo_ryoql::query_syntax::types::Columns;
use ryo_ryoql::query_syntax::types::Select;

/// Scalar expressions, filters, projections, and constant argument lowering.
pub trait SelectConditionsServicePort: Send + Sync {
    /// Conjoin predicates in written order, matching every row if there are none.
    fn all_conditions(&self, predicates: impl Iterator<Item = PlanExpression>) -> RowCondition;
    /// Lower a `select`'s join keys and `where` filters into a single [`RowCondition`].
    ///
    /// # Errors
    /// Returns a refusal when a predicate operand cannot be bound.
    fn lower_select_condition(
        &self,
        select: &Select,
        parameters: &HashMap<ParameterName, PlanConstant>,
    ) -> Result<RowCondition, PlanLoweringError>;
    /// Lower a `select`'s column projection list.
    ///
    /// # Errors
    /// Returns a refusal when a projected expression cannot be lowered.
    fn lower_selected_columns(
        &self,
        columns: &Columns,
        parameters: &HashMap<ParameterName, PlanConstant>,
    ) -> Result<SelectedColumns, PlanLoweringError>;
    /// Lower a constant call argument value, resolving `$param` references.
    ///
    /// # Errors
    /// Returns a refusal when a named constant or parameter cannot be resolved.
    fn lower_constant(
        &self,
        value: &ArgumentValue,
        parameters: &HashMap<ParameterName, PlanConstant>,
    ) -> Result<PlanConstant, PlanLoweringError>;
}
