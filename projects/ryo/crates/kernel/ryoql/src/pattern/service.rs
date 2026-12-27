//! Iterative structural grammar parser over the shared RyoQL token reader.

mod clauses;
mod cursor;
mod shape;
mod shape_steps;

use self::clauses::{ParsedDeclaration, read_clause, read_declaration_body, read_match_or_extract};
use self::cursor::{ParseCursor, ParsedDeclarations};
use super::concepts::compare::schema::{ParsedCompareClause, ParsedParamDecl};
use super::constants::{self as words, Terminal};
use super::interface::PatternServicePort;
use super::schema::{ConsumedEnd, DeclarationKind, ProgramClauses, Punctuation};
use super::types::{MatchRule, PatternError, PatternLibrary, QueryProgram};
use crate::query_tokens::interface::QueryTokensServicePort;
use crate::query_tokens::schema::QueryCursor;
use crate::query_tokens::types::{ByteOffset, GrammarFault, QueryView};
use instrumentation::Instruments;

/// Configured structural grammar.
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
            let mut input = ParseCursor::new(<&str>::from(source), &self.tokens);
            let decls = self.read_declarations(&mut input)?;
            let first = read_clause(&mut input, &self.library)?;
            let mut alternatives = Vec::new();
            while !<&str>::from(input.space()).is_empty() {
                if alternatives.is_empty() {
                    alternatives.reserve(2);
                }
                alternatives.push(read_clause(&mut input, &self.library)?);
            }
            Ok(MatchRule {
                params: decls.params,
                patterns: decls.patterns,
                steps: decls.steps,
                consts: decls.consts,
                first,
                alternatives,
            })
        })
    }

    fn parse_program(&self, source: QueryView<'_>) -> Result<QueryProgram, PatternError> {
        self.instruments.measure(module_path!().into(), || {
            let mut input = ParseCursor::new(<&str>::from(source), &self.tokens);
            let decls = self.read_declarations(&mut input)?;
            let mut clauses = ProgramClauses::empty();
            let mut compare_clauses = Vec::new();
            while !<&str>::from(input.space()).is_empty() {
                if input.keyword(words::COMPARE).is_ok() {
                    if compare_clauses.is_empty() {
                        compare_clauses.reserve(2);
                    }
                    let ParsedCompareClause(clause) =
                        ParsedCompareClause::try_from((&mut input.cursor, &self.tokens))?;
                    compare_clauses.push(clause);
                } else {
                    let (head, specs) = read_match_or_extract(&mut input, &self.library)?;
                    clauses.emit_output_specs(specs, head, input.offset())?;
                }
            }
            if clauses.match_clauses.is_empty()
                && clauses.extract_clauses.is_empty()
                && compare_clauses.is_empty()
            {
                return Err(input.offset().into());
            }
            Ok(QueryProgram {
                params: decls.params,
                patterns: decls.patterns,
                steps: decls.steps,
                consts: decls.consts,
                match_clauses: clauses.match_clauses,
                extract_clauses: clauses.extract_clauses,
                compare_clauses,
            })
        })
    }
}

impl<T, I> PatternService<T, I>
where
    T: for<'i> QueryTokensServicePort<'i, QueryCursor<'i>, GrammarFault>,
    I: Instruments,
{
    /// Read top-level `param`, `pattern`, `step`, `const`, and `import` declarations.
    fn read_declarations(
        &self,
        input: &mut ParseCursor<'_, '_, T>,
    ) -> Result<ParsedDeclarations, PatternError> {
        let mut decls = ParsedDeclarations::empty();
        loop {
            if input.keyword(words::PARAM).is_ok() {
                let ParsedParamDecl(param) =
                    ParsedParamDecl::try_from((&mut input.cursor, &self.tokens))?;
                input.mark(Punctuation(';'))?;
                decls.params.push(param);
                continue;
            }
            let import = input.keyword(words::IMPORT);
            let decl_kind = if input.keyword(words::PATTERN).is_ok() {
                DeclarationKind::Pattern
            } else if input.keyword(words::STEP).is_ok() {
                DeclarationKind::Step
            } else if input.keyword(words::CONST).is_ok() {
                DeclarationKind::Const
            } else if import.is_ok() {
                return Err(input.offset().into());
            } else {
                break;
            };
            let declared = input.name()?;
            let parsed = if import.is_ok() {
                input.keyword(words::FROM)?;
                let module = input.name()?;
                let source = self.library.0.get(&module).ok_or(input.offset())?;
                let mut external = ParseCursor::new(source.as_ref(), &self.tokens);
                let read_import = || -> Result<_, ByteOffset> {
                    external.keyword(Terminal::from(decl_kind))?;
                    external.skip_space();
                    let start = external.offset();
                    if external.name()? != declared {
                        return Err(start);
                    }
                    let decl = read_declaration_body(&mut external, decl_kind, declared)?;
                    external.mark(Punctuation(';'))?;
                    let ConsumedEnd = ConsumedEnd::try_from(&mut external.cursor)?;
                    Ok(decl)
                };
                read_import().map_err(|offset| PatternError::Module(module, offset))?
            } else {
                read_declaration_body(input, decl_kind, declared)?
            };
            match parsed {
                ParsedDeclaration::Pattern(def) => decls.patterns.push(def),
                ParsedDeclaration::Step(def) => decls.steps.push(def),
                ParsedDeclaration::Const(def) => decls.consts.push(def),
            }
            input.mark(Punctuation(';'))?;
        }
        Ok(decls)
    }
}
