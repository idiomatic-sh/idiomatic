//! Statement typing contract.
use crate::typing::types::PreparedTyping;
use crate::typing::types::TypedQuery;
use crate::typing::types::TypingRefusal;

/// Check the program in declaration order against prepared catalog and vocabulary data.
pub trait StatementTypingServicePort {
    /// Check the prepared query and report its step count and output headings.
    ///
    /// # Errors
    ///
    /// Return the first fault and the number of steps typed before the refusal.
    fn run_typing(&self, prepared: PreparedTyping<'_>) -> Result<TypedQuery, TypingRefusal>;
}
