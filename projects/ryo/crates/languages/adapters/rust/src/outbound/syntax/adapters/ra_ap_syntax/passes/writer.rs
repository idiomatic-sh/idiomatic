//! Project one live syntax segment and its optional token suffix.
use super::super::constants::{BOM, ERROR_LEVELS, SILENT_LEVELS, WARN_LEVEL};
use super::super::schemas;
use super::super::types::{
    Event, FieldDemand, GrammarHeader, GrammarParent, GrammarSeparator, SegmentHost, Step,
};
use super::RustPassesReader;
use super::arguments;
use super::arguments::ParseServicePort as _;
use super::arguments::SegmentServicePort;
use crate::domain::fields::types::SiblingContext;
use crate::domain::labels::types::{Closing, Following, Precedence};
use crate::domain::nodes::types::Node;
use crate::domain::numeric_literals::constants::BASES;
use crate::domain::numeric_literals::constants::DECIMAL;
use crate::domain::numeric_literals::constants::F32_SUFFIX;
use crate::domain::numeric_literals::constants::F64_SUFFIX;
use crate::domain::numeric_literals::constants::INTEGER_SUFFIXES;
use crate::domain::numeric_literals::constants::{FLOAT_NUMBER, INTEGER_NUMBER};
use crate::domain::numeric_literals::constants::{I32_SUFFIX, U32_SUFFIX};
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
use crate::domain::syntax::types::{Directive, DirectiveName, Level};
use crate::domain::syntax::types::{FieldBoundary, Frame, Kind};
use ra_ap_syntax::{AstNode as _, SourceFile, ast::Attr};
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::errors::WalkError;
use ryo_language::connection::types::FieldRequest;
use ryo_language::walk::concepts::syntax_stream::schema::{RawComment, ScopedAnnotation};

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
use ryo_language::walk::concepts::syntax_stream::schema::{ExpressionKey, LiteralKey, SyntaxValue};

use ryo_language::Instruments;
use ryo_language::NameText;
use ryo_language::Offset;
use ryo_language::PointName;
use ryo_language::Position;

use ryo_language::TokenDemand;
use ryo_language::author::concepts::decoded::types::FloatBits;
use std::borrow::Cow;

/// Why a projected literal or expression cannot be materialized.
#[derive(Debug, Clone, Copy)]
pub(in super::super) enum LiteralFailure {
    /// Unknown numeric suffix.
    Suffix,
    /// Missing or unrepresentable digits.
    Digits,
    /// Incomplete expression parse.
    Syntax,
}
/// Decode one Rust numeric literal.
fn decoded(written: LexemeText<'_>) -> Result<DecodedNumber<'_>, LiteralFailure> {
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
            return Err(LiteralFailure::Suffix);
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
    Ok(DecodedNumber {
        value,
        suffix: (!suffix.is_empty()).then_some(NameText::from(suffix)),
    })
}

/// Decodes integer digits in `radix`, skipping `_`.
fn integer(digits: LexemeText<'_>, radix: Radix) -> Result<IntegerValue, LiteralFailure> {
    let mut value: u128 = 0;
    let mut counted = false;
    for character in digits.0.chars().filter(|character| *character != '_') {
        let digit = character.to_digit(radix.0).ok_or(LiteralFailure::Digits)?;
        value = value
            .checked_mul(u128::from(radix.0))
            .ok_or(LiteralFailure::Digits)?
            .checked_add(u128::from(digit))
            .ok_or(LiteralFailure::Digits)?;
        counted = true;
    }
    counted
        .then_some(IntegerValue(value))
        .ok_or(LiteralFailure::Digits)
}

/// Decodes decimal floating-point digits with optional `f32`/`f64` suffix into binary64 bits.
fn float(digits: LexemeText<'_>, suffix: LexemeText<'_>) -> Result<FloatBits, LiteralFailure> {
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
        text.parse::<f32>()
            .map(|value| FloatBits::from(f64::from(value).to_bits()))
            .map_err(|_error| LiteralFailure::Digits)
    } else if suffix.0.is_empty() || suffix.0 == F64_SUFFIX {
        text.parse::<f64>()
            .map(|value| FloatBits::from(value.to_bits()))
            .map_err(|_error| LiteralFailure::Digits)
    } else {
        Err(LiteralFailure::Suffix)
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
        self.segment(Cow::Owned(root), whole, Offset::from(0), SegmentHost::File);
        self.instruments.leave(mark, &[]);
    }
}

