//! Project one live syntax segment and its optional token suffix.
use super::super::constants::BOM;
use super::super::schemas;
use super::super::types::{Event, Step};
use super::RustPassesReader;
use super::arguments;
use super::arguments::ParseServicePort as _;
use super::arguments::SegmentServicePort;
use crate::domain::nodes::types::Node;
use crate::domain::numeric_literals::constants::BASES;
use crate::domain::numeric_literals::constants::DECIMAL;
use crate::domain::numeric_literals::constants::F32_SUFFIX;
use crate::domain::numeric_literals::constants::F64_SUFFIX;
use crate::domain::numeric_literals::constants::INTEGER_SUFFIXES;
use crate::domain::numeric_literals::constants::{FLOAT_NUMBER, INTEGER_NUMBER};
use crate::domain::numeric_literals::types::DecimalEnd;
use crate::domain::numeric_literals::types::DecodedNumber;
use crate::domain::numeric_literals::types::DigitsEnd;
use crate::domain::numeric_literals::types::IntegerValue;
use crate::domain::numeric_literals::types::Notation;
use crate::domain::numeric_literals::types::NumberValue;
use crate::domain::numeric_literals::types::Radix;
use crate::domain::syntax::constants::{NUMERIC_KIND, NUMERIC_SUFFIX, NUMERIC_VALUE};
use crate::domain::syntax::types as syntax_types;
use crate::domain::syntax::types::LexemeText;
use crate::domain::syntax::types::{FieldBoundary, Frame, Kind};
use ryo_language::connection::types::FieldRequest;

use ryo_language::Count;
use ryo_language::author::concepts::decoded::interface::DecodedServicePort as Decoded;
use ryo_language::author::concepts::decoded::types::FloatBuffer;
use ryo_language::{
    ByteSpan, ChildOrdinal, EmbeddedMapping, EmbeddedText, FieldCode, TokenProjection, TokenText,
    TreeReadServicePort as TreeRead,
};

use ra_ap_parser::{LexedStr, StrStep, TopEntryPoint};
use ra_ap_syntax::Edition;
use ra_ap_syntax::SyntaxKind;
use ryo_language::walk::concepts::syntax_stream::schema::SyntaxValue;

use ryo_language::Instruments;
use ryo_language::NameText;
use ryo_language::Offset;
use ryo_language::PointName;
use ryo_language::Position;

use ryo_language::TokenDemand;
use ryo_language::author::concepts::decoded::types::FloatBits;
use std::borrow::Cow;

/// Parse a single numeric token, retaining its optional type suffix.
fn decoded(written: LexemeText<'_>) -> Option<DecodedNumber<'_>> {
    let text = written.0;
    let (suffix, value) = if let Some((rest, radix)) = BASES
        .iter()
        .find_map(|(prefix, radix)| Some((text.strip_prefix(prefix)?, Radix(*radix))))
    {
        let end_idx = rest
            .char_indices()
            .find(|(_, character)| *character != '_' && !character.is_digit(radix.0.max(10)))
            .map_or(rest.len(), |(at, _)| at);
        let (digits, suffix) = rest.split_at(end_idx);
        if !suffix.is_empty() && !INTEGER_SUFFIXES.contains(&suffix) {
            return None;
        }
        (
            suffix,
            NumberValue::Integer(integer(LexemeText(digits), radix)?),
        )
    } else {
        let decimal = decimal_end(written);
        let (digits, suffix) = text.split_at(decimal.end.0);
        let value = if decimal.notation == Notation::Integer
            && (suffix.is_empty() || INTEGER_SUFFIXES.contains(&suffix))
        {
            NumberValue::Integer(integer(LexemeText(digits), DECIMAL)?)
        } else {
            NumberValue::Float(float(LexemeText(digits), LexemeText(suffix))?)
        };
        (suffix, value)
    };
    Some(DecodedNumber {
        value,
        suffix: (!suffix.is_empty()).then_some(NameText::from(suffix)),
    })
}

/// Decodes integer digits in `radix`, skipping `_`.
fn integer(digits: LexemeText<'_>, radix: Radix) -> Option<IntegerValue> {
    let mut value: u128 = 0;
    let mut counted = false;
    for character in digits.0.chars().filter(|character| *character != '_') {
        let digit = character.to_digit(radix.0)?;
        value = value
            .checked_mul(u128::from(radix.0))?
            .checked_add(u128::from(digit))?;
        counted = true;
    }
    counted.then_some(IntegerValue(value))
}

/// Decodes decimal floating-point digits with optional `f32`/`f64` suffix into binary64 bits.
fn float(digits: LexemeText<'_>, suffix: LexemeText<'_>) -> Option<FloatBits> {
    let text: Cow<'_, str> = if digits.0.contains('_') {
        Cow::Owned(
            digits
                .0
                .chars()
                .filter(|character| *character != '_')
                .collect(),
        )
    } else {
        Cow::Borrowed(digits.0)
    };
    if suffix.0 == F32_SUFFIX {
        match text.parse::<f32>() {
            Ok(value) => Some(FloatBits::from(f64::from(value).to_bits())),
            Err(_) => None,
        }
    } else if suffix.0.is_empty() || suffix.0 == F64_SUFFIX {
        match text.parse::<f64>() {
            Ok(value) => Some(FloatBits::from(value.to_bits())),
            Err(_) => None,
        }
    } else {
        None
    }
}

