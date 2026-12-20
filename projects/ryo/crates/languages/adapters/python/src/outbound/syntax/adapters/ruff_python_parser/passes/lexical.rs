//! Certify lexical facts from the parser's consumed token stream and lexer state errors.
use super::super::constants::UNREADABLE;
use super::super::types::{
    ByteIndex, DelimiterEof, LexicallyComplete, Readable, Strings, UnclosedDelimiter,
};
use super::{RuffPasses, RuffReader};
use crate::domain::syntax::types::Kind;
use crate::domain::tokens::types::Token as TokensToken;
use ruff_python_ast::token::{Token, TokenKind};
use ruff_python_ast::{Mod, NodeKind as RuffNode};
use ruff_python_parser::{LexicalErrorType, ParseErrorType, Parsed};
use ruff_text_size::Ranged as _;
use ryo_language::Instruments;
use ryo_language::Offset;
use ryo_language::PointName;
use ryo_language::author::types::{ByteSlice, ValidatedSource};
use std::borrow::Cow;

/// Parser recovery does not by itself make comment or indentation facts incomplete.
/// The parser consumes its token source through EOF. An unclosed delimiter reports
/// a synthetic zero-width lexer error there, after all source tokens were read.
/// Other lexer failures can lose string, interpolation or continuation state and
/// remain incomplete even when their token ranges happen to cover every byte.
fn complete(parsed: &Parsed<Mod>, source: ByteSlice<'_>) -> LexicallyComplete {
    let source_bytes = <&[u8]>::from(source);
    let mut delimiter_eof = DelimiterEof(false);
    for error in parsed.errors() {
        if matches!(error.error, ParseErrorType::Lexical(LexicalErrorType::Eof))
            && error.location.is_empty()
            && error.location.end().to_usize() == source_bytes.len()
        {
            delimiter_eof = DelimiterEof(true);
        } else if matches!(
            error.error,
            ParseErrorType::Lexical(_)
                | ParseErrorType::FStringError(_)
                | ParseErrorType::TStringError(_)
        ) {
            return LexicallyComplete(false);
        } else {
            // Syntax errors over already lexed tokens do not invalidate lexical completeness.
        }
    }
    if delimiter_eof.0 && !has_unclosed_delimiter(parsed.tokens()).0 {
        return LexicallyComplete(false);
    }
    covered(parsed.tokens(), source, delimiter_eof)
}

/// A delimiter witness distinguishes the EOF marker from failed continuations.
/// Mismatched delimiters do not certify the lexer's nesting state.
fn has_unclosed_delimiter(tokens: &[Token]) -> UnclosedDelimiter {
    let mut expected = Vec::new();
    for token in tokens {
        let kind = token.kind();
        if kind == TokenKind::Lpar {
            expected.push(TokenKind::Rpar);
        } else if kind == TokenKind::Lsqb {
            expected.push(TokenKind::Rsqb);
        } else if kind == TokenKind::Lbrace {
            expected.push(TokenKind::Rbrace);
        } else if matches!(kind, TokenKind::Rpar | TokenKind::Rsqb | TokenKind::Rbrace) {
            if expected.pop() != Some(kind) {
                return UnclosedDelimiter(false);
            }
        } else {
            // Non-bracket tokens leave delimiter nesting unchanged.
        }
    }
    UnclosedDelimiter(!expected.is_empty())
}

/// Ordered, bounded tokens must cover every non-whitespace source byte.
/// Only a separately certified synthetic EOF error token may be ignored.
pub(in super::super) fn covered(
    tokens: &[Token],
    source: ByteSlice<'_>,
    delimiter_eof: DelimiterEof,
) -> LexicallyComplete {
    let source_bytes = <&[u8]>::from(source);
    if u32::try_from(source_bytes.len()).is_err() {
        return LexicallyComplete(false);
    }
    let mut previous_end = 0_u32;
    for (index, token) in tokens.iter().enumerate() {
        let start = token.start().to_u32();
        let end = token.end().to_u32();
        let start_index = usize::try_from(start).unwrap_or(usize::MAX);
        let end_index = usize::try_from(end).unwrap_or(usize::MAX);
        if start < previous_end
            || start > end
            || end_index > source_bytes.len()
            || !source_bytes
                .get(usize::try_from(previous_end).unwrap_or(usize::MAX)..start_index)
                .is_some_and(|gap| gap.iter().all(u8::is_ascii_whitespace))
        {
            return LexicallyComplete(false);
        }
        let kind = super::super::schemas::token_kind(token.kind());
        if kind == Kind::Token(TokensToken::Errortoken)
            && !(delimiter_eof.0
                && token.kind() == TokenKind::Unknown
                && start == end
                && end_index == source_bytes.len())
        {
            return LexicallyComplete(false);
        }
        if token.kind() == TokenKind::EndOfFile
            && (index + 1 != tokens.len() || end_index != source_bytes.len())
        {
            return LexicallyComplete(false);
        }
        previous_end = end;
    }
    LexicallyComplete(
        source_bytes
            .get(usize::try_from(previous_end).unwrap_or(usize::MAX)..)
            .is_some_and(|gap| gap.iter().all(u8::is_ascii_whitespace)),
    )
}

/// The text the library reads for `bytes`: the bytes themselves when they are UTF-8, or else each byte that is not part of a
/// character replaced by one the lexer cannot read, so every offset is the file's.
pub(in super::super) fn readable(bytes: ByteSlice<'_>) -> Readable<'_> {
    let source = ValidatedSource::from(bytes);
    let prefix = <&str>::from(&source);
    let length = <&[u8]>::from(bytes).len();
    if prefix.len() == length {
        return Readable(Cow::Borrowed(prefix));
    }
    let mut text = String::with_capacity(length);
    text.push_str(prefix);
    for run in source.as_ref() {
        text.extend((text.len()..run.start).map(|_| UNREADABLE));
        text.push_str(run.text);
    }
    text.extend((text.len()..length).map(|_| UNREADABLE));
    Readable(Cow::Owned(text))
}

/// The offset of a byte index of the text.
pub(in super::super) fn offset(index: ByteIndex) -> Offset {
    Offset::from(u32::try_from(index.0).unwrap_or(u32::MAX))
}

/// The kind of string a node of the library opens, for the interpolations inside it: an f-string or a format spec, a t-string, or
/// none. The standard's format spec is a `JoinedStr` in a t-string too: what it interpolates is a `FormattedValue`.
#[must_use = "returns a value that should be used by the caller"]
pub(in super::super) const fn opens(kind: RuffNode) -> Option<Strings> {
    if matches!(kind, RuffNode::ExprTString) {
        Some(Strings::Template)
    } else if matches!(
        kind,
        RuffNode::ExprFString | RuffNode::InterpolatedStringFormatSpec
    ) {
        Some(Strings::Formatted)
    } else {
        None
    }
}

/// Checks the lexical guarantees of parser recovery.
pub(in super::super) trait LexicalRecoveryServicePort {
    /// Determines whether recovered syntax still supports complete lexical facts.
    fn complete(&self, parsed: &Parsed<Mod>, source: ByteSlice<'_>) -> LexicallyComplete;
}

impl<I: Instruments, N, G, T, H> LexicalRecoveryServicePort
    for RuffReader<'_, RuffPasses<I, N, G>, T, H>
{
    fn complete(&self, parsed: &Parsed<Mod>, source: ByteSlice<'_>) -> LexicallyComplete {
        let mark = self.config.instruments.enter(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(RuffPasses.complete)
        )));
        let result = complete(parsed, source);
        self.config.instruments.leave(mark, &[]);
        result
    }
}
