//! Pure `TryFrom` parsers for properties, scalar expressions, tuples, and `where` comparisons.
use crate::pattern::concepts::clauses::schema::{
    ParsedPath, ParsedSetOperand, ParsedWordSet, SetOperandKind,
};
use crate::pattern::constants::{self as words, Terminal};
use crate::pattern::schema::{
    AffixKind, BuiltAffixProperty, BuiltInlineProperty, BuiltOperator, BuiltSetProperty,
    COMPOUND_PREDICATES, ConsumedMark, ConsumedOperator, InlineFactPolicy, Polarity,
    PolicyDecision, PropertyClass, Punctuation, TrimmedSpace,
};
use crate::pattern::types::{
    InlineFactValue, NodeProperty, WrittenComparison, WrittenOrBranches, WrittenValue,
};
use crate::query_tokens::interface::QueryTokensServicePort;
use crate::query_tokens::schema::QueryCursor;
use crate::query_tokens::types::{ByteOffset, GrammarFault, WordText};
use ryo_relations::cells::types::Integer;

/// Outcome of probing a lexical affix property (`starts_with` / `ends_with`).
enum AffixMatch {
    /// No affix keyword at the cursor.
    None,
    /// Parsed parameterized affix property awaiting ownership of the property name.
    Param {
        /// Operator spelling (`starts_with`, `not starts_with`, etc.).
        operator: WordText,
        /// Parameter identifier referenced on the RHS.
        param: WordText,
    },
    /// Parsed literal affix property.
    Parsed(NodeProperty),
}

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

/// Consumed identifier or string literal.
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

/// Consumed signed integer literal.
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

/// One `$name` parameter reference consumed at the cursor.
struct ConsumedParam(WordText);

