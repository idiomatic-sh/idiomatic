//! Elixir whitespace/comment trivia, numeric, character, alias, and identifier lexing helpers.

use crate::lexer::{ElixirLexer, syntax_err};
use crate::lexer_ops::ElixirOpScan as _;
use crate::lexer_quoted::{has_keyword_colon, next_char_end, scan_literal_escape_end};
use crate::syntax::{ElixirCommentSpan, ElixirFlag};
use crate::tokens::{ElixirLexKind, ElixirTokenKind};
use crate::unicode_ident::{
    is_unicode_atom_start, is_unicode_ident_continue, is_unicode_ident_start,
};
use ryo_parser::{ParseError, checked_offset};

/// Radix classification for prefixed integer literals (`0x`, `0o`, `0b`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ElixirRadixKind {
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
        start: usize,
    },
}

/// Internal whitespace, comment, numeric, char, alias, and identifier scanners on [`ElixirLexer`].
pub(crate) trait ElixirAtomScan {
    /// Skip whitespace, backslash-newline continuations, and `#` line comments in one flat loop.
    fn skip_ws_and_comments(&mut self) -> Result<(), ParseError>;
    /// Lex an integer or floating-point literal.
    fn lex_number(&mut self) -> Result<(), ParseError>;
    /// Lex a character codepoint literal (`?a`, `?\n`, `?\u{1F600}`).
    fn lex_char_literal(&mut self) -> Result<(), ParseError>;
    /// Lex a capitalized alias (`Foo`) or capitalized keyword key (`Foo:`).
    fn lex_alias_or_keyword(&mut self) -> Result<(), ParseError>;
    /// Lex a lowercase/underscore identifier, reserved keyword, or keyword key (`foo:`).
    fn lex_ident_or_keyword(&mut self) -> Result<(), ParseError>;
    /// Lex a non-ASCII Unicode identifier or keyword key.
    fn lex_unicode_ident(&mut self) -> Result<(), ParseError>;
}

/// Private helper operations for [`ElixirAtomScan`].
trait ElixirAtomHelper {
    /// Record one completed `# ...` comment span ending at `self.pos`.
    fn flush_comment(&mut self, start: usize) -> Result<(), ParseError>;
    /// Consume `.digits([eE][+-]?digits)?` tail of a float literal.
    fn lex_float_fraction(&mut self, start: usize) -> Result<(), ParseError>;
    /// Consume decimal digits with valid single interior `_` separators (digit on both sides).
    fn scan_decimal_digits(&mut self, start: usize) -> Result<(), ParseError>;
    /// Lex a prefixed base-2, base-8, or base-16 integer literal.
    fn lex_radix_int(&mut self, start: usize, radix: ElixirRadixKind) -> Result<(), ParseError>;
    /// Consume identifier continuation characters plus optional trailing `?` or `!`.
    fn consume_ident_tail(&mut self);
    /// Classify an already-scanned identifier slice into keyword key, reserved keyword, or `Ident`.
    fn finish_ident_or_keyword(&mut self, start: usize) -> Result<(), ParseError>;
}

impl ElixirAtomScan for ElixirLexer<'_, '_> {
    fn skip_ws_and_comments(&mut self) -> Result<(), ParseError> {
        let mut state = ElixirTriviaState::Plain;
        while let Some(&byte) = self.bytes.get(self.pos) {
            match state {
                ElixirTriviaState::Comment { start } => {
                    if byte == b'\n' {
                        self.flush_comment(start)?;
                        state = ElixirTriviaState::Plain;
                    } else {
                        self.pos = self.pos.saturating_add(1_usize);
                    }
                }
                ElixirTriviaState::Plain => match byte {
                    b' ' | b'\t' | b'\r' | 0x0B_u8 | 0x0C_u8 => {
                        self.has_whitespace = ElixirFlag::Yes;
                        self.pending_space = ElixirFlag::Yes;
                        self.pos = self.pos.saturating_add(1_usize);
                    }
                    b'\n' => {
                        self.has_whitespace = ElixirFlag::Yes;
                        self.pending_newline = ElixirFlag::Yes;
                        self.pos = self.pos.saturating_add(1_usize);
                    }
                    b'#' => {
                        let start = self.pos;
                        self.pos = start.saturating_add(1_usize);
                        state = ElixirTriviaState::Comment { start };
                    }
                    b'\\' => {
                        let next = self.pos.saturating_add(1_usize);
                        if self.bytes.get(next) == Some(&b'\n') {
                            self.has_whitespace = ElixirFlag::Yes;
                            self.pending_space = ElixirFlag::Yes;
                            self.pos = next.saturating_add(1_usize);
                        } else if self.bytes.get(next) == Some(&b'\r')
                            && self.bytes.get(next.saturating_add(1_usize)) == Some(&b'\n')
                        {
                            self.has_whitespace = ElixirFlag::Yes;
                            self.pending_space = ElixirFlag::Yes;
                            self.pos = next.saturating_add(2_usize);
                        } else {
                            break;
                        }
                    }
                    other if other >= 0x80_u8 => {
                        if let Some(ch) = self
                            .source
                            .get(self.pos..)
                            .and_then(|tail| tail.chars().next())
                            && ch.is_whitespace()
                        {
                            self.has_whitespace = ElixirFlag::Yes;
                            self.pending_space = ElixirFlag::Yes;
                            self.pos = self.pos.saturating_add(ch.len_utf8());
                        } else {
                            break;
                        }
                    }
                    _ => break,
                },
            }
        }
        if let ElixirTriviaState::Comment { start } = state {
            self.flush_comment(start)?;
        }
        Ok(())
    }

