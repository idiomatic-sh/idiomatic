//! Resume expression binding after compiling a predicate.
use crate::compare::concepts::binding::schema::{SelectBindStep, SelectBinder};
use crate::compare::types::BoundComparison;
use crate::operator_catalog::errors::OperatorFault;
use ryo_symbols::intern::types::Dictionary;
use ryo_table::table::schema::Shape;

/// Advance an expression binder between requests for compiled literals.
pub(crate) trait BindingServicePort {
    /// Preserve the earliest admission error if expression binding fails.
    fn bind_select_step(
        &self,
        binder: &mut SelectBinder<'_>,
        compiled: Option<Result<BoundComparison, OperatorFault>>,
        shapes: &[&Shape],
        symbols: &mut Dictionary,
    ) -> Result<SelectBindStep, OperatorFault>;
}
