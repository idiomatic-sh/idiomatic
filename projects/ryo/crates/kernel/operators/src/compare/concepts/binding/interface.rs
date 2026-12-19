//! Resume expression binding after compiling a predicate.
use super::schema::BindingReply;
use crate::compare::concepts::binding::schema::{SelectBindStep, SelectBinder};
use crate::compare::concepts::binding_words::interface::BindingWordsServicePort;
use crate::operator_catalog::errors::OperatorFault;
use ryo_symbols::intern::types::Dictionary;
use ryo_table::table::schema::Shape;

/// Advance an expression binder between requests for compiled literals.
pub trait BindingServicePort: BindingWordsServicePort + Clone + Send + Sync {
    /// Preserve the earliest admission error if expression binding fails.
    ///
    /// # Errors
    /// Return the earliest admission fault or reject an invalid continuation.
    fn bind_select_step(
        &self,
        binder: &mut SelectBinder<'_>,
        reply: BindingReply,
        shapes: &[&Shape],
        symbols: &mut Dictionary,
    ) -> Result<SelectBindStep, OperatorFault>;
}
