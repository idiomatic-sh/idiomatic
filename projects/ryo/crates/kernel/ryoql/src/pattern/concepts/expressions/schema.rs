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
use crate::pattern::types::{InlineFactValue, NodeProperty, WrittenComparison, WrittenValue};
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

/// Matched affix keyword and polarity before parsing its RHS.
enum MatchedAffix {
    /// No affix keyword present.
    None,
    /// Matched keyword, direction, and polarity.
    Hit(Terminal, AffixKind, Polarity),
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
        let mut matched = MatchedAffix::None;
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
                matched = MatchedAffix::Hit(kw, kind, polarity);
                break;
            }
        }
        let MatchedAffix::Hit(kw, kind, polarity) = matched else {
            return Ok(Self(AffixMatch::None));
        };
        if let Ok(ConsumedParam(param)) = ConsumedParam::try_from((&mut *cursor, tokens)) {
            return Ok(Self(AffixMatch::Param {
                operator: BuiltOperator::from((kw, polarity)).0,
                param,
            }));
        }
        let ConsumedName(value) = ConsumedName::try_from((&mut *cursor, tokens))?;
        BuiltAffixProperty::try_from((name, kind, polarity, value, cursor.position))
            .map(|built| Self(AffixMatch::Parsed(built.0)))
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

/// Argument grammar for one function call expression on the iterative value stack.
#[derive(Clone, Copy)]
enum CallArgGrammar {
    /// General nested `WrittenValue` arguments.
    General,
    /// Bare capture names lowered to `(binding, "text")` (`between`, `leading_gap`, `trailing_gap`).
    BareText,
    /// Bare capture names lowered to `(binding, "span")` (`span`).
    BareSpan,
    /// First argument is bare `(binding, "text")`, subsequent arguments are kind literals (`ancestor_count`, `child_count`).
    KindMetric,
}

/// Pending enclosing construct on the iterative scalar expression parser stack.
enum ValueFrame {
    /// Inside `(` before deciding between a grouped value `(e)` and a tuple `(e1, e2, ...)`.
    Paren,
    /// Accumulating tuple elements in the shared `arg_pool` starting at `start`.
    Tuple(usize),
    /// Accumulating arguments of a function call `name(args...)` in `arg_pool` starting at `start`.
    Call {
        /// Function name.
        name: WordText,
        /// Start index in `arg_pool` for this call's arguments.
        start: usize,
        /// Special bare-binding argument grammar for this call.
        grammar: CallArgGrammar,
    },
    /// Left-hand side of a `+` expression waiting for the next atom.
    Add(WrittenValue),
    /// Left-hand side of a `-` expression waiting for the next atom.
    Subtract(WrittenValue),
}

/// Next step in the iterative scalar expression parser.
enum ValueStep {
    /// Parse the next atom or enter a grouped/tuple/call frame.
    Enter,
    /// Parse the next argument of the active `ValueFrame::Call` at stack top.
    EnterCallArg,
    /// Fold an atom into pending `+`/`-` operators or deliver a completed subexpression.
    AfterAtom(WrittenValue),
    /// Complete parsed scalar expression.
    Done(WrittenValue),
}

/// Explicit-stack scalar expression parser (zero call-stack recursion).
struct ValueParser<'a, 'i, T> {
    /// Active byte cursor over the query text.
    cursor: &'a mut QueryCursor<'i>,
    /// Shared lexical token reader.
    tokens: &'a T,
    /// Pending parent frames.
    stack: Vec<ValueFrame>,
    /// Flat argument/tuple element pool indexed by frame start offsets.
    arg_pool: Vec<WrittenValue>,
}

