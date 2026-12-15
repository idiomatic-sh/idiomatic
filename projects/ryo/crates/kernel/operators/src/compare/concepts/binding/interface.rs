//! The text dictionary and path capabilities used while evaluating scalars.
use ryo_symbols::lookup::types::TextBytes;
use ryo_table::table::types::CellWord;

/// Worker data read or written while evaluating a scalar expression.
pub(crate) trait ScalarWords {
    /// Measurements selected for this worker’s symbol dictionary.
    type Instruments: instrumentation::Instruments;
    /// Read the current file's path bytes.
    fn path(&self, file: CellWord) -> TextBytes<'_>;
    /// Retain a spelling in the worker dictionary.
    fn intern_word(&mut self, text: TextBytes<'_>) -> ryo_symbols::lookup::types::TextId;
    /// Resolve a symbol or retain text produced by this expression.
    fn symbols(&mut self) -> &mut ryo_symbols::intern::types::Dictionary;
}

/// Word operations selected by the owner at construction.
pub(crate) trait LiteralBinding {
    /// Dictionary service for binding and lookup.
    type Words: ryo_symbols::intern::interface::InternServicePort;
    /// Borrow the service installed on the owner.
    fn literals(&self) -> &Self::Words;
}

/// Bind the literal values encountered while traversing an expression.
pub(crate) trait ScalarLiterals {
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
        binder: &mut super::schema::SelectBinder<'a>,
        expression: &'a crate::compare::types::FunctionCall,
        shapes: &[&ryo_table::table::schema::Shape],
        symbols: &mut ryo_symbols::intern::types::Dictionary,
    ) -> Result<
        Option<Result<crate::compare::types::Scalar, super::schema::SelectBindStep>>,
        crate::operator_catalog::errors::OperatorFault,
    >;
    /// Descend one `PlanExpression` node, returning either a ready leaf `Scalar`, a `Compare` request,
    /// or `None` after pushing a frame and setting `binder.pending`.
    fn descend_expression<'a>(
        &self,
        binder: &mut super::schema::SelectBinder<'a>,
        expr: &'a crate::compare::types::PlanExpression,
        shapes: &[&ryo_table::table::schema::Shape],
        symbols: &mut ryo_symbols::intern::types::Dictionary,
    ) -> Result<
        Option<Result<crate::compare::types::Scalar, super::schema::SelectBindStep>>,
        crate::operator_catalog::errors::OperatorFault,
    >;
    /// Inner worker for `step_select` before mapping deferred admission faults.
    fn step_select_inner(
        &self,
        binder: &mut super::schema::SelectBinder<'_>,
        compiled: Option<
            Result<
                crate::compare::types::BoundComparison,
                crate::operator_catalog::errors::OperatorFault,
            >,
        >,
        shapes: &[&ryo_table::table::schema::Shape],
        symbols: &mut ryo_symbols::intern::types::Dictionary,
    ) -> Result<super::schema::SelectBindStep, crate::operator_catalog::errors::OperatorFault>;
}
