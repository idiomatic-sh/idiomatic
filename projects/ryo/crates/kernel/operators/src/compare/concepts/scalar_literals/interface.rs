//! Resolve literals and resume the expression traversal.
use ryo_symbols::lookup::types::TextBytes;
/// Bind the literal values encountered while traversing an expression.
pub(crate) trait ScalarLiteralsServicePort {
    /// Resolve a qualified column, or preserve an unqualified literal name.
    fn column<'a>(
        &self,
        column: &crate::compare::types::ExpressionColumn,
        shapes: &[&ryo_table::table::schema::Shape],
        aliases: impl Iterator<Item = &'a crate::compare::types::SourceAlias> + Clone,
        symbols: &mut ryo_symbols::intern::types::Dictionary,
    ) -> Result<crate::compare::types::Scalar, crate::operator_catalog::errors::OperatorFault>;
    /// Intern a literal once during binding.
    fn literal(
        &self,
        symbols: &mut ryo_symbols::intern::types::Dictionary,
        text: TextBytes<'_>,
    ) -> crate::compare::types::Scalar;
    /// Descend a function call expression, hoisting constant predicate right-hand operands to `Test`.
    fn descend_call<'a>(
        &self,
        binder: &mut crate::compare::concepts::binding::schema::SelectBinder<'a>,
        expression: &'a crate::compare::types::FunctionCall,
        shapes: &[&ryo_table::table::schema::Shape],
        symbols: &mut ryo_symbols::intern::types::Dictionary,
    ) -> Result<
        Option<
            Result<
                crate::compare::types::Scalar,
                crate::compare::concepts::binding::schema::SelectBindStep,
            >,
        >,
        crate::operator_catalog::errors::OperatorFault,
    >;
    /// Descend one `PlanExpression` node, returning either a ready leaf `Scalar`, a `CompareServicePort` request,
    /// or `None` after pushing a frame and setting `binder.pending`.
    fn descend_expression<'a>(
        &self,
        binder: &mut crate::compare::concepts::binding::schema::SelectBinder<'a>,
        expr: &'a crate::compare::types::PlanExpression,
        shapes: &[&ryo_table::table::schema::Shape],
        symbols: &mut ryo_symbols::intern::types::Dictionary,
    ) -> Result<
        Option<
            Result<
                crate::compare::types::Scalar,
                crate::compare::concepts::binding::schema::SelectBindStep,
            >,
        >,
        crate::operator_catalog::errors::OperatorFault,
    >;
    /// Inner worker for `step_select` before mapping deferred admission faults.
    fn step_select_inner(
        &self,
        binder: &mut crate::compare::concepts::binding::schema::SelectBinder<'_>,
        compiled: Option<
            Result<
                crate::compare::types::BoundComparison,
                crate::operator_catalog::errors::OperatorFault,
            >,
        >,
        shapes: &[&ryo_table::table::schema::Shape],
        symbols: &mut ryo_symbols::intern::types::Dictionary,
    ) -> Result<
        crate::compare::concepts::binding::schema::SelectBindStep,
        crate::operator_catalog::errors::OperatorFault,
    >;
}
