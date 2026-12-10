//! The adapter's writing of the parser's steps into the element table: a node entered and left, a token with the value it stands
//! for, and what the parser could not read.

use super::super::constants::{CRLF, LF};
use super::super::schemas::kind_of;
use super::super::types::{Cursor, RustText, Step, StringLiteral};
use crate::domain::numeric_literals::constants::{
    FLOAT_NUMBER, INTEGER_NUMBER, NUMERIC_KIND, NUMERIC_SUFFIX, NUMERIC_VALUE,
};
use crate::domain::numeric_literals::interface::NumericLiterals as _;
use crate::domain::numeric_literals::service::NumericLiteralsService;
use crate::domain::numeric_literals::types::NumberValue;
use crate::domain::syntax::service::kind_bits;
use crate::domain::syntax::types::LexemeText;
use crate::outbound::syntax::interface::Output;
use crate::outbound::syntax::types::TapeTexts;
use ra_ap_syntax::SyntaxKind;
use rustc_literal_escaper::unescape_str;
use ryo_language::{
    Builders as _, BuildersService, Decoded as _, DecodedService, ExpansionId, ExpansionMarks as _,
    ExpansionMarksService, Flag, FloatBuffer, KindBits, NameText, Offset, Position, PropertyId,
    ReportText, TableBuilder,
};

impl Output for TableBuilder<'_> {
    fn string_values(&self) -> Flag {
        Flag::Raised
    }

    fn numeric_values(&self) -> Flag {
        Flag::Raised
    }

    fn enter(&mut self, kind: KindBits, start: Offset) {
        BuildersService.enter_node(self, kind, start);
    }

    fn leave(&mut self, end: Offset) {
        BuildersService.leave_node(self, end);
    }

    fn token(&mut self, kind: KindBits, start: Offset, end: Offset, decoded: Option<NameText<'_>>) {
        match decoded {
            Some(value) => BuildersService.decoded_token(self, kind, start, end, value),
            None => BuildersService.token(self, kind, start, end),
        }
    }

    fn token_decoded_with(
        &mut self,
        kind: KindBits,
        start: Offset,
        end: Offset,
        write: impl FnOnce(&mut TapeTexts) -> Flag,
    ) {
        let mut scratch = TapeTexts::default();
        let ok = write(&mut scratch);
        let decoded = (ok == Flag::Raised).then_some(NameText::from(scratch.0.as_str()));
        self.token(kind, start, end, decoded);
    }

    fn property(&mut self, key: PropertyId, value: NameText<'_>) {
        BuildersService.node_property(self, key, value);
    }

    fn formatted(&mut self, key: PropertyId, value: std::fmt::Arguments<'_>) -> std::fmt::Result {
        BuildersService.node_property_fmt(self, key, value)
    }

    fn diagnostic(&mut self, message: ReportText<'_>, start: Offset, end: Offset) {
        BuildersService.diagnose(self, message, start, end);
    }

    fn adopt(&mut self, host: Position) {
        ExpansionMarksService.adopt(self, host);
    }

    fn origin(&mut self, at: Position, host: Position, expansion: ExpansionId) {
        ExpansionMarksService.mark_expansion(self, at, host, expansion);
    }

    fn release(&mut self) {
        ExpansionMarksService.release(self);
    }
}

/// Emits a string literal token, borrowing directly when no escape or CRLF normalization is
/// needed and otherwise decoding into the builder's reusable scratch buffer.
fn emit_string_token(
    builder: &mut impl Output,
    kind: KindBits,
    start: Offset,
    end: Offset,
    literal: StringLiteral<'_>,
) {
    let raw_literal = literal.0;
    if let Some(raw) = raw_literal.strip_prefix('r') {
        let hashes = raw.len() - raw.trim_start_matches('#').len();
        let Some(inner) = raw
            .len()
            .checked_sub(hashes + 1)
            .and_then(|limit| raw.get(hashes + 1..limit))
        else {
            builder.token(kind, start, end, None);
            return;
        };
        if !inner.contains(CRLF) {
            builder.token(kind, start, end, Some(NameText::from(inner)));
            return;
        }
        builder.token_decoded_with(kind, start, end, |scratch: &mut TapeTexts| {
            let mut rest = inner;
            while let Some(idx) = rest.find(CRLF) {
                if let Some(before) = rest.get(..idx) {
                    scratch.0.push_str(before);
                }
                scratch.0.push_str(LF);
                rest = rest.get(idx + CRLF.len()..).unwrap_or_default();
            }
            scratch.0.push_str(rest);
            Flag::Raised
        });
        return;
    }
    let Some(inner) = raw_literal
        .strip_prefix('"')
        .and_then(|rest| rest.strip_suffix('"'))
    else {
        builder.token(kind, start, end, None);
        return;
    };
    if !inner.bytes().any(|byte| byte == b'\\' || byte == b'\r') {
        builder.token(kind, start, end, Some(NameText::from(inner)));
        return;
    }
    builder.token_decoded_with(kind, start, end, |scratch: &mut TapeTexts| {
        let mut wrong = false;
        unescape_str(inner, |_, character| match character {
            Ok(each) => scratch.0.push(each),
            Err(_) => wrong = true,
        });
        if wrong { Flag::Lowered } else { Flag::Raised }
    });
}

/// Writes what the numeric literal `written` stands for as properties of the open literal node.
fn numeric(builder: &mut impl Output, written: LexemeText<'_>) {
    let Some(literal) = NumericLiteralsService.decoded(written) else {
        return;
    };
    match literal.value {
        NumberValue::Integer(value) => {
            builder.property(NUMERIC_KIND, NameText::from(INTEGER_NUMBER));
            let formatted = builder.formatted(NUMERIC_VALUE, format_args!("{}", value.0));
            debug_assert!(formatted.is_ok(), "an integer formats without failure");
        }
        NumberValue::Float(bits) => {
            builder.property(NUMERIC_KIND, NameText::from(FLOAT_NUMBER));
            let mut buffer = FloatBuffer::default();
            let text = DecodedService.binary64_text(bits, &mut buffer);
            builder.property(NUMERIC_VALUE, text);
        }
    }
    if let Some(suffix) = literal.suffix {
        builder.property(NUMERIC_SUFFIX, suffix);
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
            builder.enter(kind_bits(kind_of(*kind)), cursor.position);
        }
        Step::Token(kind, length) => {
            cursor.next = Position::from(u32::from(cursor.next).saturating_add(1));
            let end = Offset::from(
                u32::from(cursor.position)
                    .saturating_add(u32::try_from(usize::from(*length)).unwrap_or(u32::MAX)),
            );
            let from = usize::try_from(u32::from(cursor.position)).unwrap_or(usize::MAX);
            let to = usize::try_from(u32::from(end)).unwrap_or(usize::MAX);
            let bits = kind_bits(kind_of(*kind));
            if *kind == SyntaxKind::STRING
                && builder.string_values() == Flag::Raised
                && let Some(written) = text.0.get(from..to)
            {
                emit_string_token(builder, bits, cursor.position, end, StringLiteral(written));
            } else {
                builder.token(bits, cursor.position, end, None);
            }
            if cursor.literal == Flag::Raised
                && matches!(kind, SyntaxKind::INT_NUMBER | SyntaxKind::FLOAT_NUMBER)
                && builder.numeric_values() == Flag::Raised
                && let Some(written) = text.0.get(from..to)
            {
                numeric(builder, LexemeText(written));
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