    fn lex_number(&mut self) -> Result<(), ParseError> {
        let start = self.pos;
        if self.bytes.get(start) == Some(&b'0') {
            match self.bytes.get(start.saturating_add(1_usize)) {
                Some(b'x' | b'X') => return self.lex_radix_int(start, ElixirRadixKind::Hex),
                Some(b'o' | b'O') => return self.lex_radix_int(start, ElixirRadixKind::Oct),
                Some(b'b' | b'B') => return self.lex_radix_int(start, ElixirRadixKind::Bin),
                Some(_) | None => {}
            }
        }
        self.pos = start.saturating_add(1_usize);
        self.scan_decimal_digits(start)?;
        if self.bytes.get(self.pos) == Some(&b'.')
            && self
                .bytes
                .get(self.pos.saturating_add(1_usize))
                .is_some_and(u8::is_ascii_digit)
        {
            self.lex_float_fraction(start)?;
            self.mark_token(ElixirTokenKind::FloatLex);
            return self.push_token(start, self.pos, ElixirLexKind::Float, 0_u8);
        }
        self.mark_token(ElixirTokenKind::IntegerLex);
        self.push_token(start, self.pos, ElixirLexKind::Integer, 0_u8)
    }

    fn lex_char_literal(&mut self) -> Result<(), ParseError> {
        let start = self.pos;
        let next = start.saturating_add(1_usize);
        let Some(&byte) = self.bytes.get(next) else {
            return Err(syntax_err(start, next, "unterminated character literal"));
        };
        let end = if byte == b'\\' {
            match scan_literal_escape_end(self.source, next) {
                Ok(esc_end) => esc_end,
                Err((err_end, message)) => {
                    return Err(syntax_err(start, err_end, message));
                }
            }
        } else {
            next_char_end(self.source, next)
        };
        self.pos = end;
        self.mark_token(ElixirTokenKind::CharLex);
        self.push_token(start, end, ElixirLexKind::Char, 0_u8)
    }

    fn lex_alias_or_keyword(&mut self) -> Result<(), ParseError> {
        let start = self.pos;
        self.pos = start.saturating_add(1_usize);
        while let Some(&byte) = self.bytes.get(self.pos) {
            if byte.is_ascii_alphanumeric() || byte == b'_' {
                self.pos = self.pos.saturating_add(1_usize);
            } else {
                break;
            }
        }
        if has_keyword_colon(self.bytes, self.pos) == ElixirFlag::Yes {
            self.pos = self.pos.saturating_add(1_usize);
            self.mark_token(ElixirTokenKind::KeywordLex);
            return self.push_token(start, self.pos, ElixirLexKind::Keyword, 0_u8);
        }
        let saved = self.pos;
        if self.bytes.get(saved).is_some_and(|&byte| byte >= 0x80_u8) {
            self.consume_atom_tail();
            if has_keyword_colon(self.bytes, self.pos) == ElixirFlag::Yes {
                self.pos = self.pos.saturating_add(1_usize);
                self.mark_token(ElixirTokenKind::KeywordLex);
                return self.push_token(start, self.pos, ElixirLexKind::Keyword, 0_u8);
            }
            self.pos = saved;
        }
        self.mark_token(ElixirTokenKind::AliasLex);
        self.push_token(start, self.pos, ElixirLexKind::Alias, 0_u8)
    }

    fn lex_ident_or_keyword(&mut self) -> Result<(), ParseError> {
        let start = self.pos;
        self.consume_ident_tail();
        self.finish_ident_or_keyword(start)
    }

