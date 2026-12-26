//! Compose the structural RyoQL parser with caller-selected tokens and instruments.
use crate::pattern::interface::PatternServicePort;
use crate::pattern::types::PatternLibrary;
use crate::query_tokens::interface::QueryTokensServicePort;
use crate::query_tokens::schema::QueryCursor;
use crate::query_tokens::types::GrammarFault;
use instrumentation::Instruments;

/// Construct a structural RyoQL parser over the caller-selected token reader.
#[must_use = "Use the parser to read structural RyoQL rules."]
pub fn new<T, I>(tokens: T, library: PatternLibrary, instruments: I) -> impl PatternServicePort
where
    T: for<'i> QueryTokensServicePort<'i, QueryCursor<'i>, GrammarFault>,
    I: Instruments,
{
    crate::pattern::factory::new(tokens, library, instruments)
}
