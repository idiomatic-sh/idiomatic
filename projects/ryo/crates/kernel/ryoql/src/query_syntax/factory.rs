//! Bind caller-selected dependencies behind the component contract.
use super::interface::QuerySyntaxServicePort;
use super::service::QuerySyntaxEnv;
use super::service::QuerySyntaxService;
use crate::query_tokens::interface::QueryTokensServicePort;
use crate::query_tokens::types::QueryGrammar;
use instrumentation::Instruments;
/// Bind the selected collaborators for all requests.
#[must_use = "use this service to process queries"]
pub fn new(
    tokens: impl for<'i> QueryTokensServicePort<
        'i,
        <QueryGrammar as QuerySyntaxEnv>::Cursor<'i>,
        <QueryGrammar as QuerySyntaxEnv>::Fault,
    >,
    instruments: impl Instruments,
) -> impl for<'i> QuerySyntaxServicePort<
    <QueryGrammar as QuerySyntaxEnv>::Cursor<'i>,
    <QueryGrammar as QuerySyntaxEnv>::Fault,
> {
    QuerySyntaxService::new(tokens, instruments)
}
