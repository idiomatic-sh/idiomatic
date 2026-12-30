//! Elixir whitespace/comment trivia, numeric, character, alias, and identifier lexing helpers.

use crate::constants::{
    ELIXIR_ERR_CHAR_LIT, ELIXIR_ERR_FLOAT_EXP, ELIXIR_ERR_IDENT_SLICE, ELIXIR_ERR_NON_UTF8,
    ELIXIR_ERR_NUM_UNDERSCORE, ELIXIR_ERR_RADIX_INT, ELIXIR_ERR_RADIX_UNDERSCORE,
    ELIXIR_ERR_UNICODE_CHAR, ELIXIR_ERR_UNICODE_IDENT_START, ELIXIR_KW_AFTER, ELIXIR_KW_AND,
    ELIXIR_KW_CATCH, ELIXIR_KW_DO, ELIXIR_KW_ELSE, ELIXIR_KW_END, ELIXIR_KW_FALSE, ELIXIR_KW_FN,
    ELIXIR_KW_IN, ELIXIR_KW_NIL, ELIXIR_KW_NOT, ELIXIR_KW_OR, ELIXIR_KW_RESCUE, ELIXIR_KW_TRUE,
    ELIXIR_KW_WHEN,
};
use crate::lexer_ops;
use crate::lexer_quoted;
use crate::lexer_state::{self, ElixirLexer};
use crate::schema::{ElixirLexFlags, ExAsciiByte, ExBytePos, ExSyntaxMsg, ExUnicodeChar};
use crate::syntax::{ElixirCommentSpan, ElixirFlag};
use crate::tokens::{ElixirLexKind, ElixirTokenKind};
use crate::unicode_ident;
use ryo_parser::ParseError;

/// Radix classification for prefixed integer literals (`0x`, `0o`, `0b`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ElixirRadixKind {
    /// Hexadecimal (`0x` / `0X`).
    Hex,
    /// Octal (`0o` / `0O`).
    Oct,
    /// Binary (`0b` / `0B`).
    Bin,
}

/// Flat trivia-skipper state avoiding nested loops inside `skip_ws_and_comments`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ElixirTriviaState {
    /// Scanning ordinary whitespace, line continuations, or comment openers.
    Plain,
    /// Scanning `#...` comment body started at byte offset `start`.
    Comment {
        /// Full-source byte offset of `#`.
        start: ExBytePos,
    },
}

/// Check whether `byte` is a valid digit for `radix`.
#[inline]
const fn is_radix_digit(byte: ExAsciiByte, radix: ElixirRadixKind) -> ElixirFlag {
    let ok = match radix {
        ElixirRadixKind::Hex => byte.0.is_ascii_hexdigit(),
        ElixirRadixKind::Oct => matches!(byte.0, b'0'..=b'7'),
        ElixirRadixKind::Bin => matches!(byte.0, b'0' | b'1'),
    };
    if ok { ElixirFlag::Yes } else { ElixirFlag::No }
}

/// Skip whitespace, backslash-newline continuations, and `#` line comments in one flat loop.
pub(crate) fn skip_ws_and_comments(lexer: &mut ElixirLexer<'_, '_>) -> Result<(), ParseError> {
    let mut state = ElixirTriviaState::Plain;
    while let Some(&byte) = lexer.bytes.0.get(lexer.pos.0) {
        match state {
            ElixirTriviaState::Comment { start } => {
                if byte == b'\n' {
                    flush_comment(lexer, start)?;
                    state = ElixirTriviaState::Plain;
                } else {
                    lexer.pos = lexer.pos.add_one();
                }
            }
            ElixirTriviaState::Plain => match byte {
                b' ' | b'\t' | b'\r' | 0x0B_u8 | 0x0C_u8 => {
                    lexer.has_whitespace = ElixirFlag::Yes;
                    lexer.pending_space = ElixirFlag::Yes;
                    lexer.pos = lexer.pos.add_one();
                }
                b'\n' => {
                    lexer.has_whitespace = ElixirFlag::Yes;
                    lexer.pending_newline = ElixirFlag::Yes;
                    lexer.pos = lexer.pos.add_one();
                }
                b'#' => {
                    let start = lexer.pos;
                    lexer.pos = start.add_one();
                    state = ElixirTriviaState::Comment { start };
                }
                b'\\' => {
                    let next = lexer.pos.0.saturating_add(1_usize);
                    if lexer.bytes.0.get(next) == Some(&b'\n') {
                        lexer.has_whitespace = ElixirFlag::Yes;
                        lexer.pending_space = ElixirFlag::Yes;
                        lexer.pos = ExBytePos(next.saturating_add(1_usize));
                    } else if lexer.bytes.0.get(next) == Some(&b'\r')
                        && lexer.bytes.0.get(next.saturating_add(1_usize)) == Some(&b'\n')
                    {
                        lexer.has_whitespace = ElixirFlag::Yes;
                        lexer.pending_space = ElixirFlag::Yes;
                        lexer.pos = ExBytePos(next.saturating_add(2_usize));
                    } else {
                        break;
                    }
                }
                other if other >= 0x80_u8 => {
                    if let Some(ch) = lexer
                        .source
                        .0
                        .get(lexer.pos.0..)
                        .and_then(|tail| tail.chars().next())
                        && ch.is_whitespace()
                    {
                        lexer.has_whitespace = ElixirFlag::Yes;
                        lexer.pending_space = ElixirFlag::Yes;
                        lexer.pos = lexer.pos.add(ExBytePos(ch.len_utf8()));
                    } else {
                        break;
                    }
                }
                _ => break,
            },
        }
    }
    if let ElixirTriviaState::Comment { start } = state {
        flush_comment(lexer, start)?;
    }
    Ok(())
}

