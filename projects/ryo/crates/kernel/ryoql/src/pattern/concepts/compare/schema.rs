//! Pure `TryFrom` parsers for `param` declarations, Stage-1 `extract`, and Stage-2 `compare` clauses.
use crate::pattern::concepts::expressions::schema::{ParsedComparison, ParsedValue};
use crate::pattern::constants::{self as words, Terminal};
use crate::pattern::schema::{ConsumedMark, ConsumedOperator, Punctuation, TrimmedSpace};
use crate::pattern::types::{
    ParamDefinition, ParamType, WrittenCompareBinding, WrittenCompareClause,
    WrittenCompareEmitField, WrittenComparePredicate, WrittenDistinctSpec, WrittenEmitColumn,
    WrittenExtractColumn, WrittenOptionalPredicate,
};
use crate::query_tokens::interface::QueryTokensServicePort;
use crate::query_tokens::schema::QueryCursor;
use crate::query_tokens::types::{ByteOffset, GrammarFault, WordText};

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

/// One bare identifier or double-quoted name consumed at the cursor.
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

/// One bare identifier consumed at the cursor.
struct ConsumedWord(WordText);

impl<T> TryFrom<(&mut QueryCursor<'_>, &T)> for ConsumedWord
where
    T: for<'i> QueryTokensServicePort<'i, QueryCursor<'i>, GrammarFault>,
{
    type Error = ByteOffset;

    fn try_from((cursor, tokens): (&mut QueryCursor<'_>, &T)) -> Result<Self, Self::Error> {
        drop(TrimmedSpace::from(&mut *cursor));
        match tokens.word(cursor) {
            Ok(word) => Ok(Self(WordText(word.0.into()))),
            Err(..) => Err(cursor.position),
        }
    }
}

/// Parsed `param <name>: <type>` declaration (before its trailing `;`).
pub(in crate::pattern) struct ParsedParamDecl(pub(in crate::pattern) ParamDefinition);

impl<T> TryFrom<(&mut QueryCursor<'_>, &T)> for ParsedParamDecl
where
    T: for<'i> QueryTokensServicePort<'i, QueryCursor<'i>, GrammarFault>,
{
    type Error = ByteOffset;

    fn try_from((cursor, tokens): (&mut QueryCursor<'_>, &T)) -> Result<Self, Self::Error> {
        let ConsumedWord(name) = ConsumedWord::try_from((&mut *cursor, tokens))?;
        let ConsumedMark = ConsumedMark::try_from((&mut *cursor, Punctuation(':')))?;
        let param_type = if ConsumedKeyword::try_from((&mut *cursor, tokens, words::TEXT)).is_ok() {
            ParamType::Text
        } else if ConsumedKeyword::try_from((&mut *cursor, tokens, words::NUMBER_TYPE)).is_ok() {
            ParamType::Number
        } else if ConsumedKeyword::try_from((&mut *cursor, tokens, words::LIST)).is_ok() {
            let ConsumedMark = ConsumedMark::try_from((&mut *cursor, Punctuation('<')))?;
            let elem_type = if ConsumedKeyword::try_from((&mut *cursor, tokens, words::TEXT))
                .is_ok()
            {
                ParamType::TextList
            } else if ConsumedKeyword::try_from((&mut *cursor, tokens, words::NUMBER_TYPE)).is_ok()
            {
                ParamType::NumberList
            } else {
                return Err(cursor.position);
            };
            let ConsumedMark = ConsumedMark::try_from((&mut *cursor, Punctuation('>')))?;
            elem_type
        } else {
            return Err(cursor.position);
        };
        Ok(Self(ParamDefinition { name, param_type }))
    }
}

/// Parsed `<relation> (col1 = expr1, col2 = expr2, ...)` payload of an `extract` clause.
pub(in crate::pattern) struct ParsedExtractBody {
    /// Target relation name.
    pub(in crate::pattern) relation: WordText,
    /// Ordered projected columns.
    pub(in crate::pattern) columns: Vec<WrittenExtractColumn>,
}

impl<T> TryFrom<(&mut QueryCursor<'_>, &T)> for ParsedExtractBody
where
    T: for<'i> QueryTokensServicePort<'i, QueryCursor<'i>, GrammarFault>,
{
    type Error = ByteOffset;

    fn try_from((cursor, tokens): (&mut QueryCursor<'_>, &T)) -> Result<Self, Self::Error> {
        let ConsumedName(relation) = ConsumedName::try_from((&mut *cursor, tokens))?;
        let ConsumedMark = ConsumedMark::try_from((&mut *cursor, Punctuation('(')))?;
        let mut columns = Vec::new();
        loop {
            let ConsumedName(col_name) = ConsumedName::try_from((&mut *cursor, tokens))?;
            let ConsumedMark = ConsumedMark::try_from((&mut *cursor, Punctuation('=')))?;
            let ParsedValue(col_value) = ParsedValue::try_from((&mut *cursor, tokens))?;
            columns.push(WrittenExtractColumn {
                name: col_name,
                value: col_value,
            });
            if ConsumedMark::try_from((&mut *cursor, Punctuation(','))).is_err() {
                break;
            }
            if <&str>::from(TrimmedSpace::from(&mut *cursor).0).starts_with(')') {
                break;
            }
        }
        let ConsumedMark = ConsumedMark::try_from((&mut *cursor, Punctuation(')')))?;
        Ok(Self { relation, columns })
    }
}

/// Parsed `<alias> in <relation>` binding.
struct ParsedCompareBinding(WrittenCompareBinding);

impl<T> TryFrom<(&mut QueryCursor<'_>, &T)> for ParsedCompareBinding
where
    T: for<'i> QueryTokensServicePort<'i, QueryCursor<'i>, GrammarFault>,
{
    type Error = ByteOffset;

    fn try_from((cursor, tokens): (&mut QueryCursor<'_>, &T)) -> Result<Self, Self::Error> {
        let ConsumedWord(alias) = ConsumedWord::try_from((&mut *cursor, tokens))?;
        let ConsumedKeyword = ConsumedKeyword::try_from((&mut *cursor, tokens, words::IN))?;
        let ConsumedName(relation) = ConsumedName::try_from((&mut *cursor, tokens))?;
        Ok(Self(WrittenCompareBinding { alias, relation }))
    }
}

/// Parsed optional `where <predicate>` inside `compare`, `not exists`, `exists`, or `count`.
struct ParsedOptionalWhere(WrittenOptionalPredicate);

impl<T> TryFrom<(&mut QueryCursor<'_>, &T)> for ParsedOptionalWhere
where
    T: for<'i> QueryTokensServicePort<'i, QueryCursor<'i>, GrammarFault>,
{
    type Error = ByteOffset;

    fn try_from((cursor, tokens): (&mut QueryCursor<'_>, &T)) -> Result<Self, Self::Error> {
        if ConsumedKeyword::try_from((&mut *cursor, tokens, words::WHERE)).is_ok() {
            let ParsedComparePredicate(pred) =
                ParsedComparePredicate::try_from((&mut *cursor, tokens))?;
            Ok(Self(WrittenOptionalPredicate::Predicate(Box::new(pred))))
        } else {
            Ok(Self(WrittenOptionalPredicate::Unconditional))
        }
    }
}

/// Parsed boolean predicate atom inside a Stage-2 `compare` `where` clause.
struct ParsedCompareAtom(WrittenComparePredicate);

impl<T> TryFrom<(&mut QueryCursor<'_>, &T)> for ParsedCompareAtom
where
    T: for<'i> QueryTokensServicePort<'i, QueryCursor<'i>, GrammarFault>,
{
    type Error = ByteOffset;

    fn try_from((cursor, tokens): (&mut QueryCursor<'_>, &T)) -> Result<Self, Self::Error> {
        let mut not_probe = *cursor;
        if ConsumedKeyword::try_from((&mut not_probe, tokens, words::NOT)).is_ok()
            && ConsumedKeyword::try_from((&mut not_probe, tokens, words::EXISTS)).is_ok()
        {
            *cursor = not_probe;
            let ConsumedMark = ConsumedMark::try_from((&mut *cursor, Punctuation('(')))?;
            let ParsedCompareBinding(binding) =
                ParsedCompareBinding::try_from((&mut *cursor, tokens))?;
            let ParsedOptionalWhere(predicate) =
                ParsedOptionalWhere::try_from((&mut *cursor, tokens))?;
            let ConsumedMark = ConsumedMark::try_from((&mut *cursor, Punctuation(')')))?;
            return Ok(Self(WrittenComparePredicate::NotExists {
                binding,
                predicate,
            }));
        }
        let mut exists_probe = *cursor;
        if ConsumedKeyword::try_from((&mut exists_probe, tokens, words::EXISTS)).is_ok()
            && ConsumedMark::try_from((&mut exists_probe, Punctuation('('))).is_ok()
        {
            *cursor = exists_probe;
            let ParsedCompareBinding(binding) =
                ParsedCompareBinding::try_from((&mut *cursor, tokens))?;
            let ParsedOptionalWhere(predicate) =
                ParsedOptionalWhere::try_from((&mut *cursor, tokens))?;
            let ConsumedMark = ConsumedMark::try_from((&mut *cursor, Punctuation(')')))?;
            return Ok(Self(WrittenComparePredicate::Exists { binding, predicate }));
        }
        let mut count_probe = *cursor;
        if ConsumedKeyword::try_from((&mut count_probe, tokens, words::COUNT)).is_ok()
            && ConsumedMark::try_from((&mut count_probe, Punctuation('('))).is_ok()
        {
            *cursor = count_probe;
            let ParsedCompareBinding(binding) =
                ParsedCompareBinding::try_from((&mut *cursor, tokens))?;
            let distinct =
                if ConsumedKeyword::try_from((&mut *cursor, tokens, words::DISTINCT)).is_ok() {
                    WrittenDistinctSpec::DistinctColumn(
                        ConsumedName::try_from((&mut *cursor, tokens))?.0,
                    )
                } else {
                    WrittenDistinctSpec::AllRows
                };
            let ParsedOptionalWhere(predicate) =
                ParsedOptionalWhere::try_from((&mut *cursor, tokens))?;
            let ConsumedMark = ConsumedMark::try_from((&mut *cursor, Punctuation(')')))?;
            let ConsumedOperator(operator) =
                ConsumedOperator::try_from((&mut *cursor, words::INLINE_OPS))?;
            let ParsedValue(rhs) = ParsedValue::try_from((&mut *cursor, tokens))?;
            return Ok(Self(WrittenComparePredicate::Count {
                binding,
                distinct,
                predicate,
                operator: operator.to_owned().into(),
                rhs,
            }));
        }
        let mut cyclic_probe = *cursor;
        if ConsumedKeyword::try_from((&mut cyclic_probe, tokens, words::CYCLIC)).is_ok()
            && ConsumedMark::try_from((&mut cyclic_probe, Punctuation('('))).is_ok()
        {
            *cursor = cyclic_probe;
            let ConsumedName(edge_relation) = ConsumedName::try_from((&mut *cursor, tokens))?;
            let ConsumedMark = ConsumedMark::try_from((&mut *cursor, Punctuation(',')))?;
            let ConsumedName(src_column) = ConsumedName::try_from((&mut *cursor, tokens))?;
            let ConsumedMark = ConsumedMark::try_from((&mut *cursor, Punctuation(',')))?;
            let ConsumedName(dst_column) = ConsumedName::try_from((&mut *cursor, tokens))?;
            let ConsumedMark = ConsumedMark::try_from((&mut *cursor, Punctuation(',')))?;
            let ParsedValue(from_expr) = ParsedValue::try_from((&mut *cursor, tokens))?;
            let ConsumedMark = ConsumedMark::try_from((&mut *cursor, Punctuation(',')))?;
            let ParsedValue(to_expr) = ParsedValue::try_from((&mut *cursor, tokens))?;
            let ConsumedMark = ConsumedMark::try_from((&mut *cursor, Punctuation(')')))?;
            return Ok(Self(WrittenComparePredicate::Cyclic {
                edge_relation,
                src_column,
                dst_column,
                from_expr,
                to_expr,
            }));
        }
        let mut paren_probe = *cursor;
        if ConsumedMark::try_from((&mut paren_probe, Punctuation('('))).is_ok()
            && let Ok(ParsedComparePredicate(inner)) =
                ParsedComparePredicate::try_from((&mut paren_probe, tokens))
            && ConsumedMark::try_from((&mut paren_probe, Punctuation(')'))).is_ok()
        {
            let rest = <&str>::from(TrimmedSpace::from(&mut paren_probe).0);
            let followed_by_boundary = rest.is_empty()
                || rest.starts_with([';', ')'])
                || ConsumedKeyword::try_from((&mut paren_probe.clone(), tokens, words::AND))
                    .is_ok()
                || ConsumedKeyword::try_from((&mut paren_probe.clone(), tokens, words::OR)).is_ok();
            if followed_by_boundary {
                *cursor = paren_probe;
                return Ok(Self(inner));
            }
        }
        let ParsedComparison(comp) = ParsedComparison::try_from((&mut *cursor, tokens))?;
        Ok(Self(WrittenComparePredicate::Compare(comp)))
    }
}

/// Parsed `and`-precedence boolean conjunction in a Stage-2 `compare` `where` clause.
struct ParsedCompareAnd(WrittenComparePredicate);

impl<T> TryFrom<(&mut QueryCursor<'_>, &T)> for ParsedCompareAnd
where
    T: for<'i> QueryTokensServicePort<'i, QueryCursor<'i>, GrammarFault>,
{
    type Error = ByteOffset;

    fn try_from((cursor, tokens): (&mut QueryCursor<'_>, &T)) -> Result<Self, Self::Error> {
        let mut acc = ParsedCompareAtom::try_from((&mut *cursor, tokens))?.0;
        while ConsumedKeyword::try_from((&mut *cursor, tokens, words::AND)).is_ok() {
            let rhs = ParsedCompareAtom::try_from((&mut *cursor, tokens))?.0;
            acc = WrittenComparePredicate::And(Box::new(acc), Box::new(rhs));
        }
        Ok(Self(acc))
    }
}

/// Parsed `or`-precedence boolean predicate tree in a Stage-2 `compare` `where` clause.
struct ParsedComparePredicate(WrittenComparePredicate);

impl<T> TryFrom<(&mut QueryCursor<'_>, &T)> for ParsedComparePredicate
where
    T: for<'i> QueryTokensServicePort<'i, QueryCursor<'i>, GrammarFault>,
{
    type Error = ByteOffset;

    fn try_from((cursor, tokens): (&mut QueryCursor<'_>, &T)) -> Result<Self, Self::Error> {
        let mut acc = ParsedCompareAnd::try_from((&mut *cursor, tokens))?.0;
        while ConsumedKeyword::try_from((&mut *cursor, tokens, words::OR)).is_ok() {
            let rhs = ParsedCompareAnd::try_from((&mut *cursor, tokens))?.0;
            acc = WrittenComparePredicate::Or(Box::new(acc), Box::new(rhs));
        }
        Ok(Self(acc))
    }
}

/// Parsed full `compare ... [where ...]; emit <alias>[.<col>] [(col = expr, ...)];` clause (after `compare`).
pub(in crate::pattern) struct ParsedCompareClause(pub(in crate::pattern) WrittenCompareClause);

impl<T> TryFrom<(&mut QueryCursor<'_>, &T)> for ParsedCompareClause
where
    T: for<'i> QueryTokensServicePort<'i, QueryCursor<'i>, GrammarFault>,
{
    type Error = ByteOffset;

    fn try_from((cursor, tokens): (&mut QueryCursor<'_>, &T)) -> Result<Self, Self::Error> {
        let mut bindings = vec![ParsedCompareBinding::try_from((&mut *cursor, tokens))?.0];
        while ConsumedMark::try_from((&mut *cursor, Punctuation(','))).is_ok() {
            bindings.push(ParsedCompareBinding::try_from((&mut *cursor, tokens))?.0);
        }
        let ParsedOptionalWhere(predicate) = ParsedOptionalWhere::try_from((&mut *cursor, tokens))?;
        let ConsumedMark = ConsumedMark::try_from((&mut *cursor, Punctuation(';')))?;
        let ConsumedKeyword = ConsumedKeyword::try_from((&mut *cursor, tokens, words::EMIT))?;
        let ConsumedWord(emit_alias) = ConsumedWord::try_from((&mut *cursor, tokens))?;
        let emit_column = if ConsumedMark::try_from((&mut *cursor, Punctuation('.'))).is_ok() {
            WrittenEmitColumn::Explicit(ConsumedName::try_from((&mut *cursor, tokens))?.0)
        } else {
            WrittenEmitColumn::Implicit
        };
        let mut emit_fields = Vec::new();
        if ConsumedMark::try_from((&mut *cursor, Punctuation('('))).is_ok() {
            loop {
                let ConsumedName(field_name) = ConsumedName::try_from((&mut *cursor, tokens))?;
                let ConsumedMark = ConsumedMark::try_from((&mut *cursor, Punctuation('=')))?;
                let ParsedValue(field_value) = ParsedValue::try_from((&mut *cursor, tokens))?;
                emit_fields.push(WrittenCompareEmitField {
                    name: field_name,
                    value: field_value,
                });
                if ConsumedMark::try_from((&mut *cursor, Punctuation(','))).is_err() {
                    break;
                }
                if <&str>::from(TrimmedSpace::from(&mut *cursor).0).starts_with(')') {
                    break;
                }
            }
            let ConsumedMark = ConsumedMark::try_from((&mut *cursor, Punctuation(')')))?;
        }
        let ConsumedMark = ConsumedMark::try_from((&mut *cursor, Punctuation(';')))?;
        Ok(Self(WrittenCompareClause {
            bindings,
            predicate,
            emit_alias,
            emit_column,
            emit_fields,
        }))
    }
}