/// Finds where the decimal number at the start of `text` ends and whether it has float syntax.
fn decimal_end(text: LexemeText<'_>) -> DecimalEnd {
    let bytes = text.0.as_bytes();
    let digits_from = |from| {
        from + bytes
            .get(from..)
            .unwrap_or_default()
            .iter()
            .take_while(|byte| byte.is_ascii_digit() || **byte == b'_')
            .count()
    };
    let mut end_idx = digits_from(0);
    let mut notation = Notation::Integer;
    if bytes.get(end_idx) == Some(&b'.') {
        end_idx = digits_from(end_idx + 1);
        notation = Notation::Float;
    }
    if matches!(bytes.get(end_idx), Some(b'e' | b'E')) {
        let signed = end_idx + 1 + usize::from(matches!(bytes.get(end_idx + 1), Some(b'+' | b'-')));
        let after = digits_from(signed);
        if bytes
            .get(signed..after)
            .is_some_and(|exponent| exponent.iter().any(u8::is_ascii_digit))
        {
            end_idx = after;
            notation = Notation::Float;
        }
    }
    DecimalEnd {
        end: DigitsEnd(end_idx),
        notation,
    }
}

/// Write one root at a time, finishing its requested suffix before the next embed.
pub(in super::super) trait SourceStreamServicePort {
    /// Emit the outer Rust file including leading trivia.
    fn stream_file(&mut self, whole: LexemeText<'_>);
}

impl<I: Instruments, T: TreeRead, D: Decoded> SourceStreamServicePort
    for RustPassesReader<'_, I, T, D>
{
    fn stream_file(&mut self, whole: LexemeText<'_>) {
        let mark = self.instruments.enter(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(RustPassesReader.stream_file)
        )));
        let text = whole.0.strip_prefix(BOM).unwrap_or(whole.0);
        let root = self
            .parse(
                LexemeText(text),
                &TopEntryPoint::SourceFile,
                Count::from(whole.0.len() - text.len()),
            )
            .events;
        self.segment(Cow::Owned(root), whole, Offset::from(0), None);
        self.instruments.leave(mark, &[]);
    }
}

