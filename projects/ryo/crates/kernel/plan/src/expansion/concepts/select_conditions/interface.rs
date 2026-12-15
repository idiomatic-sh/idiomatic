//! Scalar expressions, filters, projections, and constant argument lowering.
use crate::lower::types::PlanLoweringError;
use hashbrown::HashMap;
use ryo_operators::{ParameterName, PlanConstant, RowCondition};
use ryo_operators::{PlanExpression, SelectedColumns};
use ryo_ryoql::Select;
use ryo_ryoql::{ArgumentValue, Columns};

/// Scalar expressions, filters, projections, and constant argument lowering.
pub(crate) trait SelectConditionsServicePort: Send + Sync {
    /// Conjoin predicates in written order, matching every row if there are none.
    fn all_conditions(&self, predicates: impl Iterator<Item = PlanExpression>) -> RowCondition;
    /// Lower a `select`'s join keys and `where` filters into a single [`RowCondition`].
    fn lower_select_condition(
        &self,
        select: &Select,
        parameters: &HashMap<ParameterName, PlanConstant>,
    ) -> Result<RowCondition, PlanLoweringError>;
    /// Lower a `select`'s column projection list.
    fn lower_selected_columns(
        &self,
        columns: &Columns,
        parameters: &HashMap<ParameterName, PlanConstant>,
    ) -> Result<SelectedColumns, PlanLoweringError>;
    /// Lower a constant call argument value, resolving `$param` references.
    fn lower_constant(
        &self,
        value: &ArgumentValue,
        parameters: &HashMap<ParameterName, PlanConstant>,
    ) -> Result<PlanConstant, PlanLoweringError>;
}
