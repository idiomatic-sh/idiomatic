//! Resolve column references and intern literal values.
use crate::compare::types::{ExpressionColumn, Scalar, SourceAlias};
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
}
