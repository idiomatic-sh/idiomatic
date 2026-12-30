//! Bind the shared lexical grammar and measurement kit.
use super::interface::PatternServicePort;
use super::service::PatternService;
use super::types::PatternLibrary;
use crate::query_tokens::interface::QueryTokensServicePort;
use crate::query_tokens::schema::QueryCursor;
use crate::query_tokens::types::GrammarFault;
use instrumentation::Instruments;

/// Construct the structural parser.
pub(crate) fn new(
    tokens: impl for<'i> QueryTokensServicePort<'i, QueryCursor<'i>, GrammarFault>,
    library: PatternLibrary,
    instruments: impl Instruments,
) -> impl PatternServicePort {
    PatternService::new(tokens, library, instruments)
}
