//! The text dictionary, path, and literal comparison capabilities used while binding and evaluating scalars.
use crate::compare::types::{
    BoundComparison, Function, LiteralText, PlanExpression, PredicateOutcome, Scalar, SourceAlias,
};
use crate::operator_catalog::errors::OperatorFault;
use ryo_symbols::{Intern, TextBytes};
use ryo_table::{CellWord, ColumnRead, RowNumber, Shape};

/// Worker data read or written while evaluating a scalar expression.
pub(crate) trait ScalarWords {
    /// Read the current file's path bytes.
    fn path(&self, file: CellWord) -> TextBytes<'_>;
    /// Resolve a symbol or retain text produced by this expression.
    fn symbols(&mut self) -> &mut ryo_symbols::Dictionary;
}

/// Crate-internal scalar binding and row evaluation backed by an injected comparison service.
pub(crate) trait ScalarCompare {
    /// Bind one literal as the right operand.
    fn bind_comparison(
        &self,
        function: Function,
        right: TextBytes<'_>,
    ) -> Result<BoundComparison, OperatorFault>;
    /// Compile all alternative globs from the query.
    fn bind_glob_list(&self, patterns: &[LiteralText]) -> Result<BoundComparison, OperatorFault>;
    /// Resolve column aliases and bind literal patterns before scanning.
    fn bind_expression<'a>(
        &self,
        expr: &PlanExpression,
        shapes: &[&Shape],
        aliases: impl Iterator<Item = &'a SourceAlias> + Clone,
        symbols: &mut impl Intern,
        admission: &mut Option<Box<OperatorFault>>,
    ) -> Result<Scalar, OperatorFault>;
    /// Test a prepared predicate against the source cursors.
    fn selected<C>(
        &self,
        predicate: &Scalar,
        columns: &[Vec<C>],
        rows: &[RowNumber],
        resources: &mut impl ScalarWords,
    ) -> Result<PredicateOutcome, OperatorFault>
    where
        C: ColumnRead;
    /// Evaluate one output expression into the worker's word domain.
    fn projected<C>(
        &self,
        operand: &Scalar,
        columns: &[Vec<C>],
        rows: &[RowNumber],
        resources: &mut impl ScalarWords,
    ) -> Result<CellWord, OperatorFault>
    where
        C: ColumnRead;
}
