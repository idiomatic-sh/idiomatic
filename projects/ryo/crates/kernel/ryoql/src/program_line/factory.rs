//! Bind caller-selected dependencies behind the component contract.
use super::interface::ProgramLineServicePort;
use super::service::ProgramLineEnv;
use super::service::ProgramLineService;
use crate::query_syntax::interface::QuerySyntaxServicePort;
use crate::query_tokens::interface::QueryTokensServicePort;
use crate::query_tokens::types::QueryGrammar;
use instrumentation::Instruments;
/// Bind the selected collaborators for all requests.
#[must_use = "use this service to process queries"]
pub fn new(
    expressions: impl for<'i> QuerySyntaxServicePort<
        <QueryGrammar as ProgramLineEnv>::Cursor<'i>,
        <QueryGrammar as ProgramLineEnv>::Fault,
    >,
    tokens: impl for<'i> QueryTokensServicePort<
        'i,
        <QueryGrammar as ProgramLineEnv>::Cursor<'i>,
        <QueryGrammar as ProgramLineEnv>::Fault,
    >,
    instruments: impl Instruments,
) -> impl for<'i> ProgramLineServicePort<
    <QueryGrammar as ProgramLineEnv>::Cursor<'i>,
    <QueryGrammar as ProgramLineEnv>::Fault,
> {
    ProgramLineService::new(expressions, tokens, instruments)
}