impl<T> ValueParser<'_, '_, T>
where
    T: for<'s> QueryTokensServicePort<'s, QueryCursor<'s>, GrammarFault>,
{
    /// Parse one call argument using the active call frame's argument grammar.
    fn enter_call_arg(&mut self) -> Result<ValueStep, ByteOffset> {
        let Some(ValueFrame::Call { start, grammar, .. }) = self.stack.last() else {
            return Err(self.cursor.position);
        };
        let arg_index = self.arg_pool.len().saturating_sub(*start);
        match grammar {
            CallArgGrammar::BareText => Ok(ValueStep::AfterAtom(WrittenValue::Property(
                ConsumedName::try_from((&mut *self.cursor, self.tokens))?.0,
                WordText::from(words::TEXT.0),
            ))),
            CallArgGrammar::BareSpan => Ok(ValueStep::AfterAtom(WrittenValue::Property(
                ConsumedName::try_from((&mut *self.cursor, self.tokens))?.0,
                WordText::from(words::SPAN.0),
            ))),
            CallArgGrammar::KindMetric if arg_index == 0 => {
                Ok(ValueStep::AfterAtom(WrittenValue::Property(
                    ConsumedName::try_from((&mut *self.cursor, self.tokens))?.0,
                    WordText::from(words::TEXT.0),
                )))
            }
            CallArgGrammar::KindMetric => Ok(ValueStep::AfterAtom(WrittenValue::Bytes(
                ConsumedName::try_from((&mut *self.cursor, self.tokens))?.0,
            ))),
            CallArgGrammar::General => Ok(ValueStep::Enter),
        }
    }

    /// Parse one atomic scalar expression or push a grouped/call frame.
    fn enter(&mut self) -> Result<ValueStep, ByteOffset> {
        if ConsumedMark::try_from((&mut *self.cursor, Punctuation('('))).is_ok() {
            self.stack.push(ValueFrame::Paren);
            return Ok(ValueStep::Enter);
        }
        if let Ok(ConsumedParam(param)) = ConsumedParam::try_from((&mut *self.cursor, self.tokens))
        {
            return Ok(ValueStep::AfterAtom(WrittenValue::Param(param)));
        }
        let rest = <&str>::from(TrimmedSpace::from(&mut *self.cursor).0);
        if rest.starts_with('"') {
            return Ok(ValueStep::AfterAtom(WrittenValue::Bytes(
                ConsumedName::try_from((&mut *self.cursor, self.tokens))?.0,
            )));
        }
        if rest.as_bytes().first().is_some_and(u8::is_ascii_digit)
            || (rest.starts_with('-') && rest.as_bytes().get(1).is_some_and(u8::is_ascii_digit))
        {
            return Ok(ValueStep::AfterAtom(WrittenValue::Number(
                ConsumedNumber::try_from((&mut *self.cursor, self.tokens))?.0,
            )));
        }
        let ConsumedName(name) = ConsumedName::try_from((&mut *self.cursor, self.tokens))?;
        if ConsumedMark::try_from((&mut *self.cursor, Punctuation('('))).is_ok() {
            let grammar = if name.as_ref() == words::SPAN.0 {
                CallArgGrammar::BareSpan
            } else if name.as_ref() == words::BETWEEN.0
                || name.as_ref() == words::LEADING_GAP.0
                || name.as_ref() == words::TRAILING_GAP.0
            {
                CallArgGrammar::BareText
            } else if name.as_ref() == words::ANCESTOR_COUNT.0
                || name.as_ref() == words::CHILD_COUNT.0
            {
                CallArgGrammar::KindMetric
            } else {
                CallArgGrammar::General
            };
            self.stack.push(ValueFrame::Call {
                name,
                start: self.arg_pool.len(),
                grammar,
            });
            return Ok(ValueStep::EnterCallArg);
        }
        if ConsumedMark::try_from((&mut *self.cursor, Punctuation('.'))).is_ok() {
            return Ok(ValueStep::AfterAtom(WrittenValue::Property(
                name,
                ConsumedName::try_from((&mut *self.cursor, self.tokens))?.0,
            )));
        }
        Err(self.cursor.position)
    }

    /// Fold a completed atom into pending `+`/`-` or close an enclosing paren/tuple/call frame.
    fn after_atom(&mut self, mut val: WrittenValue) -> Result<ValueStep, ByteOffset> {
        if let Some(top) = self.stack.pop() {
            match top {
                ValueFrame::Add(lhs) => {
                    val = WrittenValue::Add(Box::new(lhs), Box::new(val));
                }
                ValueFrame::Subtract(lhs) => {
                    val = WrittenValue::Subtract(Box::new(lhs), Box::new(val));
                }
                other @ (ValueFrame::Paren | ValueFrame::Tuple(_) | ValueFrame::Call { .. }) => {
                    self.stack.push(other);
                }
            }
        }
        let allow_arith = !matches!(
            self.stack.last(),
            Some(ValueFrame::Call {
                grammar: CallArgGrammar::BareText
                    | CallArgGrammar::BareSpan
                    | CallArgGrammar::KindMetric,
                ..
            })
        );
        if allow_arith && ConsumedMark::try_from((&mut *self.cursor, Punctuation('+'))).is_ok() {
            self.stack.push(ValueFrame::Add(val));
            return Ok(ValueStep::Enter);
        }
        if allow_arith && ConsumedMark::try_from((&mut *self.cursor, Punctuation('-'))).is_ok() {
            self.stack.push(ValueFrame::Subtract(val));
            return Ok(ValueStep::Enter);
        }
        let Some(frame) = self.stack.pop() else {
            return Ok(ValueStep::Done(val));
        };
        match frame {
            ValueFrame::Paren => {
                if ConsumedMark::try_from((&mut *self.cursor, Punctuation(','))).is_ok() {
                    let start = self.arg_pool.len();
                    self.arg_pool.push(val);
                    self.stack.push(ValueFrame::Tuple(start));
                    Ok(ValueStep::Enter)
                } else {
                    let ConsumedMark =
                        ConsumedMark::try_from((&mut *self.cursor, Punctuation(')')))?;
                    Ok(ValueStep::AfterAtom(val))
                }
            }
            ValueFrame::Tuple(start) => {
                self.arg_pool.push(val);
                if ConsumedMark::try_from((&mut *self.cursor, Punctuation(','))).is_ok() {
                    if ConsumedMark::try_from((&mut *self.cursor, Punctuation(')'))).is_ok() {
                        Ok(ValueStep::AfterAtom(WrittenValue::Tuple(
                            self.arg_pool.split_off(start),
                        )))
                    } else {
                        self.stack.push(ValueFrame::Tuple(start));
                        Ok(ValueStep::Enter)
                    }
                } else {
                    let ConsumedMark =
                        ConsumedMark::try_from((&mut *self.cursor, Punctuation(')')))?;
                    Ok(ValueStep::AfterAtom(WrittenValue::Tuple(
                        self.arg_pool.split_off(start),
                    )))
                }
            }
            ValueFrame::Call {
                name,
                start,
                grammar,
            } => {
                self.arg_pool.push(val);
                if ConsumedMark::try_from((&mut *self.cursor, Punctuation(','))).is_ok() {
                    self.stack.push(ValueFrame::Call {
                        name,
                        start,
                        grammar,
                    });
                    Ok(ValueStep::EnterCallArg)
                } else {
                    let ConsumedMark =
                        ConsumedMark::try_from((&mut *self.cursor, Punctuation(')')))?;
                    Ok(ValueStep::AfterAtom(WrittenValue::Call(
                        name,
                        self.arg_pool.split_off(start),
                    )))
                }
            }
            ValueFrame::Add(lhs) => Ok(ValueStep::AfterAtom(WrittenValue::Add(
                Box::new(lhs),
                Box::new(val),
            ))),
            ValueFrame::Subtract(lhs) => Ok(ValueStep::AfterAtom(WrittenValue::Subtract(
                Box::new(lhs),
                Box::new(val),
            ))),
        }
    }
}