impl<I: Instruments, T: TreeRead, D: Decoded> SegmentServicePort for RustPassesReader<'_, I, T, D> {
    fn segment(
        &mut self,
        events: Cow<'_, [Event]>,
        whole: LexemeText<'_>,
        base: Offset,
        host: Option<Position>,
    ) {
        let (Some(root), Some(last)) = (events.first(), events.last()) else {
            return;
        };
        let relative = |event: &Event| u32::from(event.offset) - u32::from(root.offset);
        let start = usize::try_from(u32::from(base)).unwrap_or(usize::MAX);
        let length = usize::try_from(relative(last)).unwrap_or(usize::MAX);
        let Some(text) = whole.0.get(start..start.saturating_add(length)) else {
            return;
        };
        let demand = self.writer.token_demand();
        let first = match host {
            None => Position::from(0),
            Some(host) => {
                self.writer
                    .embed(
                        host,
                        EmbeddedText {
                            text: NameText::from(text),
                            mapping: EmbeddedMapping::Exact(base),
                        },
                    )
                    .0
            }
        };
        self.writer.defer_tokens();
        let mut next = u32::from(first);
        self.scratch.stack.clear();
        for (index, event) in events.iter().enumerate() {
            let from = relative(event);
            match event.step {
                Step::Enter(kind) => {
                    let at = Position::from(next);
                    let mapped = schemas::kind_of(kind);
                    self.writer.enter_node(
                        syntax_types::kind_bits(mapped),
                        FieldCode::NO_FIELD,
                        Offset::from(from),
                    );
                    if kind == SyntaxKind::MACRO_CALL
                        && let Some(rest) = events.get(index..)
                        && let Some(call) =
                            arguments::invocation(rest, at, Offset::from(u32::from(base) + from))
                        && let Some(name) = arguments::slice(whole, call.name)
                        && !self.opaque.0.contains(&name.0)
                    {
                        self.scratch.pending.push_back(call);
                    }
                    self.scratch.stack.push(Frame {
                        at,
                        kind: mapped,
                        next: ChildOrdinal::from(0),
                    });
                    next += 1;
                }
                Step::Exit => {
                    let _closed = self.scratch.stack.pop();
                    self.writer.leave_node(Offset::from(from));
                }
                Step::Token(kind) => {
                    let Some(parent) = self.scratch.stack.last() else {
                        continue;
                    };
                    if self.fields == FieldRequest::Wanted
                        && matches!(
                            (parent.kind, kind),
                            (Kind::Node(Node::IfExpr), SyntaxKind::ELSE_KW)
                                | (Kind::Node(Node::Impl), SyntaxKind::FOR_KW)
                                | (
                                    Kind::Node(Node::RangeExpr | Node::RangePat),
                                    SyntaxKind::DOT2 | SyntaxKind::DOT2EQ
                                )
                        )
                    {
                        self.scratch.boundaries.push(FieldBoundary {
                            parent: parent.at,
                            next: Position::from(next),
                        });
                    }
                    if demand == TokenDemand::WithTokens
                        && parent.kind == Kind::Node(Node::Literal)
                        && matches!(kind, SyntaxKind::INT_NUMBER | SyntaxKind::FLOAT_NUMBER)
                        && let Some(end) = events.get(index + 1)
                        && let (Ok(lo), Ok(hi)) =
                            (usize::try_from(from), usize::try_from(relative(end)))
                        && let Some(raw) = text.get(lo..hi)
                        && let Some(literal) = decoded(LexemeText(raw))
                    {
                        self.number(literal);
                    }
                }
            }
        }
        if demand == TokenDemand::WithTokens {
            // Consume the outer stream before allocating the mixed columns.
            match events {
                Cow::Owned(stream) => self.tokens(stream.into_iter(), first),
                Cow::Borrowed(stream) => self.tokens(stream.iter().copied(), first),
            }
        }
    }

    fn tokens(&mut self, events: impl Iterator<Item = Event>, first: Position) {
        let tokens = projections(events, first, &mut self.scratch.stack);
        let _mixed = self.writer.materialize_tokens(tokens);
    }

    fn number(&mut self, literal: DecodedNumber<'_>) {
        match literal.value {
            NumberValue::Integer(value) => {
                self.writer
                    .node_property(NUMERIC_KIND, NameText::from(INTEGER_NUMBER));
                let formatted = self
                    .writer
                    .node_property_fmt(NUMERIC_VALUE, format_args!("{}", value.0));
                debug_assert!(formatted.is_ok(), "write numeric value into a string");
            }
            NumberValue::Float(bits) => {
                self.writer
                    .node_property(NUMERIC_KIND, NameText::from(FLOAT_NUMBER));
                self.writer.node_property(
                    NUMERIC_VALUE,
                    self.decoded
                        .binary64_text(bits, &mut FloatBuffer::default()),
                );
            }
        }
        if let Some(suffix) = literal.suffix {
            self.writer.node_property(NUMERIC_SUFFIX, suffix);
        }
    }
}