    fn lex_unicode_ident(&mut self) -> Result<(), ParseError> {
        let start = self.pos;
        let Some(ch) = self
            .source
            .get(start..)
            .and_then(|tail| tail.chars().next())
        else {
            return Err(syntax_err(start, start, "unexpected non-UTF-8 byte"));
        };
        let char_end = start.saturating_add(ch.len_utf8());
        if is_unicode_ident_start(ch) == ElixirFlag::Yes {
            self.pos = char_end;
            self.consume_ident_tail();
            return self.finish_ident_or_keyword(start);
        }
        if is_unicode_atom_start(ch) == ElixirFlag::Yes {
            self.pos = char_end;
            self.consume_atom_tail();
            if has_keyword_colon(self.bytes, self.pos) == ElixirFlag::Yes {
                self.pos = self.pos.saturating_add(1_usize);
                self.mark_token(ElixirTokenKind::KeywordLex);
                return self.push_token(start, self.pos, ElixirLexKind::Keyword, 0_u8);
            }
            self.pos = start;
            return Err(syntax_err(
                start,
                char_end,
                "unexpected Unicode identifier start",
            ));
        }
        Err(syntax_err(start, char_end, "unexpected Unicode character"))
    }
}

impl ElixirAtomHelper for ElixirLexer<'_, '_> {
    fn flush_comment(&mut self, start: usize) -> Result<(), ParseError> {
        let mut c_end = self.pos;
        if c_end > start && self.bytes.get(c_end.saturating_sub(1_usize)) == Some(&b'\r') {
            c_end = c_end.saturating_sub(1_usize);
        }
        let start_off = checked_offset(start)?;
        let end_off = checked_offset(c_end)?;
        self.out.comments.push(ElixirCommentSpan {
            start: start_off,
            end: end_off,
        });
        self.mark_token(ElixirTokenKind::Comment);
        self.pending_space = ElixirFlag::Yes;
        Ok(())
    }

    fn scan_decimal_digits(&mut self, start: usize) -> Result<(), ParseError> {
        while let Some(&byte) = self.bytes.get(self.pos) {
            if byte.is_ascii_digit() {
                self.pos = self.pos.saturating_add(1_usize);
            } else if byte == b'_' {
                let after = self.pos.saturating_add(1_usize);
                if self.bytes.get(after).is_some_and(u8::is_ascii_digit) {
                    self.pos = after.saturating_add(1_usize);
                } else {
                    return Err(syntax_err(
                        start,
                        after,
                        "invalid underscore in numeric literal",
                    ));
                }
            } else {
                break;
            }
        }
        Ok(())
    }

    fn lex_float_fraction(&mut self, start: usize) -> Result<(), ParseError> {
        self.pos = self.pos.saturating_add(2_usize);
        self.scan_decimal_digits(start)?;
        if matches!(self.bytes.get(self.pos), Some(b'e' | b'E')) {
            let mut exp_pos = self.pos.saturating_add(1_usize);
            if matches!(self.bytes.get(exp_pos), Some(b'+' | b'-')) {
                exp_pos = exp_pos.saturating_add(1_usize);
            }
            if !self.bytes.get(exp_pos).is_some_and(u8::is_ascii_digit) {
                return Err(syntax_err(
                    start,
                    exp_pos,
                    "invalid exponent in float literal",
                ));
            }
            self.pos = exp_pos.saturating_add(1_usize);
            self.scan_decimal_digits(start)?;
        }
        Ok(())
    }

    fn lex_radix_int(&mut self, start: usize, radix: ElixirRadixKind) -> Result<(), ParseError> {
        let mut scan = start.saturating_add(2_usize);
        let is_valid = |byte: u8| match radix {
            ElixirRadixKind::Hex => byte.is_ascii_hexdigit(),
            ElixirRadixKind::Oct => matches!(byte, b'0'..=b'7'),
            ElixirRadixKind::Bin => matches!(byte, b'0' | b'1'),
        };
        let Some(&first) = self.bytes.get(scan) else {
            return Err(syntax_err(start, scan, "invalid radix integer literal"));
        };
        if !is_valid(first) {
            return Err(syntax_err(
                start,
                next_char_end(self.source, scan),
                "invalid radix integer literal",
            ));
        }
        scan = scan.saturating_add(1_usize);
        while let Some(&byte) = self.bytes.get(scan) {
            if is_valid(byte) {
                scan = scan.saturating_add(1_usize);
            } else if byte == b'_' {
                let after = scan.saturating_add(1_usize);
                if self.bytes.get(after).copied().is_some_and(is_valid) {
                    scan = after.saturating_add(1_usize);
                } else {
                    return Err(syntax_err(
                        start,
                        after,
                        "invalid underscore in radix integer literal",
                    ));
                }
            } else {
                break;
            }
        }
        self.pos = scan;
        self.mark_token(ElixirTokenKind::IntegerLex);
        self.push_token(start, self.pos, ElixirLexKind::Integer, 0_u8)
    }

