//! Parsers for flow path queries, clause projections, suppressions, and constant sets.

use super::super::types::{ParseStream, ParsedProjection, SetOperandKind};
use super::builders;
use crate::pattern::constants::{self as words, Terminal};
use crate::pattern::schema::{ParsedCommentSpec, Punctuation};
use crate::pattern::types::{
    CaptureName, ConstValue, InstructionSelector, NumberSet, PathQuery, PatternLibrary,
    SuppressionCall, TupleWordSet, WitnessSelection, WordSet, WrittenExtent, WrittenSuppression,
    WrittenValue,
};
use crate::query_tokens::interface::QueryTokensServicePort;
use crate::query_tokens::schema::QueryCursor;
use crate::query_tokens::types::{ByteOffset, GrammarFault, WordText};
use ryo_relations::cells::types::Integer;
use std::collections::BTreeMap;

impl<T> ParseStream<'_, '_, T>
where
    T: for<'s> QueryTokensServicePort<'s, QueryCursor<'s>, GrammarFault>,
{
    /// Parse a `flow_path` reachability predicate.
    pub(super) fn parse_path(&mut self) -> Result<PathQuery, ByteOffset> {
        let mode = self.consume_name()?;
        self.consume_mark(Punctuation('('))?;
        let predicate = if mode.as_ref() == words::VOID.0 {
            PathQuery::Void
        } else if mode.as_ref() == words::BEFORE.0 {
            let mut targets = vec![self.consume_name()?];
            while self.consume_mark(Punctuation('|')).is_ok() {
                targets.push(self.consume_name()?);
            }
            self.consume_mark(Punctuation(','))?;
            let parent = self.consume_name()?;
            self.consume_mark(Punctuation('/'))?;
            let child = self.consume_name()?;
            PathQuery::Before(targets, parent, child)
        } else {
            let test = builders::build_occurrence_test(&mode, self.offset())?;
            let selectors = self.parse_instruction_selectors()?;
            PathQuery::Count(test, selectors)
        };
        self.consume_mark(Punctuation(')'))?;
        Ok(predicate)
    }

    /// Parse comma-separated instruction path selectors inside a `flow_path` count query.
    fn parse_instruction_selectors(&mut self) -> Result<Vec<InstructionSelector>, ByteOffset> {
        let mut selectors = Vec::with_capacity(2);
        let mut kinds = Vec::with_capacity(4);
        let mut operators = BTreeMap::new();
        loop {
            kinds.push(self.consume_name()?);
            if self.consume_mark(Punctuation('[')).is_ok() {
                let op = self.consume_name()?;
                drop(operators.insert((kinds.len() - 1).into(), op));
                self.consume_mark(Punctuation(']'))?;
            }
            if self.consume_mark(Punctuation('/')).is_ok() {
                continue;
            }
            let selection = if self.consume_mark(Punctuation('#')).is_ok() {
                let num = self.consume_number()?;
                builders::build_witness_selection(num, self.offset())?
            } else {
                WitnessSelection::All
            };
            selectors.push(InstructionSelector {
                kinds: std::mem::take(&mut kinds),
                operators: std::mem::take(&mut operators),
                selection,
            });
            if self.consume_mark(Punctuation(',')).is_err() {
                break;
            }
        }
        Ok(selectors)
    }

    /// Parse a clause projection binding and extent (`x`, `first(x)`, `span(x, y).span`).
    pub(super) fn parse_projection(&mut self) -> Result<ParsedProjection, ByteOffset> {
        let mut emit = self.consume_name()?;
        let extent = if self.consume_mark(Punctuation('(')).is_ok() {
            let first = self.consume_name()?;
            let mode = std::mem::replace(&mut emit, first);
            if self.consume_mark(Punctuation(')')).is_ok() {
                builders::build_unary_extent(&mode, self.offset())?
            } else {
                self.consume_mark(Punctuation(','))?;
                let end = self.consume_name()?;
                self.consume_mark(Punctuation(')'))?;
                builders::build_extent(&mode, end, self.offset())?
            }
        } else {
            WrittenExtent::Single
        };
        if self.consume_mark(Punctuation('.')).is_ok() {
            self.consume_keyword(words::SPAN)?;
        }
        Ok(ParsedProjection { emit, extent })
    }

    /// Parse a `comments(...) [from "..."]` specification after its first argument.
    fn parse_comment_spec(
        &mut self,
        library: &PatternLibrary,
        first_arg: WordText,
    ) -> Result<ParsedCommentSpec, ByteOffset> {
        let mut args = vec![first_arg];
        while self.consume_mark(Punctuation(',')).is_ok() {
            args.push(self.consume_name()?);
        }
        self.consume_mark(Punctuation(')'))?;
        if self.consume_keyword(words::FROM).is_ok() {
            let module = self.consume_name()?;
            let source = library.0.get(&module).ok_or(self.offset())?;
            let mut body = ParseStream {
                cursor: QueryCursor::from(source.as_ref()),
                tokens: self.tokens,
            };
            body.consume_keyword(Terminal(words::COMMENTS))?;
            body.consume_mark(Punctuation('('))?;
            let directive = body.consume_name()?;
            body.consume_mark(Punctuation(','))?;
            let entry = body.consume_name()?;
            body.consume_mark(Punctuation(')'))?;
            body.consume_mark(Punctuation(';'))?;
            if body.consume_end().is_err() {
                return Err(self.offset());
            }
            return Ok(ParsedCommentSpec {
                rules: args.into_boxed_slice(),
                directive,
                entry,
            });
        }
        builders::build_inline_comments(args, self.offset())
    }

    /// Parse a trailing `suppress ...` or `audit comments(...)` clause policy.
    pub(super) fn parse_suppression(
        &mut self,
        library: &PatternLibrary,
    ) -> Result<WrittenSuppression, ByteOffset> {
        if self.consume_keyword(words::AUDIT).is_ok() {
            let kind = self.consume_name()?;
            if kind.as_ref() != words::COMMENTS {
                return Err(self.offset());
            }
            self.consume_mark(Punctuation('('))?;
            let first = self.consume_name()?;
            let ParsedCommentSpec {
                rules,
                directive,
                entry,
            } = self.parse_comment_spec(library, first)?;
            return Ok(WrittenSuppression::AuditComments {
                rules,
                directive,
                entry,
            });
        }
        if self.consume_keyword(words::SUPPRESS).is_err() {
            return Ok(WrittenSuppression::Unconditional);
        }
        let name = self.consume_name()?;
        self.consume_mark(Punctuation('('))?;
        let argument = self.consume_name()?;
        if name.as_ref() == words::COMMENTS {
            let ParsedCommentSpec {
                rules,
                directive,
                entry,
            } = self.parse_comment_spec(library, argument)?;
            return Ok(WrittenSuppression::Comments {
                rules,
                directive,
                entry,
            });
        }
        let owner = if self.consume_mark(Punctuation(',')).is_ok() {
            CaptureName::Named(self.consume_name()?)
        } else {
            CaptureName::Anonymous
        };
        self.consume_mark(Punctuation(')'))?;
        Ok(WrittenSuppression::Call(SuppressionCall {
            name,
            argument,
            owner,
        }))
    }

    /// Parse a bracketed string-literal list (`["a", "b"]`).
    pub(super) fn parse_word_list(&mut self) -> Result<Vec<WordText>, ByteOffset> {
        self.consume_mark(Punctuation('['))?;
        let mut items = vec![self.consume_name()?];
        while self.consume_mark(Punctuation(',')).is_ok() {
            if self.consume_mark(Punctuation(']')).is_ok() {
                return Ok(items);
            }
            items.push(self.consume_name()?);
        }
        self.consume_mark(Punctuation(']'))?;
        Ok(items)
    }

    /// Parse a `const` body: 1D string list `["a", "b"]`, tuple table `[("a", "b")]`, or `$param`.
    pub(super) fn parse_const_value(&mut self) -> Result<ConstValue, ByteOffset> {
        if self.consume_mark(Punctuation('$')).is_ok() {
            let Ok(word) = self.tokens.word(&mut self.cursor) else {
                return Err(self.offset());
            };
            return Ok(ConstValue::Param(WordText(word.0.into())));
        }
        self.consume_mark(Punctuation('['))?;
        let rest = <&str>::from(self.trim_space());
        if rest.starts_with('(') {
            return self.parse_tuple_rows().map(ConstValue::Tuples);
        }
        let mut items = vec![self.consume_name()?];
        while self.consume_mark(Punctuation(',')).is_ok() {
            if self.consume_mark(Punctuation(']')).is_ok() {
                return Ok(ConstValue::Words(items));
            }
            items.push(self.consume_name()?);
        }
        self.consume_mark(Punctuation(']'))?;
        Ok(ConstValue::Words(items))
    }

    /// Parse fixed-arity tuple rows after the opening `[` of a tuple table.
    fn parse_tuple_rows(&mut self) -> Result<Vec<Vec<WordText>>, ByteOffset> {
        let mut rows = Vec::with_capacity(4);
        let mut current = Vec::with_capacity(2);
        let mut expected_arity = 0_usize;
        let mut row_start = self.offset();
        loop {
            if current.is_empty() {
                row_start = self.offset();
                self.consume_mark(Punctuation('('))?;
                current.push(self.consume_name()?);
                self.consume_mark(Punctuation(','))?;
                current.push(self.consume_name()?);
            }
            if self.consume_mark(Punctuation(',')).is_ok() {
                if self.consume_mark(Punctuation(')')).is_err() {
                    current.push(self.consume_name()?);
                    continue;
                }
            } else {
                self.consume_mark(Punctuation(')'))?;
            }
            let row = std::mem::take(&mut current);
            if expected_arity == 0 {
                expected_arity = row.len();
            } else if row.len() != expected_arity {
                return Err(row_start);
            } else {
                // Row matches established tuple arity.
            }
            rows.push(row);
            if self.consume_mark(Punctuation(',')).is_err() {
                self.consume_mark(Punctuation(']'))?;
                return Ok(rows);
            }
            if self.consume_mark(Punctuation(']')).is_ok() {
                return Ok(rows);
            }
        }
    }

    /// Parse a bracketed signed integer literal list (`[1, 2, -3]`).
    fn parse_number_list(&mut self) -> Result<Vec<Integer>, ByteOffset> {
        self.consume_mark(Punctuation('['))?;
        let mut items = vec![self.consume_number()?];
        while self.consume_mark(Punctuation(',')).is_ok() {
            if self.consume_mark(Punctuation(']')).is_ok() {
                return Ok(items);
            }
            items.push(self.consume_number()?);
        }
        self.consume_mark(Punctuation(']'))?;
        Ok(items)
    }

    /// Parse the RHS of `in` / `not in` (`["a", "b"]`, `[1, 2]`, `[("a", "b")]`, `@CONST`, or `$param`).
    pub(super) fn parse_set_operand(
        &mut self,
        kind: SetOperandKind,
    ) -> Result<WrittenValue, ByteOffset> {
        if self.consume_mark(Punctuation('$')).is_ok() {
            let Ok(word) = self.tokens.word(&mut self.cursor) else {
                return Err(self.offset());
            };
            return Ok(WrittenValue::Param(WordText(word.0.into())));
        }
        if self.consume_mark(Punctuation('@')).is_ok() {
            let name = self.consume_name()?;
            return Ok(match kind {
                SetOperandKind::Scalar => WrittenValue::ByteSet(WordSet::Const(name)),
                SetOperandKind::Tuple => WrittenValue::TupleSet(TupleWordSet::Const(name)),
            });
        }
        let saved = self.cursor;
        if kind == SetOperandKind::Scalar
            && let Ok(nums) = self.parse_number_list()
        {
            return Ok(WrittenValue::NumberSet(NumberSet::Literal(nums)));
        }
        self.cursor = saved;
        match self.parse_const_value()? {
            ConstValue::Words(items) => Ok(WrittenValue::ByteSet(WordSet::Literal(items))),
            ConstValue::Tuples(rows) => Ok(WrittenValue::TupleSet(TupleWordSet::Literal(rows))),
            ConstValue::Param(name) => Ok(WrittenValue::Param(name)),
        }
    }

    /// Parse an inline string set (`["a", "b"]`), `const` alias (`@NAME`), or `param` (`$name`).
    pub(super) fn parse_word_set(&mut self) -> Result<WordSet, ByteOffset> {
        if self.consume_mark(Punctuation('$')).is_ok() {
            let Ok(word) = self.tokens.word(&mut self.cursor) else {
                return Err(self.offset());
            };
            Ok(WordSet::Param(WordText(word.0.into())))
        } else if self.consume_mark(Punctuation('@')).is_ok() {
            Ok(WordSet::Const(self.consume_name()?))
        } else {
            Ok(WordSet::Literal(self.parse_word_list()?))
        }
    }
}