/// Lex an integer or floating-point literal.
pub(crate) fn lex_number(lexer: &mut ElixirLexer<'_, '_>) -> Result<(), ParseError> {
    let start = lexer.pos;
    if lexer.bytes.0.get(start.0) == Some(&b'0') {
        match lexer.bytes.0.get(start.0.saturating_add(1_usize)) {
            Some(b'x' | b'X') => return lex_radix_int(lexer, start, ElixirRadixKind::Hex),
            Some(b'o' | b'O') => return lex_radix_int(lexer, start, ElixirRadixKind::Oct),
            Some(b'b' | b'B') => return lex_radix_int(lexer, start, ElixirRadixKind::Bin),
            Some(_) | None => {}
        }
    }
    lexer.pos = start.add_one();
    scan_decimal_digits(lexer, start)?;
    if lexer.bytes.0.get(lexer.pos.0) == Some(&b'.')
        && lexer
            .bytes
            .0
            .get(lexer.pos.0.saturating_add(1_usize))
            .is_some_and(u8::is_ascii_digit)
    {
        lex_float_fraction(lexer, start)?;
        lexer.mark_token(ElixirTokenKind::FloatLex);
        return lexer.push_token(
            start,
            lexer.pos,
            ElixirLexKind::Float,
            ElixirLexFlags::EMPTY,
        );
    }
    lexer.mark_token(ElixirTokenKind::IntegerLex);
    lexer.push_token(
        start,
        lexer.pos,
        ElixirLexKind::Integer,
        ElixirLexFlags::EMPTY,
    )
}

/// Lex a character codepoint literal (`?a`, `?\n`, `?\u{1F600}`).
pub(crate) fn lex_char_literal(lexer: &mut ElixirLexer<'_, '_>) -> Result<(), ParseError> {
    let start = lexer.pos;
    let next = start.add_one();
    let Some(&byte) = lexer.bytes.0.get(next.0) else {
        return Err(lexer_state::syntax_err(
            start,
            next,
            ExSyntaxMsg(ELIXIR_ERR_CHAR_LIT),
        ));
    };
    let end = if byte == b'\\' {
        match lexer_quoted::scan_literal_escape_end(lexer.source, next) {
            Ok(esc_end) => esc_end,
            Err(err) => {
                return Err(lexer_state::syntax_err(start, err.end, err.message));
            }
        }
    } else {
        lexer_state::next_char_end(lexer.source, next)
    };
    lexer.pos = end;
    lexer.mark_token(ElixirTokenKind::CharLex);
    lexer.push_token(start, end, ElixirLexKind::Char, ElixirLexFlags::EMPTY)
}

