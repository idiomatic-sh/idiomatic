//! Pure `TryFrom` parsers for flow path queries, clause projections, and suppressions.
use crate::pattern::constants::{self as words, Terminal};
use crate::pattern::schema::{
    BuiltExtent, BuiltInlineComments, BuiltOccurrenceTest, BuiltUnaryExtent, BuiltWitnessSelection,
    ConsumedEnd, ConsumedMark, ParsedCommentSpec, Punctuation, TrimmedSpace,
};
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

/// Proof that one expected reserved word was consumed at the cursor.
struct ConsumedKeyword;

impl<T> TryFrom<(&mut QueryCursor<'_>, &T, Terminal)> for ConsumedKeyword
where
    T: for<'i> QueryTokensServicePort<'i, QueryCursor<'i>, GrammarFault>,
{
    type Error = ByteOffset;

    fn try_from(
        (cursor, tokens, expected): (&mut QueryCursor<'_>, &T, Terminal),
    ) -> Result<Self, Self::Error> {
        drop(TrimmedSpace::from(&mut *cursor));
        let mut probe = *cursor;
        let Ok(word) = tokens.word(&mut probe) else {
            return Err(cursor.position);
        };
        if word.0 != expected.0 {
            return Err(cursor.position);
        }
        *cursor = probe;
        Ok(Self)
    }
}

/// One identifier or quoted string consumed at the cursor.
struct ConsumedName(WordText);

impl<T> TryFrom<(&mut QueryCursor<'_>, &T)> for ConsumedName
where
    T: for<'i> QueryTokensServicePort<'i, QueryCursor<'i>, GrammarFault>,
{
    type Error = ByteOffset;

    fn try_from((cursor, tokens): (&mut QueryCursor<'_>, &T)) -> Result<Self, Self::Error> {
        drop(TrimmedSpace::from(&mut *cursor));
        match tokens.name_or_string(cursor) {
            Ok(word) => Ok(Self(WordText(word.0.into()))),
            Err(..) => Err(cursor.position),
        }
    }
}

/// One signed integer consumed at the cursor.
struct ConsumedNumber(Integer);

impl<T> TryFrom<(&mut QueryCursor<'_>, &T)> for ConsumedNumber
where
    T: for<'i> QueryTokensServicePort<'i, QueryCursor<'i>, GrammarFault>,
{
    type Error = ByteOffset;

    fn try_from((cursor, tokens): (&mut QueryCursor<'_>, &T)) -> Result<Self, Self::Error> {
        drop(TrimmedSpace::from(&mut *cursor));
        match tokens.number(cursor) {
            Ok(value) => Ok(Self(value)),
            Err(..) => Err(cursor.position),
        }
    }
}

/// One `/`-delimited instruction selector with optional `[op]` guards and `#k` witness index.
struct ParsedInstructionSelector(InstructionSelector);

impl<T> TryFrom<(&mut QueryCursor<'_>, &T)> for ParsedInstructionSelector
where
    T: for<'i> QueryTokensServicePort<'i, QueryCursor<'i>, GrammarFault>,
{
    type Error = ByteOffset;

    fn try_from((cursor, tokens): (&mut QueryCursor<'_>, &T)) -> Result<Self, Self::Error> {
        let mut kinds = Vec::new();
        let mut operators = BTreeMap::new();
        loop {
            kinds.push(ConsumedName::try_from((&mut *cursor, tokens))?.0);
            if ConsumedMark::try_from((&mut *cursor, Punctuation('['))).is_ok() {
                let ConsumedName(op) = ConsumedName::try_from((&mut *cursor, tokens))?;
                drop(operators.insert((kinds.len() - 1).into(), op));
                let ConsumedMark = ConsumedMark::try_from((&mut *cursor, Punctuation(']')))?;
            }
            if ConsumedMark::try_from((&mut *cursor, Punctuation('/'))).is_err() {
                break;
            }
        }
        let selection = if ConsumedMark::try_from((&mut *cursor, Punctuation('#'))).is_ok() {
            let ConsumedNumber(num) = ConsumedNumber::try_from((&mut *cursor, tokens))?;
            BuiltWitnessSelection::try_from((num, cursor.position))?.0
        } else {
            WitnessSelection::All
        };
        Ok(Self(InstructionSelector {
            kinds,
            operators,
            selection,
        }))
    }
}

/// Parsed `flow_path` reachability predicate.
pub(in crate::pattern) struct ParsedPath(pub(in crate::pattern) PathQuery);

impl<T> TryFrom<(&mut QueryCursor<'_>, &T)> for ParsedPath
where
    T: for<'i> QueryTokensServicePort<'i, QueryCursor<'i>, GrammarFault>,
{
    type Error = ByteOffset;

    fn try_from((cursor, tokens): (&mut QueryCursor<'_>, &T)) -> Result<Self, Self::Error> {
        let ConsumedName(mode) = ConsumedName::try_from((&mut *cursor, tokens))?;
        let ConsumedMark = ConsumedMark::try_from((&mut *cursor, Punctuation('(')))?;
        let predicate = if mode.as_ref() == words::VOID.0 {
            PathQuery::Void
        } else if mode.as_ref() == words::BEFORE.0 {
            let mut targets = vec![ConsumedName::try_from((&mut *cursor, tokens))?.0];
            while ConsumedMark::try_from((&mut *cursor, Punctuation('|'))).is_ok() {
                targets.push(ConsumedName::try_from((&mut *cursor, tokens))?.0);
            }
            let ConsumedMark = ConsumedMark::try_from((&mut *cursor, Punctuation(',')))?;
            let ConsumedName(parent) = ConsumedName::try_from((&mut *cursor, tokens))?;
            let ConsumedMark = ConsumedMark::try_from((&mut *cursor, Punctuation('/')))?;
            let ConsumedName(child) = ConsumedName::try_from((&mut *cursor, tokens))?;
            PathQuery::Before(targets, parent, child)
        } else {
            let BuiltOccurrenceTest(test) =
                BuiltOccurrenceTest::try_from((mode.as_ref(), cursor.position))?;
            let mut selectors = Vec::new();
            loop {
                selectors.push(ParsedInstructionSelector::try_from((&mut *cursor, tokens))?.0);
                if ConsumedMark::try_from((&mut *cursor, Punctuation(','))).is_err() {
                    break;
                }
            }
            PathQuery::Count(test, selectors)
        };
        let ConsumedMark = ConsumedMark::try_from((&mut *cursor, Punctuation(')')))?;
        Ok(Self(predicate))
    }
}

/// Parsed projection binding and extent (`x`, `first(x)`, `span(x, y).span`).
pub(in crate::pattern) struct ParsedProjection {
    /// Emitted primary binding name.
    pub(in crate::pattern) emit: WordText,
    /// Relative range extent.
    pub(in crate::pattern) extent: WrittenExtent,
}

impl<T> TryFrom<(&mut QueryCursor<'_>, &T)> for ParsedProjection
where
    T: for<'i> QueryTokensServicePort<'i, QueryCursor<'i>, GrammarFault>,
{
    type Error = ByteOffset;

    fn try_from((cursor, tokens): (&mut QueryCursor<'_>, &T)) -> Result<Self, Self::Error> {
        let ConsumedName(mut emit) = ConsumedName::try_from((&mut *cursor, tokens))?;
        let extent = if ConsumedMark::try_from((&mut *cursor, Punctuation('('))).is_ok() {
            let ConsumedName(first) = ConsumedName::try_from((&mut *cursor, tokens))?;
            let mode = std::mem::replace(&mut emit, first);
            if ConsumedMark::try_from((&mut *cursor, Punctuation(')'))).is_ok() {
                BuiltUnaryExtent::try_from((mode.as_ref(), cursor.position))?.0
            } else {
                let ConsumedMark = ConsumedMark::try_from((&mut *cursor, Punctuation(',')))?;
                let ConsumedName(end) = ConsumedName::try_from((&mut *cursor, tokens))?;
                let ConsumedMark = ConsumedMark::try_from((&mut *cursor, Punctuation(')')))?;
                BuiltExtent::try_from((mode.as_ref(), end, cursor.position))?.0
            }
        } else {
            WrittenExtent::Single
        };
        if ConsumedMark::try_from((&mut *cursor, Punctuation('.'))).is_ok() {
            let ConsumedKeyword = ConsumedKeyword::try_from((&mut *cursor, tokens, words::SPAN))?;
        }
        Ok(Self { emit, extent })
    }
}

/// Parsed `comments(...) [from "..."]` specification.
struct ConsumedCommentSpec(ParsedCommentSpec);

impl<T> TryFrom<(&mut QueryCursor<'_>, &T, &PatternLibrary, WordText)> for ConsumedCommentSpec
where
    T: for<'i> QueryTokensServicePort<'i, QueryCursor<'i>, GrammarFault>,
{
    type Error = ByteOffset;

    fn try_from(
        (cursor, tokens, library, first_arg): (&mut QueryCursor<'_>, &T, &PatternLibrary, WordText),
    ) -> Result<Self, Self::Error> {
        let mut args = vec![first_arg];
        while ConsumedMark::try_from((&mut *cursor, Punctuation(','))).is_ok() {
            args.push(ConsumedName::try_from((&mut *cursor, tokens))?.0);
        }
        let ConsumedMark = ConsumedMark::try_from((&mut *cursor, Punctuation(')')))?;
        if ConsumedKeyword::try_from((&mut *cursor, tokens, words::FROM)).is_ok() {
            let ConsumedName(module) = ConsumedName::try_from((&mut *cursor, tokens))?;
            let source = library.0.get(&module).ok_or(cursor.position)?;
            let mut body = QueryCursor::from(source.as_ref());
            let ConsumedKeyword =
                ConsumedKeyword::try_from((&mut body, tokens, Terminal(words::COMMENTS)))?;
            let ConsumedMark = ConsumedMark::try_from((&mut body, Punctuation('(')))?;
            let ConsumedName(directive) = ConsumedName::try_from((&mut body, tokens))?;
            let ConsumedMark = ConsumedMark::try_from((&mut body, Punctuation(',')))?;
            let ConsumedName(entry) = ConsumedName::try_from((&mut body, tokens))?;
            let ConsumedMark = ConsumedMark::try_from((&mut body, Punctuation(')')))?;
            let ConsumedMark = ConsumedMark::try_from((&mut body, Punctuation(';')))?;
            let Ok(ConsumedEnd) = ConsumedEnd::try_from(&mut body) else {
                return Err(cursor.position);
            };
            return Ok(Self(ParsedCommentSpec {
                rules: args.into_boxed_slice(),
                directive,
                entry,
            }));
        }
        Ok(Self(
            BuiltInlineComments::try_from((args, cursor.position))?.0,
        ))
    }
}

/// Parsed trailing `suppress ...` or `audit comments(...)` clause policy.
pub(in crate::pattern) struct ParsedSuppression(pub(in crate::pattern) WrittenSuppression);

impl<T> TryFrom<(&mut QueryCursor<'_>, &T, &PatternLibrary)> for ParsedSuppression
where
    T: for<'i> QueryTokensServicePort<'i, QueryCursor<'i>, GrammarFault>,
{
    type Error = ByteOffset;

    fn try_from(
        (cursor, tokens, library): (&mut QueryCursor<'_>, &T, &PatternLibrary),
    ) -> Result<Self, Self::Error> {
        if ConsumedKeyword::try_from((&mut *cursor, tokens, words::AUDIT)).is_ok() {
            let ConsumedName(kind) = ConsumedName::try_from((&mut *cursor, tokens))?;
            if kind.as_ref() != words::COMMENTS {
                return Err(cursor.position);
            }
            let ConsumedMark = ConsumedMark::try_from((&mut *cursor, Punctuation('(')))?;
            let ConsumedName(first) = ConsumedName::try_from((&mut *cursor, tokens))?;
            let ConsumedCommentSpec(ParsedCommentSpec {
                rules,
                directive,
                entry,
            }) = ConsumedCommentSpec::try_from((&mut *cursor, tokens, library, first))?;
            return Ok(Self(WrittenSuppression::AuditComments {
                rules,
                directive,
                entry,
            }));
        }
        if ConsumedKeyword::try_from((&mut *cursor, tokens, words::SUPPRESS)).is_err() {
            return Ok(Self(WrittenSuppression::Unconditional));
        }
        let ConsumedName(name) = ConsumedName::try_from((&mut *cursor, tokens))?;
        let ConsumedMark = ConsumedMark::try_from((&mut *cursor, Punctuation('(')))?;
        let ConsumedName(argument) = ConsumedName::try_from((&mut *cursor, tokens))?;
        if name.as_ref() == words::COMMENTS {
            let ConsumedCommentSpec(ParsedCommentSpec {
                rules,
                directive,
                entry,
            }) = ConsumedCommentSpec::try_from((&mut *cursor, tokens, library, argument))?;
            return Ok(Self(WrittenSuppression::Comments {
                rules,
                directive,
                entry,
            }));
        }
        let owner = if ConsumedMark::try_from((&mut *cursor, Punctuation(','))).is_ok() {
            CaptureName::Named(ConsumedName::try_from((&mut *cursor, tokens))?.0)
        } else {
            CaptureName::Anonymous
        };
        let ConsumedMark = ConsumedMark::try_from((&mut *cursor, Punctuation(')')))?;
        Ok(Self(WrittenSuppression::Call(SuppressionCall {
            name,
            argument,
            owner,
        })))
    }
}

/// Parsed bracketed string-literal list (`["a", "b"]`).
pub(in crate::pattern) struct ParsedWordList(pub(in crate::pattern) Vec<WordText>);

impl<T> TryFrom<(&mut QueryCursor<'_>, &T)> for ParsedWordList
where
    T: for<'i> QueryTokensServicePort<'i, QueryCursor<'i>, GrammarFault>,
{
    type Error = ByteOffset;

    fn try_from((cursor, tokens): (&mut QueryCursor<'_>, &T)) -> Result<Self, Self::Error> {
        let ConsumedMark = ConsumedMark::try_from((&mut *cursor, Punctuation('[')))?;
        let mut items = vec![ConsumedName::try_from((&mut *cursor, tokens))?.0];
        while ConsumedMark::try_from((&mut *cursor, Punctuation(','))).is_ok() {
            if ConsumedMark::try_from((&mut *cursor, Punctuation(']'))).is_ok() {
                return Ok(Self(items));
            }
            items.push(ConsumedName::try_from((&mut *cursor, tokens))?.0);
        }
        let ConsumedMark = ConsumedMark::try_from((&mut *cursor, Punctuation(']')))?;
        Ok(Self(items))
    }
}

/// One parenthesized string tuple row (`("a", "b", ...)`) with arity >= 2.
struct ParsedTupleRow(Vec<WordText>);

impl<T> TryFrom<(&mut QueryCursor<'_>, &T)> for ParsedTupleRow
where
    T: for<'i> QueryTokensServicePort<'i, QueryCursor<'i>, GrammarFault>,
{
    type Error = ByteOffset;

    fn try_from((cursor, tokens): (&mut QueryCursor<'_>, &T)) -> Result<Self, Self::Error> {
        let ConsumedMark = ConsumedMark::try_from((&mut *cursor, Punctuation('(')))?;
        let first = ConsumedName::try_from((&mut *cursor, tokens))?.0;
        let ConsumedMark = ConsumedMark::try_from((&mut *cursor, Punctuation(',')))?;
        let second = ConsumedName::try_from((&mut *cursor, tokens))?.0;
        let mut items = vec![first, second];
        while ConsumedMark::try_from((&mut *cursor, Punctuation(','))).is_ok() {
            if ConsumedMark::try_from((&mut *cursor, Punctuation(')'))).is_ok() {
                return Ok(Self(items));
            }
            items.push(ConsumedName::try_from((&mut *cursor, tokens))?.0);
        }
        let ConsumedMark = ConsumedMark::try_from((&mut *cursor, Punctuation(')')))?;
        Ok(Self(items))
    }
}

/// Parsed `const` body: a 1D string list `["a", "b"]`, fixed-arity tuple table `[("a", "b")]`, or `$param`.
pub(in crate::pattern) struct ParsedConstValue(pub(in crate::pattern) ConstValue);

impl<T> TryFrom<(&mut QueryCursor<'_>, &T)> for ParsedConstValue
where
    T: for<'i> QueryTokensServicePort<'i, QueryCursor<'i>, GrammarFault>,
{
    type Error = ByteOffset;

    fn try_from((cursor, tokens): (&mut QueryCursor<'_>, &T)) -> Result<Self, Self::Error> {
        if ConsumedMark::try_from((&mut *cursor, Punctuation('$'))).is_ok() {
            let Ok(word) = tokens.word(cursor) else {
                return Err(cursor.position);
            };
            return Ok(Self(ConstValue::Param(WordText(word.0.into()))));
        }
        let ConsumedMark = ConsumedMark::try_from((&mut *cursor, Punctuation('[')))?;
        let rest = <&str>::from(TrimmedSpace::from(&mut *cursor).0);
        if rest.starts_with('(') {
            let first = ParsedTupleRow::try_from((&mut *cursor, tokens))?.0;
            let arity = first.len();
            let mut rows = vec![first];
            while ConsumedMark::try_from((&mut *cursor, Punctuation(','))).is_ok() {
                if ConsumedMark::try_from((&mut *cursor, Punctuation(']'))).is_ok() {
                    return Ok(Self(ConstValue::Tuples(rows)));
                }
                let row_pos = cursor.position;
                let row = ParsedTupleRow::try_from((&mut *cursor, tokens))?.0;
                if row.len() != arity {
                    return Err(row_pos);
                }
                rows.push(row);
            }
            let ConsumedMark = ConsumedMark::try_from((&mut *cursor, Punctuation(']')))?;
            return Ok(Self(ConstValue::Tuples(rows)));
        }
        let mut items = vec![ConsumedName::try_from((&mut *cursor, tokens))?.0];
        while ConsumedMark::try_from((&mut *cursor, Punctuation(','))).is_ok() {
            if ConsumedMark::try_from((&mut *cursor, Punctuation(']'))).is_ok() {
                return Ok(Self(ConstValue::Words(items)));
            }
            items.push(ConsumedName::try_from((&mut *cursor, tokens))?.0);
        }
        let ConsumedMark = ConsumedMark::try_from((&mut *cursor, Punctuation(']')))?;
        Ok(Self(ConstValue::Words(items)))
    }
}

/// Whether the LHS of `in` / `not in` is a scalar or a tuple expression.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(in crate::pattern) enum SetOperandKind {
    /// Scalar LHS (`x.text in @SET`).
    Scalar,
    /// Tuple LHS (`(a, b) in @TABLE`).
    Tuple,
}

/// Parsed bracketed signed integer literal list (`[1, 2, -3]`).
struct ParsedNumberList(Vec<Integer>);

impl<T> TryFrom<(&mut QueryCursor<'_>, &T)> for ParsedNumberList
where
    T: for<'i> QueryTokensServicePort<'i, QueryCursor<'i>, GrammarFault>,
{
    type Error = ByteOffset;

    fn try_from((cursor, tokens): (&mut QueryCursor<'_>, &T)) -> Result<Self, Self::Error> {
        let ConsumedMark = ConsumedMark::try_from((&mut *cursor, Punctuation('[')))?;
        let mut items = vec![ConsumedNumber::try_from((&mut *cursor, tokens))?.0];
        while ConsumedMark::try_from((&mut *cursor, Punctuation(','))).is_ok() {
            if ConsumedMark::try_from((&mut *cursor, Punctuation(']'))).is_ok() {
                return Ok(Self(items));
            }
            items.push(ConsumedNumber::try_from((&mut *cursor, tokens))?.0);
        }
        let ConsumedMark = ConsumedMark::try_from((&mut *cursor, Punctuation(']')))?;
        Ok(Self(items))
    }
}

/// Parsed RHS of `in` / `not in` (`["a", "b"]`, `[1, 2]`, `[("a", "b")]`, `@CONST`, or `$param`).
pub(in crate::pattern) struct ParsedSetOperand(pub(in crate::pattern) WrittenValue);

impl<T> TryFrom<(&mut QueryCursor<'_>, &T, SetOperandKind)> for ParsedSetOperand
where
    T: for<'i> QueryTokensServicePort<'i, QueryCursor<'i>, GrammarFault>,
{
    type Error = ByteOffset;

    fn try_from(
        (cursor, tokens, kind): (&mut QueryCursor<'_>, &T, SetOperandKind),
    ) -> Result<Self, Self::Error> {
        if ConsumedMark::try_from((&mut *cursor, Punctuation('$'))).is_ok() {
            let Ok(word) = tokens.word(cursor) else {
                return Err(cursor.position);
            };
            return Ok(Self(WrittenValue::Param(WordText(word.0.into()))));
        }
        if ConsumedMark::try_from((&mut *cursor, Punctuation('@'))).is_ok() {
            let name = ConsumedName::try_from((&mut *cursor, tokens))?.0;
            return Ok(Self(match kind {
                SetOperandKind::Scalar => WrittenValue::ByteSet(WordSet::Const(name)),
                SetOperandKind::Tuple => WrittenValue::TupleSet(TupleWordSet::Const(name)),
            }));
        }
        let mut num_probe = *cursor;
        if kind == SetOperandKind::Scalar
            && let Ok(ParsedNumberList(nums)) = ParsedNumberList::try_from((&mut num_probe, tokens))
        {
            *cursor = num_probe;
            return Ok(Self(WrittenValue::NumberSet(NumberSet::Literal(nums))));
        }
        match ParsedConstValue::try_from((&mut *cursor, tokens))?.0 {
            ConstValue::Words(items) => Ok(Self(WrittenValue::ByteSet(WordSet::Literal(items)))),
            ConstValue::Tuples(rows) => {
                Ok(Self(WrittenValue::TupleSet(TupleWordSet::Literal(rows))))
            }
            ConstValue::Param(name) => Ok(Self(WrittenValue::Param(name))),
        }
    }
}

/// Parsed inline string set (`["a", "b"]`), `const` alias (`@NAME`), or `param` (`$name`).
pub(in crate::pattern) struct ParsedWordSet(pub(in crate::pattern) WordSet);

impl<T> TryFrom<(&mut QueryCursor<'_>, &T)> for ParsedWordSet
where
    T: for<'i> QueryTokensServicePort<'i, QueryCursor<'i>, GrammarFault>,
{
    type Error = ByteOffset;

    fn try_from((cursor, tokens): (&mut QueryCursor<'_>, &T)) -> Result<Self, Self::Error> {
        if ConsumedMark::try_from((&mut *cursor, Punctuation('$'))).is_ok() {
            let Ok(word) = tokens.word(cursor) else {
                return Err(cursor.position);
            };
            Ok(Self(WordSet::Param(WordText(word.0.into()))))
        } else if ConsumedMark::try_from((&mut *cursor, Punctuation('@'))).is_ok() {
            Ok(Self(WordSet::Const(
                ConsumedName::try_from((&mut *cursor, tokens))?.0,
            )))
        } else {
            Ok(Self(WordSet::Literal(
                ParsedWordList::try_from((&mut *cursor, tokens))?.0,
            )))
        }
    }
}
