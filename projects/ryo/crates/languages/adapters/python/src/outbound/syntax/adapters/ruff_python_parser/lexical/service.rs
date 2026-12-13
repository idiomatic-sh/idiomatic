//! Certify lexical facts from the parser's consumed token stream and lexer state errors.

use super::super::types::{DelimiterEof, LexicallyComplete, UnclosedDelimiter};
use ruff_python_ast::Mod;
use ruff_python_ast::token::{Token, TokenKind};
use ruff_python_parser::{LexicalErrorType, ParseErrorType, Parsed};
use ruff_text_size::Ranged as _;

/// Parser recovery does not by itself make comment or indentation facts incomplete.
/// The parser consumes its token source through EOF. An unclosed delimiter reports
/// a synthetic zero-width lexer error there, after all source tokens were read.
/// Other lexer failures can lose string, interpolation or continuation state and
/// remain incomplete even when their token ranges happen to cover every byte.
fn complete(parsed: &Parsed<Mod>, source: ryo_language::ByteSlice<'_>) -> LexicallyComplete {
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
fn covered(
    tokens: &[Token],
    source: ryo_language::ByteSlice<'_>,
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
        if kind
            == crate::domain::syntax::types::Kind::Token(
                crate::domain::tokens::types::Token::Errortoken,
            )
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

/// Checks the lexical guarantees of parser recovery.
pub(in super::super) trait LexicalRecovery {
    /// Determines whether recovered syntax still supports complete lexical facts.
    fn complete(
        &self,
        parsed: &Parsed<Mod>,
        source: ryo_language::ByteSlice<'_>,
    ) -> LexicallyComplete;
}

/// Configured lexical pass of the native Python parser.
pub(in super::super) struct LexicalService<I> {
    /// Measures this pass on the provider's recorder.
    instruments: I,
}

impl<I: ryo_language::Instruments> LexicalService<I> {
    /// Bind this pass once for the provider.
    pub(in super::super) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

impl<I: ryo_language::Instruments> LexicalRecovery for LexicalService<I> {
    fn complete(
        &self,
        parsed: &Parsed<Mod>,
        source: ryo_language::ByteSlice<'_>,
    ) -> LexicallyComplete {
        let mark = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(RuffPasses.complete)
            )));
        let result = complete(parsed, source);
        self.instruments.leave(mark, &[]);
        result
    }
}