/// Lex a capitalized alias (`Foo`) or capitalized keyword key (`Foo:`).
pub(crate) fn lex_alias_or_keyword(lexer: &mut ElixirLexer<'_, '_>) -> Result<(), ParseError> {
    let start = lexer.pos;
    lexer.pos = start.add_one();
    while let Some(&byte) = lexer.bytes.0.get(lexer.pos.0) {
        if byte.is_ascii_alphanumeric() || byte == b'_' {
            lexer.pos = lexer.pos.add_one();
        } else {
            break;
        }
    }
    if lexer_state::has_keyword_colon(lexer.bytes, lexer.pos) == ElixirFlag::Yes {
        lexer.pos = lexer.pos.add_one();
        lexer.mark_token(ElixirTokenKind::KeywordLex);
        return lexer.push_token(
            start,
            lexer.pos,
            ElixirLexKind::Keyword,
            ElixirLexFlags::EMPTY,
        );
    }
    let saved = lexer.pos;
    if lexer
        .bytes
        .0
        .get(saved.0)
        .is_some_and(|&byte| byte >= 0x80_u8)
    {
        lexer_ops::consume_atom_tail(lexer);
        if lexer_state::has_keyword_colon(lexer.bytes, lexer.pos) == ElixirFlag::Yes {
            lexer.pos = lexer.pos.add_one();
            lexer.mark_token(ElixirTokenKind::KeywordLex);
            return lexer.push_token(
                start,
                lexer.pos,
                ElixirLexKind::Keyword,
                ElixirLexFlags::EMPTY,
            );
        }
        lexer.pos = saved;
    }
    lexer.mark_token(ElixirTokenKind::AliasLex);
    lexer.push_token(
        start,
        lexer.pos,
        ElixirLexKind::Alias,
        ElixirLexFlags::EMPTY,
    )
}

/// Lex a lowercase/underscore identifier, reserved keyword, or keyword key (`foo:`).
pub(crate) fn lex_ident_or_keyword(lexer: &mut ElixirLexer<'_, '_>) -> Result<(), ParseError> {
    let start = lexer.pos;
    consume_ident_tail(lexer);
    finish_ident_or_keyword(lexer, start)
}

/// Lex a non-ASCII Unicode identifier or keyword key.
pub(crate) fn lex_unicode_ident(lexer: &mut ElixirLexer<'_, '_>) -> Result<(), ParseError> {
    let start = lexer.pos;
    let Some(ch) = lexer
        .source
        .0
        .get(start.0..)
        .and_then(|tail| tail.chars().next())
    else {
        return Err(lexer_state::syntax_err(
            start,
            start,
            ExSyntaxMsg(ELIXIR_ERR_NON_UTF8),
        ));
    };
    let char_end = start.add(ExBytePos(ch.len_utf8()));
    if unicode_ident::is_unicode_ident_start(ExUnicodeChar(ch)) == ElixirFlag::Yes {
        lexer.pos = char_end;
        consume_ident_tail(lexer);
        return finish_ident_or_keyword(lexer, start);
    }
    if unicode_ident::is_unicode_atom_start(ExUnicodeChar(ch)) == ElixirFlag::Yes {
        lexer.pos = char_end;
        lexer_ops::consume_atom_tail(lexer);
        if lexer_state::has_keyword_colon(lexer.bytes, lexer.pos) == ElixirFlag::Yes {
            lexer.pos = lexer.pos.add_one();
            lexer.mark_token(ElixirTokenKind::KeywordLex);
            return lexer.push_token(
                start,
                lexer.pos,
                ElixirLexKind::Keyword,
                ElixirLexFlags::EMPTY,
            );
        }
        lexer.pos = start;
        return Err(lexer_state::syntax_err(
            start,
            char_end,
            ExSyntaxMsg(ELIXIR_ERR_UNICODE_IDENT_START),
        ));
    }
    Err(lexer_state::syntax_err(
        start,
        char_end,
        ExSyntaxMsg(ELIXIR_ERR_UNICODE_CHAR),
    ))
}

/// Record one completed `# ...` comment span ending at `lexer.pos`.
pub(super) fn flush_comment(
    lexer: &mut ElixirLexer<'_, '_>,
    start: ExBytePos,
) -> Result<(), ParseError> {
    let mut c_end = lexer.pos.0;
    if c_end > start.0 && lexer.bytes.0.get(c_end.saturating_sub(1_usize)) == Some(&b'\r') {
        c_end = c_end.saturating_sub(1_usize);
    }
    let start_off = ryo_parser::checked_offset(start.0)?;
    let end_off = ryo_parser::checked_offset(c_end)?;
    lexer.out.comments.push(ElixirCommentSpan {
        start: start_off,
        end: end_off,
    });
    lexer.mark_token(ElixirTokenKind::Comment);
    lexer.pending_space = ElixirFlag::Yes;
    Ok(())
}