/// Replay the same events, counting both nodes and tokens for sibling ordinals.
fn projections<'a>(
    events: impl Iterator<Item = Event> + 'a,
    first: Position,
    stack: &'a mut Vec<Frame>,
) -> impl Iterator<Item = TokenProjection<'static>> + 'a {
    stack.clear();
    let mut events = events.peekable();
    let origin = events.peek().map_or(0, |event| u32::from(event.offset));
    let mut next = u32::from(first);
    std::iter::from_fn(move || {
        loop {
            let event = events.next()?;
            if event.step == Step::Exit {
                let _closed = stack.pop();
                continue;
            }
            let parent = stack.last_mut().map(|frame| {
                let ordinal = frame.next;
                frame.next = ChildOrdinal::from(u32::from(ordinal) + 1);
                (frame.at, ordinal)
            });
            match event.step {
                Step::Enter(kind) => {
                    stack.push(Frame {
                        at: Position::from(next),
                        kind: schemas::kind_of(kind),
                        next: ChildOrdinal::from(0),
                    });
                    next += 1;
                }
                Step::Token(kind) => {
                    let following = events.peek()?;
                    let (parent, ordinal) = parent?;
                    return Some(TokenProjection {
                        parent,
                        ordinal,
                        kind: syntax_types::kind_bits(schemas::kind_of(kind)),
                        field: FieldCode::NO_FIELD,
                        span: ByteSpan {
                            start: Offset::from(u32::from(event.offset) - origin),
                            end: Offset::from(u32::from(following.offset) - origin),
                        },
                        text: TokenText::AsWritten,
                    });
                }
                Step::Exit => {}
            }
        }
    })
}

/// Serialize the grammar's expression events directly. Grouping is transparent,
/// but call delimiters, token boundaries and nesting remain significant.
pub(in super::super) fn expression_key(input: LexemeText<'_>) -> Option<SyntaxValue> {
    let lexed = LexedStr::new(Edition::CURRENT, input.0);
    if lexed.errors().next().is_some() {
        return None;
    }
    let output = TopEntryPoint::Expr.parse(&lexed.to_input(Edition::CURRENT));
    let mut key = String::with_capacity(input.0.len());
    let mut stack = Vec::new();
    let mut valid = true;
    let complete = lexed.intersperse_trivia(&output, &mut |step| match step {
        StrStep::Error { .. } => valid = false,
        StrStep::Enter { kind } => {
            stack.push(kind);
            if kind != SyntaxKind::PAREN_EXPR {
                key.push('(');
            }
        }
        StrStep::Exit => {
            if stack.pop() != Some(SyntaxKind::PAREN_EXPR) {
                key.push(')');
            }
        }
        StrStep::Token { kind, text } => {
            if kind.is_trivia()
                || (matches!(kind, SyntaxKind::L_PAREN | SyntaxKind::R_PAREN)
                    && stack.last() == Some(&SyntaxKind::PAREN_EXPR))
            {
                return;
            }
            if matches!(kind, SyntaxKind::INT_NUMBER | SyntaxKind::FLOAT_NUMBER)
                && let Some(number) = decoded(LexemeText(text))
            {
                match number.value {
                    NumberValue::Integer(value) => key.push_str(&value.0.to_string()),
                    NumberValue::Float(bits) => {
                        key.push('f');
                        key.push_str(&u64::from(bits).to_string());
                    }
                }
            } else {
                key.push_str(text);
            }
            key.push('\0');
        }
    });
    (complete && valid && stack.is_empty()).then_some(SyntaxValue::Text(key))
}
