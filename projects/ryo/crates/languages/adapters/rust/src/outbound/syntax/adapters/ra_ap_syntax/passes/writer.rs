//! The adapter's writing of the parser's steps into an [`OutputServicePort`] sink: a node entered and left,
//! a token with the value it stands for, and what the parser could not read.

use super::super::schemas;
use super::super::types::Cursor;
use super::super::types::Expansion;
use super::super::types::HeldMacro;
use super::super::types::MacroName;
use super::super::types::Open;
use super::super::types::RustText;
use super::super::types::Step;
use super::super::types::StringLiteral;
use super::RustPassesReader;
use super::arguments;
use super::arguments::ArgumentStepServicePort;
use super::arguments::OutputServicePort;
use crate::domain::numeric_literals::constants::BASES;
use crate::domain::numeric_literals::constants::DECIMAL;
use crate::domain::numeric_literals::constants::F32_SUFFIX;
use crate::domain::numeric_literals::constants::F64_SUFFIX;
use crate::domain::numeric_literals::constants::INTEGER_SUFFIXES;
use crate::domain::numeric_literals::types::DecimalEnd;
use crate::domain::numeric_literals::types::DecodedNumber;
use crate::domain::numeric_literals::types::DigitsEnd;
use crate::domain::numeric_literals::types::IntegerValue;
use crate::domain::numeric_literals::types::Notation;
use crate::domain::numeric_literals::types::NumberValue;
use crate::domain::numeric_literals::types::Radix;
use crate::domain::syntax::types as syntax_types;
use crate::domain::syntax::types::LexemeText;

use ra_ap_parser::LexedStr;
use ra_ap_parser::TopEntryPoint;
use ra_ap_syntax::Edition;
use ra_ap_syntax::SyntaxKind;
use ryo_language::Count;
use ryo_language::Flag;
use ryo_language::Instruments;
use ryo_language::NameText;
use ryo_language::Offset;
use ryo_language::PointName;
use ryo_language::Position;
use ryo_language::ReportText;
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

/// Writes `step` into the table at the cursor, advancing the cursor past each token.
trait EmitServicePort {
    /// Append one parser event and advance its cursor.
    fn emit(&mut self, text: RustText<'_>, step: &Step, cursor: &mut Cursor);
}
impl<B: OutputServicePort> EmitServicePort for B {
    /// Append one parser event and advance its cursor.
    fn emit(&mut self, text: RustText<'_>, step: &Step, cursor: &mut Cursor) {
        match step {
            Step::Enter(kind) => {
                cursor.next = Position::from(u32::from(cursor.next).saturating_add(1));
                cursor.literal = if *kind == SyntaxKind::LITERAL {
                    Flag::Raised
                } else {
                    Flag::Lowered
                };
                self.enter(
                    syntax_types::kind_bits(schemas::kind_of(*kind)),
                    cursor.position,
                );
            }
            Step::Token(kind, length) => {
                let end = Offset::from(
                    u32::from(cursor.position)
                        .saturating_add(u32::try_from(usize::from(*length)).unwrap_or(u32::MAX)),
                );
                if self.token_demand() == TokenDemand::NodesOnly {
                    cursor.position = end;
                    return;
                }
                cursor.next = Position::from(u32::from(cursor.next).saturating_add(1));
                let from = usize::try_from(u32::from(cursor.position)).unwrap_or(usize::MAX);
                let to = usize::try_from(u32::from(end)).unwrap_or(usize::MAX);
                let bits = syntax_types::kind_bits(schemas::kind_of(*kind));
                if *kind == SyntaxKind::STRING
                    && let Some(written) = text.0.get(from..to)
                {
                    self.token(bits, cursor.position, end, Some(StringLiteral(written)));
                } else {
                    self.token(bits, cursor.position, end, None);
                }
                if cursor.literal == Flag::Raised
                    && matches!(kind, SyntaxKind::INT_NUMBER | SyntaxKind::FLOAT_NUMBER)
                    && let Some(written) = text.0.get(from..to)
                    && let Some(literal) = decoded(LexemeText(written))
                {
                    self.numeric(literal);
                }
                cursor.position = end;
            }
            Step::Exit => {
                cursor.literal = Flag::Lowered;
                self.leave(cursor.position);
            }
            Step::Error(message, at) => {
                self.diagnostic(ReportText::from(message.0.as_ref()), *at, *at);
            }
        }
    }
}
impl<I, B: OutputServicePort> ArgumentStepServicePort for RustPassesReader<'_, I, B> {
    fn feed(&mut self, text: RustText<'_>, step: &Step) {
        let walker = &mut self.walker;
        let builder = &mut *self.builder;
        let cursor = &mut self.cursor;
        if let Some(each) = walker.held.as_mut() {
            let from = cursor.position;
            builder.emit(text, step, cursor);
            match *step {
                Step::Token(kind, _) if usize::from(each.depth) == 1 => {
                    if from == each.start {
                        each.opening = Some(kind);
                    }
                    each.closing = Some(kind);
                }
                Step::Token(..) | Step::Error(..) => {}
                Step::Enter(_) => {
                    each.depth = Count::from(usize::from(each.depth).saturating_add(1));
                    each.closing = None;
                }
                Step::Exit => {
                    each.depth = Count::from(usize::from(each.depth).saturating_sub(1));
                }
            }
            if usize::from(each.depth) == 0
                && let Some(done) = walker.held.take()
            {
                walker.open.truncate(walker.open.len().saturating_sub(1));
                if let Some(arguments) = arguments::called(
                    &done,
                    walker.opaque,
                    &mut walker.buffer,
                    text,
                    cursor.position,
                ) && !arguments.is_empty()
                {
                    walker.found.push(Expansion {
                        host: done.host,
                        arguments,
                    });
                }
            }
            return;
        }
        match step {
            Step::Token(SyntaxKind::IDENT, length) => {
                walker.name_from = cursor.position;
                walker.name_to = arguments::offset(Count::from(
                    usize::from(arguments::index(cursor.position))
                        .saturating_add(usize::from(*length)),
                ));
                walker.armed = Flag::Lowered;
            }
            Step::Token(SyntaxKind::BANG, _) => {
                let call = walker
                    .open
                    .last()
                    .is_some_and(|each| each.kind == SyntaxKind::MACRO_CALL);
                walker.armed = if call { Flag::Raised } else { Flag::Lowered };
            }
            Step::Token(SyntaxKind::WHITESPACE | SyntaxKind::COMMENT, _) | Step::Exit => {}
            Step::Enter(SyntaxKind::TOKEN_TREE) if walker.armed == Flag::Raised => {
                walker.armed = Flag::Lowered;
                let name = text.0.get(
                    usize::from(arguments::index(walker.name_from))
                        ..usize::from(arguments::index(walker.name_to)),
                );
                walker.held = Some(HeldMacro {
                    // A missing spelling still permits the generic argument grammar,
                    // but cannot select a named built-in such as vec! or matches!.
                    name: match name {
                        Some(spelling) => MacroName(spelling.into()),
                        None => MacroName::default(),
                    },
                    host: walker
                        .open
                        .last()
                        .map_or(Position::from(0_u32), |each| each.at),
                    start: cursor.position,
                    depth: Count::from(1_usize),
                    opening: None,
                    closing: None,
                });
                walker.open.push(Open {
                    at: cursor.next,
                    kind: SyntaxKind::TOKEN_TREE,
                });
                builder.emit(text, step, cursor);
                return;
            }
            Step::Enter(_) | Step::Token(..) | Step::Error(..) => walker.armed = Flag::Lowered,
        }
        match step {
            Step::Enter(kind) => walker.open.push(Open {
                at: cursor.next,
                kind: *kind,
            }),
            Step::Exit => walker.open.truncate(walker.open.len().saturating_sub(1)),
            Step::Token(..) | Step::Error(..) => {}
        }
        builder.emit(text, step, cursor);
    }
}