/// Consume decimal digits with valid single interior `_` separators (digit on both sides).
pub(super) fn scan_decimal_digits(
    lexer: &mut ElixirLexer<'_, '_>,
    start: ExBytePos,
) -> Result<(), ParseError> {
    while let Some(&byte) = lexer.bytes.0.get(lexer.pos.0) {
        if byte.is_ascii_digit() {
            lexer.pos = lexer.pos.add_one();
        } else if byte == b'_' {
            let after = lexer.pos.add_one();
            if lexer.bytes.0.get(after.0).is_some_and(u8::is_ascii_digit) {
                lexer.pos = after.add_one();
            } else {
                return Err(lexer_state::syntax_err(
                    start,
                    after,
                    ExSyntaxMsg(ELIXIR_ERR_NUM_UNDERSCORE),
                ));
            }
        } else {
            break;
        }
    }
    Ok(())
}

/// Consume `.digits([eE][+-]?digits)?` tail of a float literal.
pub(super) fn lex_float_fraction(
    lexer: &mut ElixirLexer<'_, '_>,
    start: ExBytePos,
) -> Result<(), ParseError> {
    lexer.pos = lexer.pos.add_two();
    scan_decimal_digits(lexer, start)?;
    if matches!(lexer.bytes.0.get(lexer.pos.0), Some(b'e' | b'E')) {
        let mut exp_pos = lexer.pos.add_one();
        if matches!(lexer.bytes.0.get(exp_pos.0), Some(b'+' | b'-')) {
            exp_pos = exp_pos.add_one();
        }
        if !lexer.bytes.0.get(exp_pos.0).is_some_and(u8::is_ascii_digit) {
            return Err(lexer_state::syntax_err(
                start,
                exp_pos,
                ExSyntaxMsg(ELIXIR_ERR_FLOAT_EXP),
            ));
        }
        lexer.pos = exp_pos.add_one();
        scan_decimal_digits(lexer, start)?;
    }
    Ok(())
}

/// Lex a prefixed base-2, base-8, or base-16 integer literal.
pub(super) fn lex_radix_int(
    lexer: &mut ElixirLexer<'_, '_>,
    start: ExBytePos,
    radix: ElixirRadixKind,
) -> Result<(), ParseError> {
    let mut scan = start.add_two();
    let Some(&first) = lexer.bytes.0.get(scan.0) else {
        return Err(lexer_state::syntax_err(
            start,
            scan,
            ExSyntaxMsg(ELIXIR_ERR_RADIX_INT),
        ));
    };
    if is_radix_digit(ExAsciiByte(first), radix) == ElixirFlag::No {
        return Err(lexer_state::syntax_err(
            start,
            lexer_state::next_char_end(lexer.source, scan),
            ExSyntaxMsg(ELIXIR_ERR_RADIX_INT),
        ));
    }
    scan = scan.add_one();
    while let Some(&byte) = lexer.bytes.0.get(scan.0) {
        if is_radix_digit(ExAsciiByte(byte), radix) == ElixirFlag::Yes {
            scan = scan.add_one();
        } else if byte == b'_' {
            let after = scan.add_one();
            if lexer
                .bytes
                .0
                .get(after.0)
                .copied()
                .is_some_and(|next_b| is_radix_digit(ExAsciiByte(next_b), radix) == ElixirFlag::Yes)
            {
                scan = after.add_one();
            } else {
                return Err(lexer_state::syntax_err(
                    start,
                    after,
                    ExSyntaxMsg(ELIXIR_ERR_RADIX_UNDERSCORE),
                ));
            }
        } else {
            break;
        }
    }
    lexer.pos = scan;
    lexer.mark_token(ElixirTokenKind::IntegerLex);
    lexer.push_token(
        start,
        lexer.pos,
        ElixirLexKind::Integer,
        ElixirLexFlags::EMPTY,
    )
}

/// Consume identifier continuation characters plus optional trailing `?` or `!`.
pub(super) fn consume_ident_tail(lexer: &mut ElixirLexer<'_, '_>) {
    while let Some(&byte) = lexer.bytes.0.get(lexer.pos.0) {
        if byte.is_ascii_alphanumeric() || byte == b'_' {
            lexer.pos = lexer.pos.add_one();
        } else if byte >= 0x80_u8
            && let Some(ch) = lexer
                .source
                .0
                .get(lexer.pos.0..)
                .and_then(|tail| tail.chars().next())
            && unicode_ident::is_unicode_ident_continue(ExUnicodeChar(ch)) == ElixirFlag::Yes
        {
            lexer.pos = lexer.pos.add(ExBytePos(ch.len_utf8()));
        } else {
            break;
        }
    }
    match lexer.bytes.0.get(lexer.pos.0) {
        Some(b'?') => {
            lexer.pos = lexer.pos.add_one();
        }
        Some(b'!') if lexer.bytes.0.get(lexer.pos.0.saturating_add(1_usize)) != Some(&b'=') => {
            lexer.pos = lexer.pos.add_one();
        }
        Some(_) | None => {}
    }
}

