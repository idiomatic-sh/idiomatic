//! Bind caller-selected dependencies behind the component contract.
use super::interface::QueryTokensServicePort;
use super::service::QueryTokensEnv;
use super::service::QueryTokensService;
use crate::query_tokens::types::QueryGrammar;
use instrumentation::Instruments;
/// Bind the selected collaborators for all requests.
#[must_use = "use this service to process queries"]
pub fn new(
    instruments: impl Instruments,
) -> impl for<'i> QueryTokensServicePort<
    'i,
    <QueryGrammar as QueryTokensEnv>::Cursor<'i>,
    <QueryGrammar as QueryTokensEnv>::Fault,
> {
    QueryTokensService::new(instruments)
}
