//! Bind caller-selected dependencies behind the component contract.
use super::interface::QueryTokensServicePort;

use super::service::QueryTokensService;
use crate::query_tokens::schema::QueryCursor;
use crate::query_tokens::types::GrammarFault;
use instrumentation::Instruments;
/// Bind the selected collaborators for all requests.
#[must_use = "use this service to process queries"]
pub fn new(
    instruments: impl Instruments,
) -> impl for<'i> QueryTokensServicePort<'i, QueryCursor<'i>, GrammarFault> {
    QueryTokensService::new(instruments)
}
