//! File-local comment directive evaluation.
use crate::shared_flow::schema::DirectiveBatch;
use ryo_language::connection::errors::WalkError;
/// Remove results governed by parsed comments.
pub trait DirectivesServicePort {
    /// Publish surviving results in source order.
    /// # Errors
    /// Refuse invalid ranges or an inconsistent program.
    fn apply(&self, batch: DirectiveBatch<'_>) -> Result<(), WalkError>;
}
