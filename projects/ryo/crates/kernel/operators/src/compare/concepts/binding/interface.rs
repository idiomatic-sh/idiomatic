//! The text dictionary and path capabilities used while evaluating scalars.
use crate::compare::types::BoundComparison;
use crate::operator_catalog::errors::OperatorFault;
use ryo_symbols::TextBytes;
use ryo_table::CellWord;

/// Worker data read or written while evaluating a scalar expression.
pub(crate) trait ScalarWords {
    /// Read the current file's path bytes.
    fn path(&self, file: CellWord) -> TextBytes<'_>;
    /// Resolve a symbol or retain text produced by this expression.
    fn symbols(&mut self) -> &mut ryo_symbols::Dictionary;
}

/// Advance an expression binder between requests for compiled literals.
pub(crate) trait SelectBinding {
    /// Preserve the earliest admission error if expression binding fails.
    fn bind_select_step(
        &self,
        binder: &mut super::schema::SelectBinder<'_>,
        compiled: Option<Result<BoundComparison, OperatorFault>>,
        shapes: &[&ryo_table::Shape],
        symbols: &mut impl ryo_symbols::Intern,
    ) -> Result<super::schema::SelectBindStep, OperatorFault>;
}
