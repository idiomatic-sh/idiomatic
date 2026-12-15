//! The adapter's writing of the parser's steps into an [`Output`] sink: a node entered and left,
//! a token with the value it stands for, and what the parser could not read.
use super::super::arguments::service as arguments;
use super::super::arguments::service::{ArgumentStep, Output};
use super::super::constants::{CRLF, LF};
use super::super::schemas;
use super::super::types::{
    Cursor, Expansion, HeldMacro, MacroName, Open, RustPasses, RustText, Step, StringLiteral,
    Walker,
};
use crate::domain::numeric_literals::constants::{
    BASES, DECIMAL, F32_SUFFIX, F64_SUFFIX, INTEGER_SUFFIXES,
};
use crate::domain::numeric_literals::types::{
    DecimalEnd, DecodedNumber, DigitsEnd, IntegerValue, Notation, NumberValue, Radix,
};
use crate::domain::syntax::types as syntax_types;
use crate::domain::syntax::types::{LexemeText, TapeTexts};
use ra_ap_parser::{LexedStr, TopEntryPoint};
use ra_ap_syntax::{Edition, SyntaxKind};
use ryo_language::{
    Count, Flag, FloatBits, Instruments, NameText, Offset, PointName, Position, ReportText,
};
use std::borrow::Cow;

/// Borrow a plain literal or decode escapes and CRLF into the parser's reusable buffer.
pub(in super::super) fn decoded_string<'a>(
    literal: StringLiteral<'a>,
    scratch: &'a mut TapeTexts,
) -> Option<NameText<'a>> {
    let raw_literal = literal.0;
    if let Some(raw) = raw_literal.strip_prefix('r') {
        let hashes = raw.len() - raw.trim_start_matches('#').len();
        let inner = raw.get(hashes + 1..raw.len().checked_sub(hashes + 1)?)?;
        if !inner.contains(CRLF) {
            return Some(NameText::from(inner));
        }
        scratch.0.clear();
        let mut rest = inner;
        while let Some(idx) = rest.find(CRLF) {
            if let Some(before) = rest.get(..idx) {
                scratch.0.push_str(before);
            }
            scratch.0.push_str(LF);
            rest = rest.get(idx + CRLF.len()..).unwrap_or_default();
        }
        scratch.0.push_str(rest);
        return Some(NameText::from(scratch.0.as_str()));
    }
    let inner = raw_literal.strip_prefix('"')?.strip_suffix('"')?;
    if !inner.bytes().any(|byte| byte == b'\\' || byte == b'\r') {
        return Some(NameText::from(inner));
    }
    scratch.0.clear();
    let mut wrong = false;
    rustc_literal_escaper::unescape_str(inner, |_, character| match character {
        Ok(each) => scratch.0.push(each),
        Err(_) => wrong = true,
    });
    (!wrong).then_some(NameText::from(scratch.0.as_str()))
}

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
pub(in super::super) fn emit(
    builder: &mut impl Output,
    text: RustText<'_>,
    step: &Step,
    cursor: &mut Cursor,
) {
    match step {
        Step::Enter(kind) => {
            cursor.next = Position::from(u32::from(cursor.next).saturating_add(1));
            cursor.literal = if *kind == SyntaxKind::LITERAL {
                Flag::Raised
            } else {
                Flag::Lowered
            };
            builder.enter(
                syntax_types::kind_bits(schemas::kind_of(*kind)),
                cursor.position,
            );
        }
        Step::Token(kind, length) => {
            cursor.next = Position::from(u32::from(cursor.next).saturating_add(1));
            let end = Offset::from(
                u32::from(cursor.position)
                    .saturating_add(u32::try_from(usize::from(*length)).unwrap_or(u32::MAX)),
            );
            let from = usize::try_from(u32::from(cursor.position)).unwrap_or(usize::MAX);
            let to = usize::try_from(u32::from(end)).unwrap_or(usize::MAX);
            let bits = syntax_types::kind_bits(schemas::kind_of(*kind));
            if *kind == SyntaxKind::STRING
                && let Some(written) = text.0.get(from..to)
            {
                builder.token(bits, cursor.position, end, Some(StringLiteral(written)));
            } else {
                builder.token(bits, cursor.position, end, None);
            }
            if cursor.literal == Flag::Raised
                && matches!(kind, SyntaxKind::INT_NUMBER | SyntaxKind::FLOAT_NUMBER)
                && let Some(written) = text.0.get(from..to)
                && let Some(literal) = decoded(LexemeText(written))
            {
                builder.numeric(literal);
            }
            cursor.position = end;
        }
        Step::Exit => {
            cursor.literal = Flag::Lowered;
            builder.leave(cursor.position);
        }
        Step::Error(message, at) => {
            builder.diagnostic(ReportText::from(message.0.as_ref()), *at, *at);
        }
    }
}