/// Parsed additive scalar expression using an explicit heap stack (zero recursion).
pub(in crate::pattern) struct ParsedValue(pub(in crate::pattern) WrittenValue);

impl<T> TryFrom<(&mut QueryCursor<'_>, &T)> for ParsedValue
where
    T: for<'i> QueryTokensServicePort<'i, QueryCursor<'i>, GrammarFault>,
{
    type Error = ByteOffset;

    fn try_from((cursor, tokens): (&mut QueryCursor<'_>, &T)) -> Result<Self, Self::Error> {
        let mut parser = ValueParser {
            cursor,
            tokens,
            stack: Vec::with_capacity(8),
            arg_pool: Vec::with_capacity(8),
        };
        let mut step = ValueStep::Enter;
        loop {
            step = match step {
                ValueStep::EnterCallArg => parser.enter_call_arg()?,
                ValueStep::Enter => parser.enter()?,
                ValueStep::AfterAtom(val) => parser.after_atom(val)?,
                ValueStep::Done(val) => return Ok(Self(val)),
            };
        }
    }
}

/// Matched compound predicate keyword and polarity before parsing its RHS.
enum MatchedCompound {
    /// No compound predicate keyword matched.
    None,
    /// Matched keyword and polarity.
    Hit(Terminal, Polarity),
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
        let mut compound = MatchedCompound::None;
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
                compound = MatchedCompound::Hit(kw, polarity);
                break;
            }
        }
        if let MatchedCompound::Hit(kw, polarity) = compound {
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
