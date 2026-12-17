//! Bind caller-selected dependencies behind the component contract.
use super::interface::ProgramLineServicePort;

use super::service::ProgramLineService;
use crate::query_syntax::interface::QuerySyntaxServicePort;
use crate::query_tokens::interface::QueryTokensServicePort;
use crate::query_tokens::schema::QueryCursor;
use crate::query_tokens::types::GrammarFault;
use instrumentation::Instruments;
/// Bind the selected collaborators for all requests.
#[must_use = "use this service to process queries"]
pub fn new(
    expressions: impl for<'i> QuerySyntaxServicePort<QueryCursor<'i>, GrammarFault>,
    tokens: impl for<'i> QueryTokensServicePort<'i, QueryCursor<'i>, GrammarFault>,
    instruments: impl Instruments,
) -> impl for<'i> ProgramLineServicePort<QueryCursor<'i>, GrammarFault> {
    ProgramLineService::new(expressions, tokens, instruments)
}
