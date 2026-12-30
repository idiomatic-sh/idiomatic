//! Measured structural RyoQL admission service over the shared lexical token reader.

use super::concepts::pattern_parser::types::{ParseRequest, ProgramOutcome, RuleOutcome};
use super::interface::PatternServicePort;
use super::types::{MatchRule, PatternError, PatternLibrary, QueryProgram};
use crate::query_tokens::interface::QueryTokensServicePort;
use crate::query_tokens::schema::QueryCursor;
use crate::query_tokens::types::{GrammarFault, QueryView};
use instrumentation::Instruments;
use std::collections::BTreeMap;

impl PatternLibrary {
    /// Create an empty pattern library.
    #[must_use = "discarding the empty library drops the newly constructed catalog"]
    pub const fn empty() -> Self {
        Self(BTreeMap::new())
    }
}

/// Configured structural grammar admission service.
pub(super) struct PatternService<T, I> {
    /// Shared lexical grammar.
    tokens: T,
    /// Imported declarations.
    library: PatternLibrary,
    /// Parser measurements.
    instruments: I,
}

impl<T, I> PatternService<T, I>
where
    I: Instruments,
{
    /// Bind the selected parser dependencies and instrumentation.
    pub(super) const fn new(tokens: T, library: PatternLibrary, instruments: I) -> Self {
        Self {
            tokens,
            library,
            instruments,
        }
    }
}

impl<T, I> PatternServicePort for PatternService<T, I>
where
    T: for<'i> QueryTokensServicePort<'i, QueryCursor<'i>, GrammarFault>,
    I: Instruments,
{
    fn parse(&self, source: QueryView<'_>) -> Result<MatchRule, PatternError> {
        self.instruments.measure(module_path!().into(), || {
            RuleOutcome::from(ParseRequest {
                cursor: QueryCursor::from(<&str>::from(source)),
                tokens: &self.tokens,
                library: &self.library,
            })
            .0
        })
    }

    fn parse_program(&self, source: QueryView<'_>) -> Result<QueryProgram, PatternError> {
        self.instruments.measure(module_path!().into(), || {
            ProgramOutcome::from(ParseRequest {
                cursor: QueryCursor::from(<&str>::from(source)),
                tokens: &self.tokens,
                library: &self.library,
            })
            .0
        })
    }
}
