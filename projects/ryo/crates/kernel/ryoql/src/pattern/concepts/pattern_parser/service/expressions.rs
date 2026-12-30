//! Iterative parsers for node properties, scalar expressions, tuples, and `where` comparisons.

use super::super::types::{
    AffixMatch, CallArgGrammar, MatchedAffix, MatchedCompound, ParseStream, SetOperandKind,
    ValueFrame, ValueMachine, ValueStep,
};
use super::builders;
use crate::pattern::constants as words;
use crate::pattern::schema::{
    AffixKind, COMPOUND_PREDICATES, FactPolicy, Polarity, PolicyDecision, PropertyClass,
    Punctuation,
};
use crate::pattern::types::{InlineFactValue, NodeProperty, WrittenComparison, WrittenValue};
use crate::query_tokens::interface::QueryTokensServicePort;
use crate::query_tokens::schema::QueryCursor;
use crate::query_tokens::types::{ByteOffset, GrammarFault, WordText};

impl<T> ParseStream<'_, '_, T>
where
    T: for<'s> QueryTokensServicePort<'s, QueryCursor<'s>, GrammarFault>,
{
    /// Parse `[not] starts_with` or `[not] ends_with` property predicate.
    fn parse_affix_property(&mut self, name: &WordText) -> Result<AffixMatch, ByteOffset> {
        let mut matched = MatchedAffix::None;
        for (kw, kind) in [
            (words::STARTS_WITH, AffixKind::Prefix),
            (words::ENDS_WITH, AffixKind::Suffix),
        ] {
            let saved = self.cursor;
            let polarity = if self.consume_keyword(words::NOT).is_ok() {
                Polarity::Negated
            } else {
                Polarity::Positive
            };
            if self.consume_keyword(kw).is_ok() {
                matched = MatchedAffix::Hit(kw, kind, polarity);
                break;
            }
            self.cursor = saved;
        }
        let MatchedAffix::Hit(kw, kind, polarity) = matched else {
            return Ok(AffixMatch::None);
        };
        if let Ok(param) = self.consume_param() {
            return Ok(AffixMatch::Param {
                operator: builders::build_operator(kw, polarity),
                param,
            });
        }
        let value = self.consume_name()?;
        builders::build_affix_property(name, kind, polarity, value, self.offset())
            .map(AffixMatch::Parsed)
    }

    /// Parse an inline property operator and right-hand side after the property name.
    fn parse_inline_rhs(
        &mut self,
        name: WordText,
        fact_policy: FactPolicy,
    ) -> Result<NodeProperty, ByteOffset> {
        let op = if self.consume_keyword(words::MATCHES).is_ok() {
            words::MATCHES
        } else if self.consume_keyword(words::EXCLUDES).is_ok() {
            words::EXCLUDES
        } else {
            self.consume_operator(words::INLINE_OPS)?
        };
        let after = <&str>::from(self.trim_space());
        if let Ok(param) = self.consume_param() {
            return builders::build_param_property(name, op, param, fact_policy, self.offset());
        }
        let is_num = after
            .as_bytes()
            .first()
            .is_some_and(|&byte| byte.is_ascii_digit() || byte == b'-');
        let is_regex = op.0 == words::MATCHES.0 || op.0 == words::EXCLUDES.0;
        let join_saved = self.cursor;
        if fact_policy.inline_facts == PolicyDecision::Permit
            && !is_regex
            && !after.starts_with('"')
            && !is_num
            && let Ok(other) = self.consume_name()
            && self.consume_mark(Punctuation('.')).is_ok()
        {
            let other_prop = self.consume_name()?;
            return Ok(NodeProperty::Join {
                self_prop: name,
                operator: op.0.to_owned().into(),
                other,
                other_prop,
            });
        }
        self.cursor = join_saved;
        if name.as_ref() == words::LINE_HEAD.0 {
            if op.0 != words::INLINE_EQ.0 {
                return Err(self.offset());
            }
            self.consume_keyword(words::YES)?;
            return Ok(NodeProperty::LineHead);
        }
        if name.as_ref() == words::LINE.0 {
            if op.0 != words::INLINE_EQ.0 {
                return Err(self.offset());
            }
            return Ok(NodeProperty::StartLine(self.consume_number()?));
        }
        if is_num {
            if is_regex
                || fact_policy.inline_facts != PolicyDecision::Permit
                || PropertyClass::from(name.as_ref()) == PropertyClass::Reserved
            {
                return Err(self.offset());
            }
            return Ok(NodeProperty::Fact {
                property: name,
                operator: op.0.to_owned().into(),
                value: InlineFactValue::Number(self.consume_number()?),
            });
        }
        let value = self.consume_name()?;
        builders::build_inline_property(name, op, value, fact_policy, self.offset())
    }

    /// Parse a property restriction on one captured element.
    pub(super) fn parse_property(
        &mut self,
        policy: FactPolicy,
    ) -> Result<NodeProperty, ByteOffset> {
        let name = self.consume_name()?;
        if name.as_ref() == words::TEXT.0 {
            let cap_saved = self.cursor;
            if self.consume_keyword(words::CAPTURE).is_ok()
                && self.consume_mark(Punctuation('=')).is_ok()
            {
                return Ok(NodeProperty::Capture(self.consume_name()?));
            }
            self.cursor = cap_saved;
        }
        let in_saved = self.cursor;
        let negated_in =
            self.consume_keyword(words::NOT).is_ok() && self.consume_keyword(words::IN).is_ok();
        if !negated_in {
            self.cursor = in_saved;
        }
        if negated_in || self.consume_keyword(words::IN).is_ok() {
            let values = self.parse_word_set()?;
            let polarity = if negated_in {
                Polarity::Negated
            } else {
                Polarity::Positive
            };
            return builders::build_set_property(name, polarity, values, policy, self.offset());
        }
        match self.parse_affix_property(&name)? {
            AffixMatch::Parsed(prop) => return Ok(prop),
            AffixMatch::Param { operator, param } => {
                return Ok(NodeProperty::Param {
                    property: name,
                    operator,
                    param,
                });
            }
            AffixMatch::None => {}
        }
        self.parse_inline_rhs(name, policy)
    }

    /// Parse an additive scalar expression using an explicit heap stack (zero recursion).
    pub(super) fn parse_value(&mut self) -> Result<WrittenValue, ByteOffset> {
        let mut machine = ValueMachine {
            stream: self,
            stack: Vec::with_capacity(8),
            arg_pool: Vec::with_capacity(8),
        };
        let mut step = ValueStep::Enter;
        loop {
            step = match step {
                ValueStep::EnterCallArg => machine.enter_call_arg()?,
                ValueStep::Enter => machine.enter_atom()?,
                ValueStep::AfterAtom(val) => machine.fold_atom(val)?,
                ValueStep::Done(val) => return Ok(val),
            };
        }
    }

    /// Parse one `where` comparison over sibling captures.
    pub(super) fn parse_comparison(&mut self) -> Result<WrittenComparison, ByteOffset> {
        let left = self.parse_value()?;
        let in_saved = self.cursor;
        let negated_in =
            self.consume_keyword(words::NOT).is_ok() && self.consume_keyword(words::IN).is_ok();
        if !negated_in {
            self.cursor = in_saved;
        }
        if negated_in || self.consume_keyword(words::IN).is_ok() {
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
            let right = self.parse_set_operand(kind)?;
            return Ok(WrittenComparison {
                left,
                operator: builders::build_operator(words::IN, polarity),
                right,
            });
        }
        let mut compound = MatchedCompound::None;
        for &kw in COMPOUND_PREDICATES {
            let kw_saved = self.cursor;
            let polarity = if self.consume_keyword(words::NOT).is_ok() {
                Polarity::Negated
            } else {
                Polarity::Positive
            };
            if self.consume_keyword(kw).is_ok() {
                compound = MatchedCompound::Hit(kw, polarity);
                break;
            }
            self.cursor = kw_saved;
        }
        if let MatchedCompound::Hit(kw, polarity) = compound {
            let right = if kw.0 == words::GLOB.0
                && <&str>::from(self.trim_space()).starts_with(['[', '@'])
            {
                WrittenValue::ByteSet(self.parse_word_set()?)
            } else {
                self.parse_value()?
            };
            return Ok(WrittenComparison {
                left,
                operator: builders::build_operator(kw, polarity),
                right,
            });
        }
        let operator = self.consume_operator(words::COMPARISONS)?;
        let right = if matches!(&left, WrittenValue::Property(_, key) if key.as_ref() == words::FLOW_PATH.0)
        {
            WrittenValue::Path(self.parse_path()?)
        } else {
            self.parse_value()?
        };
        Ok(WrittenComparison {
            left,
            operator: operator.0.to_owned().into(),
            right,
        })
    }
}