/// Stream source-file steps, diagnostics and trivia directly into the output.
pub(in super::super) trait SourceStreamServicePort {
    /// Stream source-file steps, diagnostics and trivia directly into the output.
    fn stream_file(&mut self, whole: RustText<'_>);
}

impl<I: Instruments, B: OutputServicePort> SourceStreamServicePort for RustPassesReader<'_, I, B> {
    fn stream_file(&mut self, whole: RustText<'_>) {
        let mark = self.instruments.enter(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(RustPassesReader.stream_file)
        )));
        let (bom_len, lex_source) = whole
            .0
            .strip_prefix('\u{FEFF}')
            .map_or((0_usize, whole.0), |rest| ('\u{FEFF}'.len_utf8(), rest));
        {
            let lexed = LexedStr::new(Edition::CURRENT, lex_source);
            let output = {
                let input = lexed.to_input(Edition::CURRENT);
                TopEntryPoint::SourceFile.parse(&input)
            };
            for (error, message) in lexed.errors() {
                let range = lexed.text_range(error);
                self.builder.diagnostic(
                    ReportText::from(message),
                    arguments::offset(Count::from(range.start.saturating_add(bom_len))),
                    arguments::offset(Count::from(range.end.saturating_add(bom_len))),
                );
            }
            let mut pending_bom = bom_len;
            let _: bool = lexed.intersperse_trivia(&output, &mut |step| {
                let shifted = match schemas::step_of(step) {
                    Step::Error(msg, pos) if bom_len > 0 => Step::Error(
                        msg,
                        Offset::from(
                            u32::from(pos)
                                .saturating_add(u32::try_from(bom_len).unwrap_or(u32::MAX)),
                        ),
                    ),
                    other @ (Step::Enter(_) | Step::Token(..) | Step::Exit | Step::Error(..)) => {
                        other
                    }
                };
                self.feed(whole, &shifted);
                if pending_bom > 0 && matches!(shifted, Step::Enter(SyntaxKind::SOURCE_FILE)) {
                    let bom_step = Step::Token(SyntaxKind::WHITESPACE, Count::from(pending_bom));
                    pending_bom = 0;
                    self.feed(whole, &bom_step);
                }
            });
        }

        self.instruments.leave(mark, &[]);
    }
}
