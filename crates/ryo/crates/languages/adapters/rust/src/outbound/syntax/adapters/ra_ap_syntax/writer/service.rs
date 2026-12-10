//! The adapter's writing of the parser's steps into the element table: a node entered and left, a token with the value it stands
//! for, and what the parser could not read.

use super::super::constants::{CRLF, LF};
use super::super::schemas::kind_of;
use super::super::types::{Cursor, DecodedString, RustText, Step, StringLiteral};
use crate::domain::numeric_literals::constants::{
    FLOAT_NUMBER, INTEGER_NUMBER, NUMERIC_KIND, NUMERIC_SUFFIX, NUMERIC_VALUE,
};
use crate::domain::numeric_literals::interface::NumericLiterals as _;
use crate::domain::numeric_literals::service::NumericLiteralsService;
use crate::domain::numeric_literals::types::NumberValue;
use crate::domain::syntax::service::kind_bits;
use crate::domain::syntax::types::TokenText;
use crate::outbound::syntax::types::Output;
use ra_ap_syntax::SyntaxKind;
use rustc_literal_escaper::unescape_str;
use ryo_language::{
    Builders as _, BuildersService, Decoded as _, DecodedService, ExpansionId, ExpansionMarks as _,
    ExpansionMarksService, Flag, FloatBuffer, KindBits, NameText, Offset, Position, PropertyId,
    ReportText, TableBuilder,
};

impl Output for TableBuilder<'_> {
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

/// The value a string literal stands for, with its escapes resolved; nothing where an escape is wrong.
fn decoded(literal: StringLiteral<'_>) -> Option<DecodedString> {
    let literal = literal.0;
    if let Some(raw) = literal.strip_prefix('r') {
        let hashes = raw.len() - raw.trim_start_matches('#').len();
        let inner = raw.get(hashes + 1..raw.len().checked_sub(hashes + 1)?)?;
        return Some(DecodedString(inner.replace(CRLF, LF)));
    }
    let inner = literal.strip_prefix('"')?.strip_suffix('"')?;
    let mut value = String::with_capacity(inner.len());
    let mut wrong = false;
    unescape_str(inner, |_, character| match character {
        Ok(each) => value.push(each),
        Err(_) => wrong = true,
    });
    (!wrong).then_some(DecodedString(value))
}

/// Writes what the numeric literal `written` stands for as properties of the open literal node.
fn numeric(builder: &mut impl Output, written: TokenText<'_>) {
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
            let value = (*kind == SyntaxKind::STRING && builder.string_values() == Flag::Raised)
                .then(|| {
                    let written = text.0.get(from..to)?;
                    decoded(StringLiteral(written))
                })
                .flatten();
            builder.token(
                kind_bits(kind_of(*kind)),
                cursor.position,
                end,
                value.as_ref().map(|item| NameText::from(item.0.as_str())),
            );
            if cursor.literal == Flag::Raised
                && matches!(kind, SyntaxKind::INT_NUMBER | SyntaxKind::FLOAT_NUMBER)
                && builder.numeric_values() == Flag::Raised
                && let Some(written) = text.0.get(from..to)
            {
                numeric(builder, TokenText(written));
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
