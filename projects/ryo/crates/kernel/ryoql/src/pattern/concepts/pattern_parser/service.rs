//! Measured iterative parser service implementing `PatternParserServicePort`.

use super::interface::PatternParserServicePort;
use super::types::{ParseRequest, ParseStream, ProgramOutcome, RuleOutcome};
use crate::pattern::types::{MatchRule, PatternError, PatternLibrary, QueryProgram};
use crate::query_tokens::interface::QueryTokensServicePort;
use crate::query_tokens::schema::QueryCursor;
use crate::query_tokens::types::{GrammarFault, QueryView};
use instrumentation::Instruments;

mod builders;
mod clauses;
mod compare;
mod declarations;
mod expressions;
mod match_clauses;
mod program;
mod shape;
mod shape_atoms;
mod stream;

/// Measured structural grammar parser backed by an injected lexical token reader.
pub(super) struct PatternParserService<T, I> {
    /// Shared lexical token reader.
    lexer: T,
    /// Imported declaration catalog.
    catalog: PatternLibrary,
    /// Parser measurements.
    instruments: I,
}

impl<T, I> PatternParserService<T, I>
where
    I: Instruments,
{
    /// Bind the token reader, imported catalog, and instrumentation.
    pub(super) const fn new(lexer: T, catalog: PatternLibrary, instruments: I) -> Self {
        Self {
            lexer,
            catalog,
            instruments,
        }
    }
}

impl<T, I> PatternParserServicePort for PatternParserService<T, I>
where
    T: for<'i> QueryTokensServicePort<'i, QueryCursor<'i>, GrammarFault>,
    I: Instruments,
{
    fn parse_rule(&self, source: QueryView<'_>) -> Result<MatchRule, PatternError> {
        self.instruments.measure(module_path!().into(), || {
            RuleOutcome::from(ParseRequest {
                cursor: QueryCursor::from(<&str>::from(source)),
                tokens: &self.lexer,
                library: &self.catalog,
            })
            .0
        })
    }

    fn parse_program(&self, source: QueryView<'_>) -> Result<QueryProgram, PatternError> {
        self.instruments.measure(module_path!().into(), || {
            ProgramOutcome::from(ParseRequest {
                cursor: QueryCursor::from(<&str>::from(source)),
                tokens: &self.lexer,
                library: &self.catalog,
            })
            .0
        })
    }
}

impl<T> From<ParseRequest<'_, '_, T>> for RuleOutcome
where
    T: for<'i> QueryTokensServicePort<'i, QueryCursor<'i>, GrammarFault>,
{
    fn from(req: ParseRequest<'_, '_, T>) -> Self {
        let mut stream = ParseStream {
            cursor: req.cursor,
            tokens: req.tokens,
        };
        Self(stream.parse_rule_body(req.library))
    }
}

impl<T> From<ParseRequest<'_, '_, T>> for ProgramOutcome
where
    T: for<'i> QueryTokensServicePort<'i, QueryCursor<'i>, GrammarFault>,
{
    fn from(req: ParseRequest<'_, '_, T>) -> Self {
        let mut stream = ParseStream {
            cursor: req.cursor,
            tokens: req.tokens,
        };
        Self(stream.parse_program_body(req.library))
    }
}