    fn consume_ident_tail(&mut self) {
        while let Some(&byte) = self.bytes.get(self.pos) {
            if byte.is_ascii_alphanumeric() || byte == b'_' {
                self.pos = self.pos.saturating_add(1_usize);
            } else if byte >= 0x80_u8
                && let Some(ch) = self
                    .source
                    .get(self.pos..)
                    .and_then(|tail| tail.chars().next())
                && is_unicode_ident_continue(ch) == ElixirFlag::Yes
            {
                self.pos = self.pos.saturating_add(ch.len_utf8());
            } else {
                break;
            }
        }
        match self.bytes.get(self.pos) {
            Some(b'?') => {
                self.pos = self.pos.saturating_add(1_usize);
            }
            Some(b'!') if self.bytes.get(self.pos.saturating_add(1_usize)) != Some(&b'=') => {
                self.pos = self.pos.saturating_add(1_usize);
            }
            Some(_) | None => {}
        }
    }

    /// Classify an already-scanned identifier slice into keyword key, reserved keyword, or `Ident`.
    fn finish_ident_or_keyword(&mut self, start: usize) -> Result<(), ParseError> {
        if self.bytes.get(self.pos) == Some(&b'@') {
            let saved = self.pos;
            self.consume_atom_tail();
            if has_keyword_colon(self.bytes, self.pos) == ElixirFlag::Yes {
                self.pos = self.pos.saturating_add(1_usize);
                self.mark_token(ElixirTokenKind::KeywordLex);
                return self.push_token(start, self.pos, ElixirLexKind::Keyword, 0_u8);
            }
            self.pos = saved;
        }
        if has_keyword_colon(self.bytes, self.pos) == ElixirFlag::Yes {
            self.pos = self.pos.saturating_add(1_usize);
            self.mark_token(ElixirTokenKind::KeywordLex);
            return self.push_token(start, self.pos, ElixirLexKind::Keyword, 0_u8);
        }
        let Some(text) = self.source.get(start..self.pos) else {
            return Err(syntax_err(start, self.pos, "invalid identifier slice"));
        };
        let (kind, tok) = match text {
            "do" => (ElixirLexKind::KwDo, ElixirTokenKind::KwDo),
            "end" => (ElixirLexKind::KwEnd, ElixirTokenKind::KwEnd),
            "fn" => (ElixirLexKind::KwFn, ElixirTokenKind::KwFn),
            "after" => (ElixirLexKind::KwAfter, ElixirTokenKind::KwAfter),
            "catch" => (ElixirLexKind::KwCatch, ElixirTokenKind::KwCatch),
            "else" => (ElixirLexKind::KwElse, ElixirTokenKind::KwElse),
            "rescue" => (ElixirLexKind::KwRescue, ElixirTokenKind::KwRescue),
            "true" => (ElixirLexKind::KwTrue, ElixirTokenKind::BooleanLex),
            "false" => (ElixirLexKind::KwFalse, ElixirTokenKind::BooleanLex),
            "nil" => (ElixirLexKind::KwNil, ElixirTokenKind::NilLex),
            "and" => (ElixirLexKind::OpKwAnd, ElixirTokenKind::OpKwAnd),
            "or" => (ElixirLexKind::OpKwOr, ElixirTokenKind::OpKwOr),
            "not" => (ElixirLexKind::OpKwNot, ElixirTokenKind::OpKwNot),
            "in" => (ElixirLexKind::OpIn, ElixirTokenKind::OpIn),
            "when" => (ElixirLexKind::OpWhen, ElixirTokenKind::OpWhen),
            _ => (ElixirLexKind::Ident, ElixirTokenKind::IdentifierLex),
        };
        if kind == ElixirLexKind::OpIn
            && self
                .out
                .tokens
                .last()
                .is_some_and(|prev| prev.kind == ElixirLexKind::OpKwNot)
        {
            self.mark_token(ElixirTokenKind::OpNotIn);
        }
        self.mark_token(tok);
        self.push_token(start, self.pos, kind, 0_u8)
    }
}
