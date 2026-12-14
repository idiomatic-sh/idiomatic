//! The adapter's writing of the parser's steps into an [`Output`] sink: a node entered and left,
//! a token with the value it stands for, and what the parser could not read.

use super::super::arguments::service::{ArgumentStep, called, index, offset};
use super::super::constants::{CRLF, LF};
use super::super::schemas::{kind_of, step_of};
use super::super::types::{
    Cursor, Expansion, HeldMacro, MacroName, Open, RustPasses, RustText, Step, StringLiteral,
    Walker,
};
use crate::domain::numeric_literals::constants::{FLOAT_NUMBER, INTEGER_NUMBER};
use crate::domain::numeric_literals::interface::NumericLiterals as _;
use crate::domain::numeric_literals::service::NumericLiteralsService;
use crate::domain::numeric_literals::types::NumberValue;
use crate::domain::syntax::constants::{NUMERIC_KIND, NUMERIC_SUFFIX, NUMERIC_VALUE};
use crate::domain::syntax::service::kind_bits;
use crate::domain::syntax::types::LexemeText;

use crate::domain::syntax::types::TapeTexts;
use ra_ap_parser::{LexedStr, TopEntryPoint};
use ra_ap_syntax::{Edition, SyntaxKind};
use rustc_literal_escaper::unescape_str;
use ryo_language::{
    Count, Decoded as _, DecodedService, Flag, FloatBuffer, KindBits, NameText, Offset, Position,
    PropertyId, ReportText,
};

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
                && let Some(written) = text.0.get(from..to)
            {
                emit_string_token(builder, bits, cursor.position, end, StringLiteral(written));
            } else {
                builder.token(bits, cursor.position, end, None);
            }
            if cursor.literal == Flag::Raised
                && matches!(kind, SyntaxKind::INT_NUMBER | SyntaxKind::FLOAT_NUMBER)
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
                if let Some(arguments) = called(&done, self, text, cursor.position)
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
                self.name_to = offset(Count::from(
                    usize::from(index(cursor.position)).saturating_add(usize::from(*length)),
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
                let name = text
                    .0
                    .get(usize::from(index(self.name_from))..usize::from(index(self.name_to)));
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

impl<I: ryo_language::Instruments> SourceStream for RustPasses<I> {
    fn stream_file(
        &self,
        whole: RustText<'_>,
        builder: &mut impl Output,
        walker: &mut Walker,
        cursor: &mut Cursor,
    ) {
        let mark = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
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
                    offset(Count::from(range.start.saturating_add(bom_len))),
                    offset(Count::from(range.end.saturating_add(bom_len))),
                );
            }
            let mut pending_bom = bom_len;
            let _: bool = lexed.intersperse_trivia(&output, &mut |step| {
                let shifted = match step_of(step) {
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

/// Sink receiving preorder syntax events from a parser walk.
pub(in super::super) trait Output {
    /// Opens a syntax node of `kind` at `start`.
    fn enter(&mut self, kind: KindBits, start: Offset);

    /// Closes the open syntax node at `end`.
    fn leave(&mut self, end: Offset);

    /// Emits a token of `kind` over `start..end`, optionally with a parser-decoded value.
    fn token(&mut self, kind: KindBits, start: Offset, end: Offset, decoded: Option<NameText<'_>>);

    /// Emits a token of `kind` over `start..end`, decoding into a reusable scratch buffer when
    /// `write` returns `Flag::Raised` and omitting the decoded value when `Flag::Lowered`.
    fn token_decoded_with(
        &mut self,
        kind: KindBits,
        start: Offset,
        end: Offset,
        write: impl FnOnce(&mut TapeTexts) -> Flag,
    );

    /// Records a scalar string property on the open node.
    fn property(&mut self, key: PropertyId, value: NameText<'_>);

    /// Formats a scalar property directly onto the open node.
    ///
    /// # Errors
    ///
    /// Returns any formatting error raised by `value`.
    fn formatted(&mut self, key: PropertyId, value: std::fmt::Arguments<'_>) -> std::fmt::Result;

    /// Records a parser diagnostic over `start..end`.
    fn diagnostic(&mut self, message: ReportText<'_>, start: Offset, end: Offset);

    /// Reopens `host` for appended macro expansion trees.
    fn adopt(&mut self, host: Position);

    /// Closes the current macro adoption block.
    fn release(&mut self);
}
