//! Factory binding the token reader, imported catalog, and instruments into `PatternParserServicePort`.

use super::interface::PatternParserServicePort;
use super::service::PatternParserService;
use crate::pattern::types::PatternLibrary;
use crate::query_tokens::interface::QueryTokensServicePort;
use crate::query_tokens::schema::QueryCursor;
use crate::query_tokens::types::GrammarFault;
use instrumentation::Instruments;

/// Construct a measured `PatternParserServicePort`.
#[must_use = "use the constructed pattern parser rather than discarding it"]
pub fn new<T, I>(lexer: T, catalog: PatternLibrary, instruments: I) -> impl PatternParserServicePort
where
    T: for<'i> QueryTokensServicePort<'i, QueryCursor<'i>, GrammarFault>,
    I: Instruments,
{
    PatternParserService::new(lexer, catalog, instruments)
}