/// Classify an already-scanned identifier slice into keyword key, reserved keyword, or `Ident`.
pub(super) fn finish_ident_or_keyword(
    lexer: &mut ElixirLexer<'_, '_>,
    start: ExBytePos,
) -> Result<(), ParseError> {
    if lexer.bytes.0.get(lexer.pos.0) == Some(&b'@') {
        let saved = lexer.pos;
        lexer_ops::consume_atom_tail(lexer);
        if lexer_state::has_keyword_colon(lexer.bytes, lexer.pos) == ElixirFlag::Yes {
            lexer.pos = lexer.pos.add_one();
            lexer.mark_token(ElixirTokenKind::KeywordLex);
            return lexer.push_token(
                start,
                lexer.pos,
                ElixirLexKind::Keyword,
                ElixirLexFlags::EMPTY,
            );
        }
        lexer.pos = saved;
    }
    if lexer_state::has_keyword_colon(lexer.bytes, lexer.pos) == ElixirFlag::Yes {
        lexer.pos = lexer.pos.add_one();
        lexer.mark_token(ElixirTokenKind::KeywordLex);
        return lexer.push_token(
            start,
            lexer.pos,
            ElixirLexKind::Keyword,
            ElixirLexFlags::EMPTY,
        );
    }
    let Some(text) = lexer.source.0.get(start.0..lexer.pos.0) else {
        return Err(lexer_state::syntax_err(
            start,
            lexer.pos,
            ExSyntaxMsg(ELIXIR_ERR_IDENT_SLICE),
        ));
    };
    let (kind, tok) = match text {
        ELIXIR_KW_DO => (ElixirLexKind::KwDo, ElixirTokenKind::KwDo),
        ELIXIR_KW_END => (ElixirLexKind::KwEnd, ElixirTokenKind::KwEnd),
        ELIXIR_KW_FN => (ElixirLexKind::KwFn, ElixirTokenKind::KwFn),
        ELIXIR_KW_AFTER => (ElixirLexKind::KwAfter, ElixirTokenKind::KwAfter),
        ELIXIR_KW_CATCH => (ElixirLexKind::KwCatch, ElixirTokenKind::KwCatch),
        ELIXIR_KW_ELSE => (ElixirLexKind::KwElse, ElixirTokenKind::KwElse),
        ELIXIR_KW_RESCUE => (ElixirLexKind::KwRescue, ElixirTokenKind::KwRescue),
        ELIXIR_KW_TRUE => (ElixirLexKind::KwTrue, ElixirTokenKind::BooleanLex),
        ELIXIR_KW_FALSE => (ElixirLexKind::KwFalse, ElixirTokenKind::BooleanLex),
        ELIXIR_KW_NIL => (ElixirLexKind::KwNil, ElixirTokenKind::NilLex),
        ELIXIR_KW_AND => (ElixirLexKind::OpKwAnd, ElixirTokenKind::OpKwAnd),
        ELIXIR_KW_OR => (ElixirLexKind::OpKwOr, ElixirTokenKind::OpKwOr),
        ELIXIR_KW_NOT => (ElixirLexKind::OpKwNot, ElixirTokenKind::OpKwNot),
        ELIXIR_KW_IN => (ElixirLexKind::OpIn, ElixirTokenKind::OpIn),
        ELIXIR_KW_WHEN => (ElixirLexKind::OpWhen, ElixirTokenKind::OpWhen),
        _ => (ElixirLexKind::Ident, ElixirTokenKind::IdentifierLex),
    };
    if kind == ElixirLexKind::OpIn
        && lexer
            .out
            .tokens
            .last()
            .is_some_and(|prev| prev.kind == ElixirLexKind::OpKwNot)
    {
        lexer.mark_token(ElixirTokenKind::OpNotIn);
    }
    lexer.mark_token(tok);
    lexer.push_token(start, lexer.pos, kind, ElixirLexFlags::EMPTY)
}
