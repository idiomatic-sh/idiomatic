//! Parsers for top-level declarations and Stage-1 `match`/`extract`/`emit` clauses.

use super::super::types::{
    ParseStream, ParsedDeclarationBody, ParsedDeclarations, ParsedExtractBody,
    ParsedMatchOrExtract, ParsedProjection, ParsedShape,
};
use super::builders;
use crate::pattern::constants::{self as words, Terminal};
use crate::pattern::schema::{
    CLAUSE_ONLY_FACTS, ClauseOutput, ClauseOutputSpec, DeclarationKind, MatchHead, OutputKeyword,
    Punctuation,
};
use crate::pattern::types::{PatternError, PatternLibrary, WrittenClause};
use crate::query_tokens::interface::QueryTokensServicePort;
use crate::query_tokens::schema::QueryCursor;
use crate::query_tokens::types::{ByteOffset, GrammarFault};

impl<T> ParseStream<'_, '_, T>
where
    T: for<'s> QueryTokensServicePort<'s, QueryCursor<'s>, GrammarFault>,
{
    /// Read all leading `param`, `pattern`, `step`, `const`, and `import` declarations.
    pub(super) fn read_declarations(
        &mut self,
        library: &PatternLibrary,
    ) -> Result<ParsedDeclarations, PatternError> {
        let mut decls = ParsedDeclarations {
            params: Vec::new(),
            patterns: Vec::new(),
            steps: Vec::new(),
            consts: Vec::new(),
        };
        loop {
            if self.consume_keyword(words::PARAM).is_ok() {
                let param = self.parse_param_decl()?;
                self.consume_mark(Punctuation(';'))?;
                decls.params.push(param);
                continue;
            }
            let import = self.consume_keyword(words::IMPORT);
            let decl_kind = if self.consume_keyword(words::PATTERN).is_ok() {
                DeclarationKind::Pattern
            } else if self.consume_keyword(words::STEP).is_ok() {
                DeclarationKind::Step
            } else if self.consume_keyword(words::CONST).is_ok() {
                DeclarationKind::Const
            } else if import.is_ok() {
                return Err(self.offset().into());
            } else {
                break;
            };
            let declared = self.consume_name()?;
            let parsed = if import.is_ok() {
                self.consume_keyword(words::FROM)?;
                let module = self.consume_name()?;
                let source = library.0.get(&module).ok_or(self.offset())?;
                let mut external = ParseStream {
                    cursor: QueryCursor::from(source.as_ref()),
                    tokens: self.tokens,
                };
                let read_import = || -> Result<_, ByteOffset> {
                    external.consume_keyword(Terminal::from(decl_kind))?;
                    external.skip_space();
                    let start = external.offset();
                    if external.consume_name()? != declared {
                        return Err(start);
                    }
                    let decl = external.parse_declaration_body(decl_kind, declared)?;
                    external.consume_mark(Punctuation(';'))?;
                    external.consume_end()?;
                    Ok(decl)
                };
                read_import().map_err(|offset| PatternError::Module(module, offset))?
            } else {
                self.parse_declaration_body(decl_kind, declared)?
            };
            match parsed {
                ParsedDeclarationBody::Pattern(def) => decls.patterns.push(def),
                ParsedDeclarationBody::Step(def) => decls.steps.push(def),
                ParsedDeclarationBody::Const(def) => decls.consts.push(def),
            }
            self.consume_mark(Punctuation(';'))?;
        }
        Ok(decls)
    }

    /// Parse a Stage-1 `match` head together with its trailing `emit`, `exclude`, or `extract` specs.
    pub(super) fn parse_match_or_extract(
        &mut self,
        library: &PatternLibrary,
    ) -> Result<ParsedMatchOrExtract, PatternError> {
        self.consume_keyword(words::MATCH)?;
        let ParsedShape {
            pattern: root,
            conditions,
            or_groups,
        } = self.parse_shape(CLAUSE_ONLY_FACTS)?;
        self.consume_mark(Punctuation(';'))?;
        let mut specs = Vec::with_capacity(2);
        loop {
            if self.consume_keyword(words::EXTRACT).is_ok() {
                let ParsedExtractBody { relation, columns } = self.parse_extract_body()?;
                let suppression = self.parse_suppression(library)?;
                self.consume_mark(Punctuation(';'))?;
                specs.push(ClauseOutputSpec::Extract {
                    suppression,
                    relation,
                    columns,
                });
            } else if let OutputKeyword::Present(output) =
                if self.consume_keyword(words::EXCLUDE).is_ok() {
                    OutputKeyword::Present(ClauseOutput::Exclude)
                } else if self.consume_keyword(words::EMIT).is_ok() {
                    OutputKeyword::Present(ClauseOutput::Emit)
                } else {
                    OutputKeyword::Absent
                }
            {
                let ParsedProjection { emit, extent: proj } = self.parse_projection()?;
                let extent = builders::build_clause_extent(output, proj, self.offset())?;
                let suppression = self.parse_suppression(library)?;
                self.consume_mark(Punctuation(';'))?;
                specs.push(ClauseOutputSpec::Match {
                    emit,
                    extent,
                    suppression,
                });
            } else if specs.is_empty() {
                return Err(self.offset().into());
            } else {
                break;
            }
        }
        Ok(ParsedMatchOrExtract {
            head: MatchHead {
                root,
                conditions,
                or_groups,
            },
            specs,
        })
    }

    /// Parse a single Stage-1 `match ...; emit|exclude ...;` clause.
    pub(super) fn parse_written_clause(
        &mut self,
        library: &PatternLibrary,
    ) -> Result<WrittenClause, PatternError> {
        self.consume_keyword(words::MATCH)?;
        let ParsedShape {
            pattern: root,
            conditions,
            or_groups,
        } = self.parse_shape(CLAUSE_ONLY_FACTS)?;
        self.consume_mark(Punctuation(';'))?;
        let output = if self.consume_keyword(words::EXCLUDE).is_ok() {
            ClauseOutput::Exclude
        } else {
            self.consume_keyword(words::EMIT)?;
            ClauseOutput::Emit
        };
        let ParsedProjection { emit, extent: proj } = self.parse_projection()?;
        let extent = builders::build_clause_extent(output, proj, self.offset())?;
        let suppression = self.parse_suppression(library)?;
        self.consume_mark(Punctuation(';'))?;
        Ok(WrittenClause {
            root,
            emit,
            extent,
            conditions,
            or_groups,
            suppression,
        })
    }
}