impl<T> ValueMachine<'_, '_, '_, T>
where
    T: for<'s> QueryTokensServicePort<'s, QueryCursor<'s>, GrammarFault>,
{
    /// Enter one argument of the active call frame.
    fn enter_call_arg(&mut self) -> Result<ValueStep, ByteOffset> {
        let Some(ValueFrame::Call { start, grammar, .. }) = self.stack.last() else {
            return Err(self.stream.offset());
        };
        let arg_index = self.arg_pool.len().saturating_sub(usize::from(*start));
        let next = match grammar {
            CallArgGrammar::BareText => ValueStep::AfterAtom(WrittenValue::Property(
                self.stream.consume_name()?,
                WordText::from(words::TEXT.0),
            )),
            CallArgGrammar::BareSpan => ValueStep::AfterAtom(WrittenValue::Property(
                self.stream.consume_name()?,
                WordText::from(words::SPAN.0),
            )),
            CallArgGrammar::KindMetric if arg_index == 0 => ValueStep::AfterAtom(
                WrittenValue::Property(self.stream.consume_name()?, WordText::from(words::TEXT.0)),
            ),
            CallArgGrammar::KindMetric => {
                ValueStep::AfterAtom(WrittenValue::Bytes(self.stream.consume_name()?))
            }
            CallArgGrammar::General => ValueStep::Enter,
        };
        Ok(next)
    }

    /// Enter one atomic scalar expression or open a grouped/call frame.
    fn enter_atom(&mut self) -> Result<ValueStep, ByteOffset> {
        if self.stream.consume_mark(Punctuation('(')).is_ok() {
            self.stack.push(ValueFrame::Paren);
            return Ok(ValueStep::Enter);
        }
        if let Ok(param) = self.stream.consume_param() {
            return Ok(ValueStep::AfterAtom(WrittenValue::Param(param)));
        }
        let rest = <&str>::from(self.stream.trim_space());
        if rest.starts_with('"') {
            return Ok(ValueStep::AfterAtom(WrittenValue::Bytes(
                self.stream.consume_name()?,
            )));
        }
        if rest.as_bytes().first().is_some_and(u8::is_ascii_digit)
            || (rest.starts_with('-') && rest.as_bytes().get(1).is_some_and(u8::is_ascii_digit))
        {
            return Ok(ValueStep::AfterAtom(WrittenValue::Number(
                self.stream.consume_number()?,
            )));
        }
        let name = self.stream.consume_name()?;
        if self.stream.consume_mark(Punctuation('(')).is_ok() {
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
                start: self.arg_pool.len().into(),
                grammar,
            });
            return Ok(ValueStep::EnterCallArg);
        }
        if self.stream.consume_mark(Punctuation('.')).is_ok() {
            return Ok(ValueStep::AfterAtom(WrittenValue::Property(
                name,
                self.stream.consume_name()?,
            )));
        }
        Err(self.stream.offset())
    }

    /// Fold a completed scalar atom into pending `+`/`-` or close an enclosing frame.
    fn fold_atom(&mut self, mut val: WrittenValue) -> Result<ValueStep, ByteOffset> {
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
        if allow_arith && self.stream.consume_mark(Punctuation('+')).is_ok() {
            self.stack.push(ValueFrame::Add(val));
            return Ok(ValueStep::Enter);
        }
        if allow_arith && self.stream.consume_mark(Punctuation('-')).is_ok() {
            self.stack.push(ValueFrame::Subtract(val));
            return Ok(ValueStep::Enter);
        }
        let Some(frame) = self.stack.pop() else {
            return Ok(ValueStep::Done(val));
        };
        self.close_frame(frame, val)
    }

    /// Close or continue an enclosing `Paren`, `Tuple`, `Call`, or arithmetic frame.
    fn close_frame(
        &mut self,
        frame: ValueFrame,
        val: WrittenValue,
    ) -> Result<ValueStep, ByteOffset> {
        let next = match frame {
            ValueFrame::Paren => {
                if self.stream.consume_mark(Punctuation(',')).is_ok() {
                    let start = self.arg_pool.len().into();
                    self.arg_pool.push(val);
                    self.stack.push(ValueFrame::Tuple(start));
                    ValueStep::Enter
                } else {
                    self.stream.consume_mark(Punctuation(')'))?;
                    ValueStep::AfterAtom(val)
                }
            }
            ValueFrame::Tuple(start) => {
                self.arg_pool.push(val);
                if self.stream.consume_mark(Punctuation(',')).is_ok() {
                    if self.stream.consume_mark(Punctuation(')')).is_ok() {
                        ValueStep::AfterAtom(WrittenValue::Tuple(
                            self.arg_pool.split_off(usize::from(start)),
                        ))
                    } else {
                        self.stack.push(ValueFrame::Tuple(start));
                        ValueStep::Enter
                    }
                } else {
                    self.stream.consume_mark(Punctuation(')'))?;
                    ValueStep::AfterAtom(WrittenValue::Tuple(
                        self.arg_pool.split_off(usize::from(start)),
                    ))
                }
            }
            ValueFrame::Call {
                name,
                start,
                grammar,
            } => {
                self.arg_pool.push(val);
                if self.stream.consume_mark(Punctuation(',')).is_ok() {
                    self.stack.push(ValueFrame::Call {
                        name,
                        start,
                        grammar,
                    });
                    ValueStep::EnterCallArg
                } else {
                    self.stream.consume_mark(Punctuation(')'))?;
                    ValueStep::AfterAtom(WrittenValue::Call(
                        name,
                        self.arg_pool.split_off(usize::from(start)),
                    ))
                }
            }
            ValueFrame::Add(lhs) => {
                ValueStep::AfterAtom(WrittenValue::Add(Box::new(lhs), Box::new(val)))
            }
            ValueFrame::Subtract(lhs) => {
                ValueStep::AfterAtom(WrittenValue::Subtract(Box::new(lhs), Box::new(val)))
            }
        };
        Ok(next)
    }
}
