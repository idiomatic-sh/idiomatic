//! Project one live syntax segment and its optional token suffix.
use super::super::constants::BOM;
use super::super::schemas;
use super::super::types::Frame;
use super::RustPassesReader;
use super::arguments::ParseServicePort as _;
use super::arguments::SegmentServicePort;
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
use ra_ap_syntax::{NodeOrToken, SyntaxNode, WalkEvent};
use ryo_language::Count;
use ryo_language::author::concepts::decoded::interface::DecodedServicePort as Decoded;
use ryo_language::author::concepts::decoded::types::FloatBuffer;
use ryo_language::{
    ByteSpan, ChildOrdinal, EmbeddedMapping, EmbeddedText, FieldCode, TokenProjection, TokenText,
    TreeReadServicePort as TreeRead,
};

use ra_ap_parser::TopEntryPoint;
use ra_ap_syntax::SyntaxKind;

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
            .root;
        self.segment(root, whole, Offset::from(0), None);
        self.instruments.leave(mark, &[]);
    }
}

impl<I: Instruments, T: TreeRead, D: Decoded> SegmentServicePort for RustPassesReader<'_, I, T, D> {
    fn segment(
        &mut self,
        root: SyntaxNode,
        text: LexemeText<'_>,
        base: Offset,
        host: Option<Position>,
    ) {
        let writer = &mut *self.writer;
        let demand = writer.token_demand();
        let range = root.text_range();
        let first = match host {
            None => Position::from(0),
            Some(host) => {
                writer
                    .embed(
                        host,
                        EmbeddedText {
                            text: NameText::from(text.0),
                            mapping: EmbeddedMapping::Exact(base),
                        },
                    )
                    .0
            }
        };
        writer.defer_tokens();
        let mut next = u32::from(first);
        for event in root.preorder() {
            match event {
                WalkEvent::Enter(node) => {
                    let from = node.text_range().start() - range.start();
                    self.writer.enter_node(
                        syntax_types::kind_bits(schemas::kind_of(node.kind())),
                        FieldCode::NO_FIELD,
                        Offset::from(u32::from(from)),
                    );
                    if node.kind() == SyntaxKind::MACRO_CALL
                        && let Some(call) = text.0.get(
                            usize::from(from)..usize::from(node.text_range().end() - range.start()),
                        )
                    {
                        self.discover(
                            &node,
                            LexemeText(call),
                            Position::from(next),
                            Offset::from(u32::from(base) + u32::from(from)),
                        );
                    }
                    if demand == TokenDemand::WithTokens
                        && node.kind() == SyntaxKind::LITERAL
                        && let Some(token) = node.first_token()
                        && matches!(
                            token.kind(),
                            SyntaxKind::INT_NUMBER | SyntaxKind::FLOAT_NUMBER
                        )
                        && let Some(literal) = decoded(LexemeText(token.text()))
                    {
                        match literal.value {
                            NumberValue::Integer(value) => {
                                self.writer
                                    .node_property(NUMERIC_KIND, NameText::from(INTEGER_NUMBER));
                                let formatted = self
                                    .writer
                                    .node_property_fmt(NUMERIC_VALUE, format_args!("{}", value.0));
                                debug_assert!(
                                    formatted.is_ok(),
                                    "write numeric value into a string"
                                );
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
                    next += 1;
                }
                WalkEvent::Leave(node) => self.writer.leave_node(Offset::from(u32::from(
                    node.text_range().end() - range.start(),
                ))),
            }
        }
        if demand == TokenDemand::WithTokens {
            let tokens = projections(root, first, &mut self.stack);
            let _mixed = self.writer.materialize_tokens(tokens);
        }
    }
}

/// The stack owns only the open green nodes. Rust-analyzer shares their immutable
/// subtrees, so projection needs no cursor allocation per node or token.
fn projections(
    root: SyntaxNode,
    first: Position,
    stack: &mut Vec<Frame>,
) -> impl Iterator<Item = TokenProjection<'static>> {
    stack.push(Frame {
        node: root.green().to_owned(),
        at: first,
        next: ChildOrdinal::from(0),
    });
    drop(root);
    let mut next = u32::from(first) + 1;
    let mut offset = 0_u32;
    std::iter::from_fn(move || {
        loop {
            let frame = stack.last_mut()?;
            let ordinal = frame.next;
            let Some(child) = frame
                .node
                .children()
                .nth(usize::try_from(u32::from(ordinal)).unwrap_or(usize::MAX))
            else {
                let _closed = stack.pop();
                continue;
            };
            frame.next = ChildOrdinal::from(u32::from(ordinal) + 1);
            match child {
                NodeOrToken::Node(inner) => {
                    let node = inner.to_owned();
                    stack.push(Frame {
                        node,
                        at: Position::from(next),
                        next: ChildOrdinal::from(0),
                    });
                    next += 1;
                }
                NodeOrToken::Token(token) => {
                    let start = offset;
                    offset += u32::from(token.text_len());
                    return Some(TokenProjection {
                        parent: frame.at,
                        ordinal,
                        kind: syntax_types::kind_bits(schemas::kind_of(SyntaxKind::from(
                            token.kind().0,
                        ))),
                        field: FieldCode::NO_FIELD,
                        span: ByteSpan {
                            start: Offset::from(start),
                            end: Offset::from(offset),
                        },
                        text: TokenText::AsWritten,
                    });
                }
            }
        }
    })
}
