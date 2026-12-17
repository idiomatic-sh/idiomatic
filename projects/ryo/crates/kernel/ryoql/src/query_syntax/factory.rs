//! Bind caller-selected dependencies behind the component contract.
use super::interface::QuerySyntaxServicePort;

use super::service::QuerySyntaxService;
use crate::query_tokens::interface::QueryTokensServicePort;
use crate::query_tokens::schema::QueryCursor;
use crate::query_tokens::types::GrammarFault;
use instrumentation::Instruments;
/// Bind the selected collaborators for all requests.
#[must_use = "use this service to process queries"]
pub fn new(
    tokens: impl for<'i> QueryTokensServicePort<'i, QueryCursor<'i>, GrammarFault>,
    instruments: impl Instruments,
) -> impl for<'i> QuerySyntaxServicePort<QueryCursor<'i>, GrammarFault> {
    QuerySyntaxService::new(tokens, instruments)
}