impl<T> TryFrom<(&mut QueryCursor<'_>, &T)> for ConsumedParam
where
    T: for<'i> QueryTokensServicePort<'i, QueryCursor<'i>, GrammarFault>,
{
    type Error = ByteOffset;

    fn try_from((cursor, tokens): (&mut QueryCursor<'_>, &T)) -> Result<Self, Self::Error> {
        let ConsumedMark = ConsumedMark::try_from((&mut *cursor, Punctuation('$')))?;
        let Ok(word) = tokens.word(cursor) else {
            return Err(cursor.position);
        };
        Ok(Self(WordText(word.0.into())))
    }
}

/// Typed node property built from an inline `(name, op, $param)` restriction.
struct BuiltParamProperty(NodeProperty);

impl<P> TryFrom<(WordText, &str, WordText, P, ByteOffset)> for BuiltParamProperty
where
    P: InlineFactPolicy,
{
    type Error = ByteOffset;

    fn try_from(
        (property, op, param, _, position): (WordText, &str, WordText, P, ByteOffset),
    ) -> Result<Self, Self::Error> {
        let inline_ok = P::INLINE_FACTS == PolicyDecision::Permit
            || (PropertyClass::from(property.as_ref()) == PropertyClass::Reserved
                && matches!(op, "=" | "!=" | "matches" | "excludes"))
            || (property.as_ref() == words::LINE.0 && op == words::INLINE_EQ.0);
        if !inline_ok {
            return Err(position);
        }
        Ok(Self(NodeProperty::Param {
            property,
            operator: op.to_owned().into(),
            param,
        }))
    }
}

/// Parsed `[not] starts_with` or `[not] ends_with` property predicate.
struct ParsedAffixProperty(AffixMatch);

impl<T> TryFrom<(&mut QueryCursor<'_>, &T, &str)> for ParsedAffixProperty
where
    T: for<'i> QueryTokensServicePort<'i, QueryCursor<'i>, GrammarFault>,
{
    type Error = ByteOffset;

    fn try_from(
        (cursor, tokens, name): (&mut QueryCursor<'_>, &T, &str),
    ) -> Result<Self, Self::Error> {
        for (kw, kind) in [
            (words::STARTS_WITH, AffixKind::Prefix),
            (words::ENDS_WITH, AffixKind::Suffix),
        ] {
            let mut affix_probe = *cursor;
            let polarity =
                if ConsumedKeyword::try_from((&mut affix_probe, tokens, words::NOT)).is_ok() {
                    Polarity::Negated
                } else {
                    Polarity::Positive
                };
            if ConsumedKeyword::try_from((&mut affix_probe, tokens, kw)).is_ok() {
                *cursor = affix_probe;
                if let Ok(ConsumedParam(param)) = ConsumedParam::try_from((&mut *cursor, tokens)) {
                    return Ok(Self(AffixMatch::Param {
                        operator: BuiltOperator::from((kw, polarity)).0,
                        param,
                    }));
                }
                let ConsumedName(value) = ConsumedName::try_from((&mut *cursor, tokens))?;
                return BuiltAffixProperty::try_from((
                    name,
                    kind,
                    polarity,
                    value,
                    cursor.position,
                ))
                .map(|built| Self(AffixMatch::Parsed(built.0)));
            }
        }
        Ok(Self(AffixMatch::None))
    }
}

/// Parsed inline property operator and right-hand side after the property name.
struct ParsedInlineRhs(NodeProperty);

impl<T, P> TryFrom<(&mut QueryCursor<'_>, &T, WordText, P)> for ParsedInlineRhs
where
    T: for<'i> QueryTokensServicePort<'i, QueryCursor<'i>, GrammarFault>,
    P: InlineFactPolicy,
{
    type Error = ByteOffset;

    fn try_from(
        (cursor, tokens, name, policy): (&mut QueryCursor<'_>, &T, WordText, P),
    ) -> Result<Self, Self::Error> {
        let op = if ConsumedKeyword::try_from((&mut *cursor, tokens, words::MATCHES)).is_ok() {
            words::MATCHES.0
        } else if ConsumedKeyword::try_from((&mut *cursor, tokens, words::EXCLUDES)).is_ok() {
            words::EXCLUDES.0
        } else {
            ConsumedOperator::try_from((&mut *cursor, words::INLINE_OPS))?.0
        };
        let after = <&str>::from(TrimmedSpace::from(&mut *cursor).0);
        if let Ok(ConsumedParam(param)) = ConsumedParam::try_from((&mut *cursor, tokens)) {
            return BuiltParamProperty::try_from((name, op, param, policy, cursor.position))
                .map(|built| Self(built.0));
        }
        let is_num = after
            .as_bytes()
            .first()
            .is_some_and(|&byte| byte.is_ascii_digit() || byte == b'-');
        let is_regex = op == words::MATCHES.0 || op == words::EXCLUDES.0;
        let mut join_probe = *cursor;
        if P::INLINE_FACTS == PolicyDecision::Permit
            && !is_regex
            && !after.starts_with('"')
            && !is_num
            && let Ok(ConsumedName(other)) = ConsumedName::try_from((&mut join_probe, tokens))
            && ConsumedMark::try_from((&mut join_probe, Punctuation('.'))).is_ok()
        {
            let ConsumedName(other_prop) = ConsumedName::try_from((&mut join_probe, tokens))?;
            *cursor = join_probe;
            return Ok(Self(NodeProperty::Join {
                self_prop: name,
                operator: op.to_owned().into(),
                other,
                other_prop,
            }));
        }
        if name.as_ref() == words::LINE_HEAD.0 {
            if op != words::INLINE_EQ.0 {
                return Err(cursor.position);
            }
            let ConsumedKeyword = ConsumedKeyword::try_from((cursor, tokens, words::YES))?;
            return Ok(Self(NodeProperty::LineHead));
        }
        if name.as_ref() == words::LINE.0 {
            if op != words::INLINE_EQ.0 {
                return Err(cursor.position);
            }
            return Ok(Self(NodeProperty::StartLine(
                ConsumedNumber::try_from((cursor, tokens))?.0,
            )));
        }
        if is_num {
            if is_regex
                || P::INLINE_FACTS != PolicyDecision::Permit
                || PropertyClass::from(name.as_ref()) == PropertyClass::Reserved
            {
                return Err(cursor.position);
            }
            return Ok(Self(NodeProperty::Fact {
                property: name,
                operator: op.to_owned().into(),
                value: InlineFactValue::Number(ConsumedNumber::try_from((cursor, tokens))?.0),
            }));
        }
        let ConsumedName(value) = ConsumedName::try_from((&mut *cursor, tokens))?;
        let BuiltInlineProperty(prop) =
            BuiltInlineProperty::try_from((name, op, value, policy, cursor.position))?;
        Ok(Self(prop))
    }
}

/// Parsed property restriction on one captured element.
pub(in crate::pattern) struct ParsedProperty(pub(in crate::pattern) NodeProperty);

impl<T, P> TryFrom<(&mut QueryCursor<'_>, &T, P)> for ParsedProperty
where
    T: for<'i> QueryTokensServicePort<'i, QueryCursor<'i>, GrammarFault>,
    P: InlineFactPolicy,
{
    type Error = ByteOffset;

    fn try_from(
        (cursor, tokens, policy): (&mut QueryCursor<'_>, &T, P),
    ) -> Result<Self, Self::Error> {
        let ConsumedName(name) = ConsumedName::try_from((&mut *cursor, tokens))?;
        if name.as_ref() == words::TEXT.0 {
            let mut cap_probe = *cursor;
            if ConsumedKeyword::try_from((&mut cap_probe, tokens, words::CAPTURE)).is_ok()
                && ConsumedMark::try_from((&mut cap_probe, Punctuation('='))).is_ok()
            {
                *cursor = cap_probe;
                return Ok(Self(NodeProperty::Capture(
                    ConsumedName::try_from((cursor, tokens))?.0,
                )));
            }
        }
        let mut probe = *cursor;
        let negated_in = ConsumedKeyword::try_from((&mut probe, tokens, words::NOT)).is_ok()
            && ConsumedKeyword::try_from((&mut probe, tokens, words::IN)).is_ok();
        if negated_in {
            *cursor = probe;
        }
        if negated_in || ConsumedKeyword::try_from((&mut *cursor, tokens, words::IN)).is_ok() {
            let ParsedWordSet(values) = ParsedWordSet::try_from((&mut *cursor, tokens))?;
            let polarity = if negated_in {
                Polarity::Negated
            } else {
                Polarity::Positive
            };
            return BuiltSetProperty::try_from((name, polarity, values, policy, cursor.position))
                .map(|built| Self(built.0));
        }
        match ParsedAffixProperty::try_from((&mut *cursor, tokens, name.as_ref()))?.0 {
            AffixMatch::Parsed(prop) => return Ok(Self(prop)),
            AffixMatch::Param { operator, param } => {
                return Ok(Self(NodeProperty::Param {
                    property: name,
                    operator,
                    param,
                }));
            }
            AffixMatch::None => {}
        }
        ParsedInlineRhs::try_from((cursor, tokens, name, policy)).map(|rhs| Self(rhs.0))
    }
}

/// Parsed atomic scalar expression (parentheses, tuples, literals, properties, or calls).
struct ParsedAtom(WrittenValue);

impl<T> TryFrom<(&mut QueryCursor<'_>, &T)> for ParsedAtom
where
    T: for<'i> QueryTokensServicePort<'i, QueryCursor<'i>, GrammarFault>,
{
    type Error = ByteOffset;

    fn try_from((cursor, tokens): (&mut QueryCursor<'_>, &T)) -> Result<Self, Self::Error> {
        if ConsumedMark::try_from((&mut *cursor, Punctuation('('))).is_ok() {
            let ParsedValue(first) = ParsedValue::try_from((&mut *cursor, tokens))?;
            if ConsumedMark::try_from((&mut *cursor, Punctuation(','))).is_ok() {
                let mut items = vec![first, ParsedValue::try_from((&mut *cursor, tokens))?.0];
                while ConsumedMark::try_from((&mut *cursor, Punctuation(','))).is_ok() {
                    if ConsumedMark::try_from((&mut *cursor, Punctuation(')'))).is_ok() {
                        return Ok(Self(WrittenValue::Tuple(items)));
                    }
                    items.push(ParsedValue::try_from((&mut *cursor, tokens))?.0);
                }
                let ConsumedMark = ConsumedMark::try_from((cursor, Punctuation(')')))?;
                return Ok(Self(WrittenValue::Tuple(items)));
            }
            let ConsumedMark = ConsumedMark::try_from((cursor, Punctuation(')')))?;
            return Ok(Self(first));
        }
        let rest = <&str>::from(TrimmedSpace::from(&mut *cursor).0);
        if let Ok(ConsumedParam(param)) = ConsumedParam::try_from((&mut *cursor, tokens)) {
            return Ok(Self(WrittenValue::Param(param)));
        }
        if rest.starts_with('"') {
            return ConsumedName::try_from((cursor, tokens))
                .map(|token| Self(WrittenValue::Bytes(token.0)));
        }
        let starts_num = rest.as_bytes().first().is_some_and(u8::is_ascii_digit)
            || (rest.starts_with('-') && rest.as_bytes().get(1).is_some_and(u8::is_ascii_digit));
        if starts_num {
            return ConsumedNumber::try_from((cursor, tokens))
                .map(|token| Self(WrittenValue::Number(token.0)));
        }
        let ConsumedName(name) = ConsumedName::try_from((&mut *cursor, tokens))?;
        if ConsumedMark::try_from((&mut *cursor, Punctuation('('))).is_ok() {
            let mut args = Vec::new();
            let mut arg_index = 0_usize;
            let bare_binding_call = name.as_ref() == words::BETWEEN.0
                || name.as_ref() == words::LEADING_GAP.0
                || name.as_ref() == words::TRAILING_GAP.0
                || name.as_ref() == words::SPAN.0;
            let kind_metric_call =
                name.as_ref() == words::ANCESTOR_COUNT.0 || name.as_ref() == words::CHILD_COUNT.0;
            let prop_name = if name.as_ref() == words::SPAN.0 {
                words::SPAN.0
            } else {
                words::TEXT.0
            };
            loop {
                let arg = if bare_binding_call || (kind_metric_call && arg_index == 0) {
                    WrittenValue::Property(
                        ConsumedName::try_from((&mut *cursor, tokens))?.0,
                        WordText::from(prop_name),
                    )
                } else if kind_metric_call {
                    WrittenValue::Bytes(ConsumedName::try_from((&mut *cursor, tokens))?.0)
                } else {
                    ParsedValue::try_from((&mut *cursor, tokens))?.0
                };
                args.push(arg);
                arg_index += 1;
                if ConsumedMark::try_from((&mut *cursor, Punctuation(','))).is_err() {
                    break;
                }
            }
            let ConsumedMark = ConsumedMark::try_from((cursor, Punctuation(')')))?;
            return Ok(Self(WrittenValue::Call(name, args)));
        }
        if ConsumedMark::try_from((&mut *cursor, Punctuation('.'))).is_ok() {
            return Ok(Self(WrittenValue::Property(
                name,
                ConsumedName::try_from((cursor, tokens))?.0,
            )));
        }
        Err(cursor.position)
    }
}

/// Parsed additive scalar expression.
pub(in crate::pattern) struct ParsedValue(pub(in crate::pattern) WrittenValue);

impl<T> TryFrom<(&mut QueryCursor<'_>, &T)> for ParsedValue
where
    T: for<'i> QueryTokensServicePort<'i, QueryCursor<'i>, GrammarFault>,
{
    type Error = ByteOffset;

    fn try_from((cursor, tokens): (&mut QueryCursor<'_>, &T)) -> Result<Self, Self::Error> {
        let mut value = ParsedAtom::try_from((&mut *cursor, tokens))?.0;
        loop {
            if ConsumedMark::try_from((&mut *cursor, Punctuation('+'))).is_ok() {
                value = WrittenValue::Add(
                    Box::new(value),
                    Box::new(ParsedAtom::try_from((&mut *cursor, tokens))?.0),
                );
            } else if ConsumedMark::try_from((&mut *cursor, Punctuation('-'))).is_ok() {
                value = WrittenValue::Subtract(
                    Box::new(value),
                    Box::new(ParsedAtom::try_from((&mut *cursor, tokens))?.0),
                );
            } else {
                return Ok(Self(value));
            }
        }
    }
}

/// Parsed `where` comparison over sibling captures.
pub(in crate::pattern) struct ParsedComparison(pub(in crate::pattern) WrittenComparison);

impl<T> TryFrom<(&mut QueryCursor<'_>, &T)> for ParsedComparison
where
    T: for<'i> QueryTokensServicePort<'i, QueryCursor<'i>, GrammarFault>,
{
    type Error = ByteOffset;

    fn try_from((cursor, tokens): (&mut QueryCursor<'_>, &T)) -> Result<Self, Self::Error> {
        let ParsedValue(left) = ParsedValue::try_from((&mut *cursor, tokens))?;
        let mut probe = *cursor;
        let negated_in = ConsumedKeyword::try_from((&mut probe, tokens, words::NOT)).is_ok()
            && ConsumedKeyword::try_from((&mut probe, tokens, words::IN)).is_ok();
        if negated_in {
            *cursor = probe;
        }
        if negated_in || ConsumedKeyword::try_from((&mut *cursor, tokens, words::IN)).is_ok() {
            let polarity = if negated_in {
                Polarity::Negated
            } else {
                Polarity::Positive
            };
            let kind = if matches!(left, WrittenValue::Tuple(_)) {
                SetOperandKind::Tuple
            } else {
                SetOperandKind::Scalar
            };
            let ParsedSetOperand(right) = ParsedSetOperand::try_from((&mut *cursor, tokens, kind))?;
            return Ok(Self(WrittenComparison {
                left,
                operator: BuiltOperator::from((words::IN, polarity)).0,
                right,
            }));
        }
        for &kw in COMPOUND_PREDICATES {
            let mut kw_probe = *cursor;
            let polarity = if ConsumedKeyword::try_from((&mut kw_probe, tokens, words::NOT)).is_ok()
            {
                Polarity::Negated
            } else {
                Polarity::Positive
            };
            if ConsumedKeyword::try_from((&mut kw_probe, tokens, kw)).is_ok() {
                *cursor = kw_probe;
                let right = if kw.0 == words::GLOB.0
                    && <&str>::from(TrimmedSpace::from(&mut *cursor).0).starts_with(['[', '@'])
                {
                    let ParsedWordSet(set) = ParsedWordSet::try_from((&mut *cursor, tokens))?;
                    WrittenValue::ByteSet(set)
                } else {
                    ParsedValue::try_from((&mut *cursor, tokens))?.0
                };
                return Ok(Self(WrittenComparison {
                    left,
                    operator: BuiltOperator::from((kw, polarity)).0,
                    right,
                }));
            }
        }
        let operator = ConsumedOperator::try_from((&mut *cursor, words::COMPARISONS))?.0;
        let right = if matches!(&left, WrittenValue::Property(_, key) if key.as_ref() == words::FLOW_PATH.0)
        {
            WrittenValue::Path(ParsedPath::try_from((cursor, tokens))?.0)
        } else {
            ParsedValue::try_from((cursor, tokens))?.0
        };
        Ok(Self(WrittenComparison {
            left,
            operator: operator.to_owned().into(),
            right,
        }))
    }
}

/// Parsed `and`-joined sequence of comparisons.
struct ParsedConjunction(Vec<WrittenComparison>);

impl<T> TryFrom<(&mut QueryCursor<'_>, &T)> for ParsedConjunction
where
    T: for<'i> QueryTokensServicePort<'i, QueryCursor<'i>, GrammarFault>,
{
    type Error = ByteOffset;

    fn try_from((cursor, tokens): (&mut QueryCursor<'_>, &T)) -> Result<Self, Self::Error> {
        let mut conj = vec![ParsedComparison::try_from((&mut *cursor, tokens))?.0];
        while ConsumedKeyword::try_from((&mut *cursor, tokens, words::AND)).is_ok() {
            conj.push(ParsedComparison::try_from((&mut *cursor, tokens))?.0);
        }
        Ok(Self(conj))
    }
}

/// Parsed parenthesized disjunction `(branch1 or branch2)` where each branch is a conjunction.
pub(in crate::pattern) struct ParsedOrGroup(pub(in crate::pattern) WrittenOrBranches);

impl<T> TryFrom<(&mut QueryCursor<'_>, &T)> for ParsedOrGroup
where
    T: for<'i> QueryTokensServicePort<'i, QueryCursor<'i>, GrammarFault>,
{
    type Error = ByteOffset;

    fn try_from((cursor, tokens): (&mut QueryCursor<'_>, &T)) -> Result<Self, Self::Error> {
        let mut branches = Vec::new();
        loop {
            let mut probe = *cursor;
            let branch = if ConsumedMark::try_from((&mut probe, Punctuation('('))).is_ok()
                && let Ok(ParsedConjunction(conj)) =
                    ParsedConjunction::try_from((&mut probe, tokens))
                && ConsumedMark::try_from((&mut probe, Punctuation(')'))).is_ok()
            {
                *cursor = probe;
                conj
            } else {
                ParsedConjunction::try_from((&mut *cursor, tokens))?.0
            };
            branches.push(branch);
            if ConsumedKeyword::try_from((&mut *cursor, tokens, words::OR)).is_err() {
                break;
            }
        }
        let ConsumedMark = ConsumedMark::try_from((&mut *cursor, Punctuation(')')))?;
        if branches.len() < 2 {
            return Err(cursor.position);
        }
        Ok(Self(WrittenOrBranches(branches)))
    }
}
