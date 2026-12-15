//! Resolve literals and resume the expression traversal.
use crate::compare::concepts::binding::schema::{SelectBindStep, SelectBinder};
use crate::compare::types::{
    BoundComparison, ExpressionColumn, FunctionCall, PlanExpression, Scalar, SourceAlias,
};
use crate::operator_catalog::errors::OperatorFault;
use ryo_symbols::intern::types::Dictionary;
use ryo_symbols::lookup::types::TextBytes;
use ryo_table::table::schema::Shape;

/// Bind the literal values encountered while traversing an expression.
pub(crate) trait ScalarLiteralsServicePort {
    /// Resolve a qualified column, or preserve an unqualified literal name.
    fn column<'a>(
        &self,
        column: &ExpressionColumn,
        shapes: &[&Shape],
        aliases: impl Iterator<Item = &'a SourceAlias> + Clone,
        symbols: &mut Dictionary,
    ) -> Result<Scalar, OperatorFault>;
    /// Intern a literal once during binding.
    fn literal(&self, symbols: &mut Dictionary, text: TextBytes<'_>) -> Scalar;
    /// Descend a function call expression, hoisting constant predicate right-hand operands to `Test`.
    fn descend_call<'a>(
        &self,
        binder: &mut SelectBinder<'a>,
        expression: &'a FunctionCall,
        shapes: &[&Shape],
        symbols: &mut Dictionary,
    ) -> Result<Option<Result<Scalar, SelectBindStep>>, OperatorFault>;
    /// Descend one `PlanExpression` node, returning either a ready leaf `Scalar`, a `CompareServicePort` request,
    /// or `None` after pushing a frame and setting `binder.pending`.
    fn descend_expression<'a>(
        &self,
        binder: &mut SelectBinder<'a>,
        expr: &'a PlanExpression,
        shapes: &[&Shape],
        symbols: &mut Dictionary,
    ) -> Result<Option<Result<Scalar, SelectBindStep>>, OperatorFault>;
    /// Inner worker for `step_select` before mapping deferred admission faults.
    fn step_select_inner(
        &self,
        binder: &mut SelectBinder<'_>,
        compiled: Option<Result<BoundComparison, OperatorFault>>,
        shapes: &[&Shape],
        symbols: &mut Dictionary,
    ) -> Result<SelectBindStep, OperatorFault>;
}
