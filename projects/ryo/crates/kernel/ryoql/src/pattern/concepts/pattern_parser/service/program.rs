//! Top-level Stage-1 rule and multi-stage program assembly over `ParseStream`.

use super::super::types::ParseStream;
use crate::pattern::constants as words;
use crate::pattern::schema::{ClauseOutputSpec, MatchHead, ProgramClauses};
use crate::pattern::types::{
    MatchRule, PatternError, PatternLibrary, QueryProgram, WrittenClause, WrittenExtractClause,
};
use crate::query_tokens::interface::QueryTokensServicePort;
use crate::query_tokens::schema::QueryCursor;
use crate::query_tokens::types::{ByteOffset, GrammarFault};
use std::iter;

impl<T> ParseStream<'_, '_, T>
where
    T: for<'s> QueryTokensServicePort<'s, QueryCursor<'s>, GrammarFault>,
{
    /// Parse a full Stage-1 `MatchRule` (declarations, primary clause, and trailing alternatives).
    pub(super) fn parse_rule_body(
        &mut self,
        library: &PatternLibrary,
    ) -> Result<MatchRule, PatternError> {
        let decls = self.read_declarations(library)?;
        let first = self.parse_written_clause(library)?;
        let alternatives = if <&str>::from(self.trim_space()).is_empty() {
            Vec::new()
        } else {
            let mut items = Vec::with_capacity(2);
            while !<&str>::from(self.trim_space()).is_empty() {
                items.push(self.parse_written_clause(library)?);
            }
            items
        };
        Ok(MatchRule {
            params: decls.params,
            patterns: decls.patterns,
            steps: decls.steps,
            consts: decls.consts,
            first,
            alternatives,
        })
    }

    /// Parse a full multi-stage `QueryProgram` (`param`, `match`/`extract`, and `compare`).
    pub(super) fn parse_program_body(
        &mut self,
        library: &PatternLibrary,
    ) -> Result<QueryProgram, PatternError> {
        let decls = self.read_declarations(library)?;
        let mut clauses = ProgramClauses {
            match_clauses: Vec::new(),
            extract_clauses: Vec::new(),
        };
        let mut compare_clauses = Vec::with_capacity(1);
        while !<&str>::from(self.trim_space()).is_empty() {
            if self.consume_keyword(words::COMPARE).is_ok() {
                compare_clauses.push(self.parse_compare_clause()?);
            } else {
                let parsed = self.parse_match_or_extract(library)?;
                clauses = append_output_specs(clauses, parsed.specs, parsed.head, self.offset())?;
            }
        }
        if clauses.match_clauses.is_empty()
            && clauses.extract_clauses.is_empty()
            && compare_clauses.is_empty()
        {
            return Err(self.offset().into());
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
    }
}

/// Expand all trailing output specs for one `match` head into `clauses`.
fn append_output_specs(
    mut clauses: ProgramClauses,
    specs: Vec<ClauseOutputSpec>,
    head: MatchHead,
    error_pos: ByteOffset,
) -> Result<ProgramClauses, PatternError> {
    let count = specs.len();
    if count == 0 {
        return Err(error_pos.into());
    }
    for (spec, owned_head) in specs.into_iter().zip(iter::repeat_n(head, count)) {
        match spec {
            ClauseOutputSpec::Extract {
                suppression,
                relation,
                columns,
            } => clauses.extract_clauses.push(WrittenExtractClause {
                root: owned_head.root,
                conditions: owned_head.conditions,
                or_groups: owned_head.or_groups,
                suppression,
                relation,
                columns,
            }),
            ClauseOutputSpec::Match {
                emit,
                extent,
                suppression,
            } => clauses.match_clauses.push(WrittenClause {
                root: owned_head.root,
                emit,
                extent,
                conditions: owned_head.conditions,
                or_groups: owned_head.or_groups,
                suppression,
            }),
        }
    }
    Ok(clauses)
}
