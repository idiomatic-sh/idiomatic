//! `CheckServicePort` the linked program against its original request.
use super::errors::ValidationError;
use crate::check::types::PlanParameter;
use crate::check::types::QueryRequest;
use crate::program::types::WrittenProgram;
/// Validate all steps, outputs and parameter declarations before planning.
pub trait ValidationServicePort: Send + Sync {
    /// Resolve parameter types only after validating the entire linked program.
    ///
    /// # Errors
    /// Returns the first invalid step, output or parameter with its source information.
    fn validate(
        &self,
        program: &WrittenProgram,
        request: &QueryRequest,
    ) -> Result<Vec<PlanParameter>, ValidationError>;
}
