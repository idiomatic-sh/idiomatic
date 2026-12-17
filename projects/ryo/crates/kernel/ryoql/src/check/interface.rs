//! Front-check operations available to planning and admission callers.
use crate::check::errors::CheckError;
use crate::check::types::CheckedQuery;
use crate::check::types::QueryRequest;
use crate::check::types::QuerySummary;
use crate::parse::types::ParsedModules;
use crate::query_tokens::types::Attribution;
use crate::query_tokens::types::QueryView;
/// Link and validate a request without lowering or running its expressions.
pub trait CheckServicePort: Send + Sync {
    /// Parse all documents and check the request.
    ///
    /// # Errors
    ///
    /// Returns the original located parse, linking or declaration failure.
    fn check(&self, request: QueryRequest) -> Result<CheckedQuery, CheckError>;
    /// Parse only the root over an already parsed catalog.
    ///
    /// # Errors
    ///
    /// Returns a root parse error or a linking or validation failure using the supplied module set.
    fn check_parsed(
        &self,
        request: QueryRequest,
        modules: &ParsedModules,
    ) -> Result<CheckedQuery, CheckError>;
    /// Attribute the one matching kind comparison, when unambiguous.
    fn locate(&self, query: &CheckedQuery, word: QueryView<'_>) -> Attribution;
    /// Report relations and operators in first-use order.
    fn summary(&self, query: &CheckedQuery) -> QuerySummary;
}