impl<I: Instruments, T: TreeRead, D: Decoded> SegmentServicePort for RustPassesReader<'_, I, T, D> {
    fn segment(
        &mut self,
        events: Cow<'_, [Event]>,
        whole: LexemeText<'_>,
        base: Offset,
        host: SegmentHost,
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
            SegmentHost::File => Position::from(0),
            SegmentHost::Macro(host) => {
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
                        && let Ok(call) =
                            arguments::invocation(rest, at, Offset::from(u32::from(base) + from))
                        && let Ok(name) = arguments::slice(whole, call.name)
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
                        && let Ok(literal) = decoded(LexemeText(raw))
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

/// Resolve a closed arithmetic operand at its own precision. A named operand
/// can supply a type, so only literal arithmetic has a numeric default here.
fn resolve_numbers(numbers: &mut [LiteralKey]) {
    let single = numbers
        .iter()
        .any(|number| matches!(number, LiteralKey::Single(_)));
    let integer = numbers
        .iter()
        .find_map(|number| match number {
            LiteralKey::Integer(name) => (!name.is_empty()).then_some(name.as_ref()),
            LiteralKey::Single(_) | LiteralKey::Double(_) | LiteralKey::Inferred(..) => None,
        })
        .map(Box::<str>::from);
    for number in numbers {
        match number {
            LiteralKey::Inferred(wide, narrow) => {
                *number = if single {
                    LiteralKey::Single(*narrow)
                } else {
                    LiteralKey::Double(*wide)
                };
            }
            LiteralKey::Integer(name) if name.is_empty() => {
                *name = Box::from(integer.as_deref().unwrap_or(I32_SUFFIX));
            }
            LiteralKey::Integer(_) | LiteralKey::Single(_) | LiteralKey::Double(_) => {}
        }
    }
}

/// Token shape under construction.
type ExpressionShape = String;
/// Record one literal, retaining both precisions until its enclosing operand closes.
fn numeric_key(
    text: LexemeText<'_>,
    key: &mut ExpressionShape,
) -> Result<LiteralKey, LiteralFailure> {
    let number = decoded(text)?;
    let suffix = number.suffix.map(<&str>::from);
    match number.value {
        NumberValue::Integer(value) => {
            key.push_str(&value.0.to_string());
            Ok(LiteralKey::Integer(
                suffix.map_or_else(Box::default, Box::from),
            ))
        }
        NumberValue::Float(bits) => {
            key.push('#');
            match suffix {
                Some(F32_SUFFIX) => Ok(LiteralKey::Single(bits.into())),
                Some(F64_SUFFIX) => Ok(LiteralKey::Double(bits.into())),
                None => Ok(LiteralKey::Inferred(
                    bits.into(),
                    float(text, LexemeText(F32_SUFFIX))?.into(),
                )),
                Some(_) => Err(LiteralFailure::Suffix),
            }
        }
    }
}

/// Reject malformed tokens before entering the expression grammar.
fn expression_tokens(input: LexemeText<'_>) -> Result<LexedStr<'_>, LiteralFailure> {
    let lexed = LexedStr::new(Edition::CURRENT, input.0);
    if lexed.errors().next().is_some() {
        return Err(LiteralFailure::Syntax);
    }
    Ok(lexed)
}

/// Serialize the grammar's expression events directly. Grouping is transparent,
/// but call delimiters, token boundaries and nesting remain significant.
pub(in super::super) fn expression_key(
    input: LexemeText<'_>,
) -> Result<SyntaxValue, LiteralFailure> {
    let lexed = expression_tokens(input)?;
    let output = TopEntryPoint::Expr.parse(&lexed.to_input(Edition::CURRENT));
    let mut key = String::with_capacity(input.0.len());
    let mut literals = Vec::new();
    let mut macro_depth = 0_u32;
    let mut stack = Vec::new();
    let mut cast_operand = None;
    let mut other_operands = 0_usize;
    let mut valid = true;
    let complete = lexed.intersperse_trivia(&output, &mut |step| match step {
        StrStep::Error { .. } => valid = false,
        StrStep::Enter { kind } => {
            macro_depth += u32::from(kind == SyntaxKind::TOKEN_TREE);
            if !matches!(
                kind,
                SyntaxKind::LITERAL
                    | SyntaxKind::PAREN_EXPR
                    | SyntaxKind::PREFIX_EXPR
                    | SyntaxKind::BIN_EXPR
            ) {
                other_operands += 1;
            }
            stack.push((kind, literals.len(), other_operands));
            if kind != SyntaxKind::PAREN_EXPR {
                key.push('(');
            }
        }
        StrStep::Exit => {
            let Some((kind, first, others)) = stack.pop() else {
                valid = false;
                return;
            };
            if matches!(kind, SyntaxKind::LITERAL | SyntaxKind::BIN_EXPR)
                && others == other_operands
                && matches!(
                    stack
                        .iter()
                        .rev()
                        .map(|frame| frame.0)
                        .find(|ancestor| !matches!(
                            ancestor,
                            SyntaxKind::PAREN_EXPR | SyntaxKind::PREFIX_EXPR
                        )),
                    Some(
                        SyntaxKind::CAST_EXPR | SyntaxKind::ARG_LIST | SyntaxKind::METHOD_CALL_EXPR
                    )
                )
                && let Some(numbers) = literals.get_mut(first..)
            {
                resolve_numbers(numbers);
            }
            macro_depth -= u32::from(kind == SyntaxKind::TOKEN_TREE);
            if kind != SyntaxKind::PAREN_EXPR {
                key.push(')');
            }
        }
        StrStep::Token { kind, text } => {
            if kind.is_trivia()
                || (matches!(kind, SyntaxKind::L_PAREN | SyntaxKind::R_PAREN)
                    && stack
                        .last()
                        .is_some_and(|frame| frame.0 == SyntaxKind::PAREN_EXPR))
            {
                return;
            }
            if matches!(kind, SyntaxKind::INT_NUMBER | SyntaxKind::FLOAT_NUMBER) && macro_depth == 0
            {
                if let Ok(number) = numeric_key(LexemeText(text), &mut key) {
                    literals.push(number);
                } else {
                    valid = false;
                }
            } else {
                // A cast to a 32-bit integer preserves the bits of either
                // signed or unsigned 32-bit operands, including complements.
                if let Some(first) = cast_operand.take()
                    && kind == SyntaxKind::IDENT
                    && matches!(text, I32_SUFFIX | U32_SUFFIX)
                    && let Some([LiteralKey::Integer(name)]) = literals.get_mut(first..)
                    && name.as_ref() == U32_SUFFIX
                {
                    *name = Box::from(I32_SUFFIX);
                }
                if kind == SyntaxKind::AS_KW
                    && let Some(&(SyntaxKind::CAST_EXPR, first, others)) = stack.last()
                    && others == other_operands
                {
                    cast_operand = Some(first);
                }
                key.push_str(text);
            }
            key.push('\0');
        }
    });
    (complete && valid && stack.is_empty())
        .then_some(SyntaxValue::Expression(ExpressionKey {
            shape: key.into_boxed_str(),
            literals: literals.into_boxed_slice(),
        }))
        .ok_or(LiteralFailure::Syntax)
}

/// Consume one grammar child and retain its contribution to subsequent roles.
#[inline]
pub(in super::super) fn child_context(parent: &mut GrammarParent, element: Kind) -> SiblingContext {
    let ordinal = u32::from(parent.next);
    let context = SiblingContext {
        prior: parent.prior,
        trees: parent.trees,
        closing: if ordinal + 1 == u32::from(parent.header.children) {
            Closing::Last
        } else {
            Closing::NotLast
        },
        separator: match parent.header.boundary {
            GrammarSeparator::Unseparated => Following::Unseparated,
            GrammarSeparator::At(position) if ordinal < u32::from(position) => Following::Before,
            GrammarSeparator::At(_) => Following::After,
        },
    };
    parent.next = (ordinal + 1).into();
    if element != Kind::Node(Node::Attr) {
        parent.prior = Precedence::Preceded;
    }
    if element == Kind::Node(Node::TokenTree) {
        parent.trees = Precedence::Preceded;
    }
    context
}

/// Byte length of the optional BOM excluded from the lexer input.
type PrefixLength = u32;
/// Stack depth and index of an annotation whose owner has yet to close.
type OpenScope = (usize, usize);

/// Retain only the annotation and its original owner range.
#[inline]
pub(in super::super) fn close_scope(
    stack: &mut Vec<GrammarParent>,
    scopes: &mut Vec<OpenScope>,
    annotations: &mut Vec<ScopedAnnotation>,
    cursor: Offset,
) -> Result<(), WalkError> {
    let closed = stack.pop().ok_or(WalkError::Library)?;
    while let Some(&(depth, index)) = scopes.last() {
        if depth != stack.len() + 1 {
            break;
        }
        let row: &mut ScopedAnnotation = annotations.get_mut(index).ok_or(WalkError::Library)?;
        row.owner.end = cursor;
        let _done = scopes.pop();
    }
    if closed.kind == Kind::Node(Node::Attr)
        && let Some(owner) = stack.last()
    {
        scopes.push((stack.len(), annotations.len()));
        annotations.push(ScopedAnnotation {
            span: ByteSpan {
                start: closed.start,
                end: cursor,
            },
            owner: ByteSpan {
                start: owner.start,
                end: cursor,
            },
        });
    }
    Ok(())
}

/// Decode only attributes in files with surviving candidates. Grammar scope
/// comes directly from the original visit.
pub(in super::super) fn directives(
    source: ByteSlice<'_>,
    annotations: &[ScopedAnnotation],
    result: &mut Vec<Directive>,
) {
    result.clear();
    let Ok(input) = std::str::from_utf8(source.into()) else {
        return;
    };
    for annotation in annotations {
        if let (Ok(start), Ok(end)) = (
            usize::try_from(u32::from(annotation.span.start)),
            usize::try_from(u32::from(annotation.span.end)),
        ) && let Some(text) = input.get(start..end)
            && (text.contains(WARN_LEVEL)
                || SILENT_LEVELS
                    .iter()
                    .chain(&ERROR_LEVELS)
                    .any(|name| text.contains(name)))
        {
            extract(LexemeText(text), annotation.owner, result);
        }
    }
}

/// Interpret a single attribute, never the surrounding file.
fn extract(text: LexemeText<'_>, span: ByteSpan, result: &mut Vec<Directive>) {
    let root = SourceFile::parse(text.0, Edition::CURRENT).tree();
    let Some(attr) = root.syntax().descendants().find_map(Attr::cast) else {
        return;
    };
    let Some((name, args)) = attr.as_simple_call() else {
        return;
    };
    let effect = if SILENT_LEVELS.contains(&name.as_str()) {
        Level::Silent
    } else if name == WARN_LEVEL {
        Level::Warn
    } else if ERROR_LEVELS.contains(&name.as_str()) {
        Level::Error
    } else {
        return;
    };
    let mut path = String::new();
    for item in args.syntax().children_with_tokens() {
        if item.kind().is_trivia() || item.kind() == SyntaxKind::L_PAREN {
            continue;
        }
        if matches!(item.kind(), SyntaxKind::COMMA | SyntaxKind::R_PAREN) {
            if !path.is_empty() {
                result.push(Directive {
                    span,
                    name: DirectiveName(std::mem::take(&mut path)),
                    effect,
                });
            }
        } else if matches!(
            item.kind(),
            SyntaxKind::IDENT | SyntaxKind::COLON | SyntaxKind::COLON2
        ) {
            path.push_str(&item.to_string());
        } else {
            break;
        }
    }
}

/// Preserve both complete and inner comment spans only on demand.
pub(in super::super) fn comments(
    lexed: &LexedStr<'_>,
    bom: PrefixLength,
    comments: &mut Vec<RawComment>,
) -> Result<(), WalkError> {
    for index in 0..lexed.len() {
        if lexed.kind(index) != SyntaxKind::COMMENT {
            continue;
        }
        let range = lexed.text_range(index);
        let start = bom + u32::try_from(range.start).map_err(|_error| WalkError::Library)?;
        let end = bom + u32::try_from(range.end).map_err(|_error| WalkError::Library)?;
        let text = lexed.text(index);
        let finish = if text.as_bytes().get(1) == Some(&b'*') {
            end - 2
        } else {
            end - u32::from(text.ends_with('\r'))
        };
        comments.push(RawComment {
            span: ByteSpan {
                start: start.into(),
                end: end.into(),
            },
            body: ByteSpan {
                start: (start + 2).into(),
                end: finish.into(),
            },
        });
    }
    Ok(())
}

/// Start a child list with independent grammar and delivery ordinals.
pub(in super::super) fn open_parent(
    start: Offset,
    element: Kind,
    header: GrammarHeader,
    fields: FieldDemand,
) -> GrammarParent {
    GrammarParent {
        start,
        fields,
        kind: element,
        ordinal: 0_u32.into(),
        significant: 0_u32.into(),
        next: 0_u32.into(),
        prior: Precedence::Alone,
        trees: Precedence::Alone,
        header,
    }
}