impl ArgumentStep for Walker {
    fn feed(
        &mut self,
        builder: &mut impl Output,
        text: RustText<'_>,
        step: &Step,
        cursor: &mut Cursor,
    ) {
        if let Some(each) = self.held.as_mut() {
            let from = cursor.position;
            emit(builder, text, step, cursor);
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
                && let Some(done) = self.held.take()
            {
                self.open.truncate(self.open.len().saturating_sub(1));
                if let Some(arguments) = arguments::called(&done, self, text, cursor.position)
                    && !arguments.is_empty()
                {
                    self.found.push(Expansion {
                        host: done.host,
                        arguments,
                    });
                }
            }
            return;
        }
        match step {
            Step::Token(SyntaxKind::IDENT, length) => {
                self.name_from = cursor.position;
                self.name_to = arguments::offset(Count::from(
                    usize::from(arguments::index(cursor.position))
                        .saturating_add(usize::from(*length)),
                ));
                self.armed = Flag::Lowered;
            }
            Step::Token(SyntaxKind::BANG, _) => {
                let call = self
                    .open
                    .last()
                    .is_some_and(|each| each.kind == SyntaxKind::MACRO_CALL);
                self.armed = if call { Flag::Raised } else { Flag::Lowered };
            }
            Step::Token(SyntaxKind::WHITESPACE | SyntaxKind::COMMENT, _) | Step::Exit => {}
            Step::Enter(SyntaxKind::TOKEN_TREE) if self.armed == Flag::Raised => {
                self.armed = Flag::Lowered;
                let name = text.0.get(
                    usize::from(arguments::index(self.name_from))
                        ..usize::from(arguments::index(self.name_to)),
                );
                self.held = Some(HeldMacro {
                    // A missing spelling still permits the generic argument grammar,
                    // but cannot select a named built-in such as vec! or matches!.
                    name: match name {
                        Some(spelling) => MacroName(spelling.into()),
                        None => MacroName::default(),
                    },
                    host: self
                        .open
                        .last()
                        .map_or(Position::from(0_u32), |each| each.at),
                    start: cursor.position,
                    depth: Count::from(1_usize),
                    opening: None,
                    closing: None,
                });
                self.open.push(Open {
                    at: cursor.next,
                    kind: SyntaxKind::TOKEN_TREE,
                });
                emit(builder, text, step, cursor);
                return;
            }
            Step::Enter(_) | Step::Token(..) | Step::Error(..) => self.armed = Flag::Lowered,
        }
        match step {
            Step::Enter(kind) => self.open.push(Open {
                at: cursor.next,
                kind: *kind,
            }),
            Step::Exit => self.open.truncate(self.open.len().saturating_sub(1)),
            Step::Token(..) | Step::Error(..) => {}
        }
        emit(builder, text, step, cursor);
    }
}

/// Stream source-file steps, diagnostics and trivia directly into the output.
pub(in super::super) trait SourceStream {
    /// Stream source-file steps, diagnostics and trivia directly into the output.
    fn stream_file(
        &self,
        whole: RustText<'_>,
        builder: &mut impl Output,
        walker: &mut Walker,
        cursor: &mut Cursor,
    );
}

impl<I: Instruments> SourceStream for RustPasses<I> {
    fn stream_file(
        &self,
        whole: RustText<'_>,
        builder: &mut impl Output,
        walker: &mut Walker,
        cursor: &mut Cursor,
    ) {
        let mark = self.instruments.enter(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(RustPasses.stream_file)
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
                builder.diagnostic(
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
                walker.feed(builder, whole, &shifted, cursor);
                if pending_bom > 0 && matches!(shifted, Step::Enter(SyntaxKind::SOURCE_FILE)) {
                    let bom_step = Step::Token(SyntaxKind::WHITESPACE, Count::from(pending_bom));
                    pending_bom = 0;
                    walker.feed(builder, whole, &bom_step, cursor);
                }
            });
        }

        self.instruments.leave(mark, &[]);
    }
}
