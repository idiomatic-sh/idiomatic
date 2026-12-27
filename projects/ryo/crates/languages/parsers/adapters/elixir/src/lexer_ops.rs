//! Elixir operator, colon/atom, and operator-keyword lexing helpers.

use crate::lexer::{ElixirLexer, syntax_err};
use crate::lexer_quoted::{has_keyword_colon, next_char_end};
use crate::syntax::ElixirFlag;
use crate::tokens::{ElixirLexKind, ElixirTokenKind};
use crate::unicode_ident::{is_unicode_atom_start, is_unicode_ident_continue};
use ryo_parser::ParseError;

/// Closed match outcome for Elixir operator byte sequences.
enum ElixirOpMatch {
    /// Matched operator with byte length, lex kind, and vocabulary token kind.
    Found(usize, ElixirLexKind, ElixirTokenKind),
    /// Byte does not start any valid Elixir operator.
    Unknown,
}

/// Internal operator, colon, and atom-tail scanners on [`ElixirLexer`].
pub(crate) trait ElixirOpScan {
    /// Lex `~~~`, `~>>`, or `~>` when `~` does not start a sigil.
    fn lex_tilde_op(&mut self) -> Result<(), ParseError>;
    /// Lex `::`, `:atom`, `:op`, or bare `:`.
    fn lex_colon_or_atom(&mut self) -> Result<(), ParseError>;
    /// Consume unquoted atom continuation bytes (`[a-zA-Z0-9_@]` + optional trailing `?` or `!`).
    fn consume_atom_tail(&mut self);
    /// Lex an Elixir operator, bitstring delimiter (`<<`, `>>`), or `<<>>:` keyword key.
    fn lex_operator(&mut self) -> Result<(), ParseError>;
}

/// Private helper operations for [`ElixirOpScan`].
trait ElixirOpHelper {
    /// Emit either a keyword key (when operator is followed by `:` + ws) or the operator.
    fn finish_operator_or_keyword(
        &mut self,
        start: usize,
        op_end: usize,
        kind: ElixirLexKind,
        tok: ElixirTokenKind,
    ) -> Result<(), ParseError>;
}

impl ElixirOpScan for ElixirLexer<'_, '_> {
    fn lex_tilde_op(&mut self) -> Result<(), ParseError> {
        let start = self.pos;
        let b1 = self.bytes.get(start.saturating_add(1_usize)).copied();
        let b2 = self.bytes.get(start.saturating_add(2_usize)).copied();
        let (len, kind, tok) = match (b1, b2) {
            (Some(b'~'), Some(b'~')) => {
                (3_usize, ElixirLexKind::OpBitNot, ElixirTokenKind::OpBitNot)
            }
            (Some(b'>'), Some(b'>')) => (
                3_usize,
                ElixirLexKind::OpArrowRTilde,
                ElixirTokenKind::OpArrowRTilde,
            ),
            (Some(b'>'), _) => (
                2_usize,
                ElixirLexKind::OpTildeGt,
                ElixirTokenKind::OpTildeGt,
            ),
            _ => {
                return Err(syntax_err(
                    start,
                    start.saturating_add(1_usize),
                    "unexpected `~` token",
                ));
            }
        };
        self.finish_operator_or_keyword(start, start.saturating_add(len), kind, tok)
    }

    fn lex_colon_or_atom(&mut self) -> Result<(), ParseError> {
        let start = self.pos;
        let next = start.saturating_add(1_usize);
        let Some(&b1) = self.bytes.get(next) else {
            self.pos = next;
            self.mark_token(ElixirTokenKind::Colon);
            return self.push_token(start, self.pos, ElixirLexKind::Colon, 0_u8);
        };
        if b1 == b':' {
            let end = next.saturating_add(1_usize);
            return self.finish_operator_or_keyword(
                start,
                end,
                ElixirLexKind::OpDoubleColon,
                ElixirTokenKind::OpDoubleColon,
            );
        }
        if b1.is_ascii_alphabetic() || b1 == b'_' {
            self.pos = next.saturating_add(1_usize);
            self.consume_atom_tail();
            self.mark_token(ElixirTokenKind::AtomLex);
            return self.push_token(start, self.pos, ElixirLexKind::Atom, 0_u8);
        }
        if b1 >= 0x80_u8
            && let Some(ch) = self.source.get(next..).and_then(|tail| tail.chars().next())
            && is_unicode_atom_start(ch) == ElixirFlag::Yes
        {
            self.pos = next.saturating_add(ch.len_utf8());
            self.consume_atom_tail();
            self.mark_token(ElixirTokenKind::AtomLex);
            return self.push_token(start, self.pos, ElixirLexKind::Atom, 0_u8);
        }
        let op_len = match_atom_operator_len(self.bytes, next);
        if op_len > 0_usize {
            self.pos = next.saturating_add(op_len);
            self.mark_token(ElixirTokenKind::AtomLex);
            return self.push_token(start, self.pos, ElixirLexKind::Atom, 0_u8);
        }
        self.pos = next;
        self.mark_token(ElixirTokenKind::Colon);
        self.push_token(start, self.pos, ElixirLexKind::Colon, 0_u8)
    }

    fn consume_atom_tail(&mut self) {
        while let Some(&byte) = self.bytes.get(self.pos) {
            if byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'@' {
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

    fn lex_operator(&mut self) -> Result<(), ParseError> {
        let start = self.pos;
        let Some(&b0) = self.bytes.get(start) else {
            return Err(syntax_err(start, start, "unexpected end of input"));
        };
        let b2 = self.bytes.get(start.saturating_add(2_usize)).copied();
        let b3 = self.bytes.get(start.saturating_add(3_usize)).copied();

        let matched = match match_op_3(self.bytes, start) {
            ElixirOpMatch::Unknown => match match_op_2(self.bytes, start) {
                ElixirOpMatch::Unknown => match_op_1(b0),
                found @ ElixirOpMatch::Found(..) => found,
            },
            found @ ElixirOpMatch::Found(..) => found,
        };
        let ElixirOpMatch::Found(len, kind, tok) = matched else {
            let err_end = next_char_end(self.source, start);
            return Err(syntax_err(start, err_end, "unexpected character"));
        };
        if kind == ElixirLexKind::LBitstring
            && b2 == Some(b'>')
            && b3 == Some(b'>')
            && has_keyword_colon(self.bytes, start.saturating_add(4_usize)) == ElixirFlag::Yes
        {
            self.pos = start.saturating_add(5_usize);
            self.mark_token(ElixirTokenKind::KeywordLex);
            return self.push_token(start, self.pos, ElixirLexKind::Keyword, 0_u8);
        }
        if matches!(kind, ElixirLexKind::LBitstring | ElixirLexKind::RBitstring) {
            self.pos = start.saturating_add(len);
            self.mark_token(tok);
            return self.push_token(start, self.pos, kind, 0_u8);
        }
        self.finish_operator_or_keyword(start, start.saturating_add(len), kind, tok)
    }
}

impl ElixirOpHelper for ElixirLexer<'_, '_> {
    fn finish_operator_or_keyword(
        &mut self,
        start: usize,
        op_end: usize,
        kind: ElixirLexKind,
        tok: ElixirTokenKind,
    ) -> Result<(), ParseError> {
        if has_keyword_colon(self.bytes, op_end) == ElixirFlag::Yes {
            self.pos = op_end.saturating_add(1_usize);
            self.mark_token(ElixirTokenKind::KeywordLex);
            return self.push_token(start, self.pos, ElixirLexKind::Keyword, 0_u8);
        }
        self.pos = op_end;
        self.mark_token(tok);
        self.push_token(start, op_end, kind, 0_u8)
    }
}

/// Match 3-byte Elixir operators at `bytes[start..]`.
fn match_op_3(bytes: &[u8], start: usize) -> ElixirOpMatch {
    let Some(tri) = bytes.get(start..start.saturating_add(3_usize)) else {
        return ElixirOpMatch::Unknown;
    };
    let next = bytes.get(start.saturating_add(3_usize)).copied();
    match tri {
        b"===" => ElixirOpMatch::Found(
            3_usize,
            ElixirLexKind::OpStrictEq,
            ElixirTokenKind::OpStrictEq,
        ),
        b"!==" => ElixirOpMatch::Found(
            3_usize,
            ElixirLexKind::OpStrictNeq,
            ElixirTokenKind::OpStrictNeq,
        ),
        b"&&&" => ElixirOpMatch::Found(3_usize, ElixirLexKind::OpBitAnd, ElixirTokenKind::OpBitAnd),
        b"|||" => ElixirOpMatch::Found(3_usize, ElixirLexKind::OpBitOr, ElixirTokenKind::OpBitOr),
        b"^^^" => ElixirOpMatch::Found(3_usize, ElixirLexKind::OpBitXor, ElixirTokenKind::OpBitXor),
        b"+++" => ElixirOpMatch::Found(3_usize, ElixirLexKind::OpPlus3, ElixirTokenKind::OpPlus3),
        b"---" => ElixirOpMatch::Found(3_usize, ElixirLexKind::OpMinus3, ElixirTokenKind::OpMinus3),
        b"<<<" => ElixirOpMatch::Found(
            3_usize,
            ElixirLexKind::OpArrowL3,
            ElixirTokenKind::OpArrowL3,
        ),
        b"<<~" => ElixirOpMatch::Found(
            3_usize,
            ElixirLexKind::OpArrowLTilde,
            ElixirTokenKind::OpArrowLTilde,
        ),
        b"<~>" => ElixirOpMatch::Found(
            3_usize,
            ElixirLexKind::OpLtTildeGt,
            ElixirTokenKind::OpLtTildeGt,
        ),
        b"<|>" => ElixirOpMatch::Found(3_usize, ElixirLexKind::OpChoice, ElixirTokenKind::OpChoice),
        b">>>" if next != Some(b'>') => ElixirOpMatch::Found(
            3_usize,
            ElixirLexKind::OpArrowR3,
            ElixirTokenKind::OpArrowR3,
        ),
        b"..." => ElixirOpMatch::Found(
            3_usize,
            ElixirLexKind::Ellipsis,
            ElixirTokenKind::IdentifierLex,
        ),
        _ => ElixirOpMatch::Unknown,
    }
}

/// Match 2-byte Elixir operators at `bytes[start..]`.
fn match_op_2(bytes: &[u8], start: usize) -> ElixirOpMatch {
    let Some(pair) = bytes.get(start..start.saturating_add(2_usize)) else {
        return ElixirOpMatch::Unknown;
    };
    match pair {
        b"|>" => ElixirOpMatch::Found(2_usize, ElixirLexKind::OpPipe, ElixirTokenKind::OpPipe),
        b"==" => ElixirOpMatch::Found(2_usize, ElixirLexKind::OpEq, ElixirTokenKind::OpEq),
        b"!=" => ElixirOpMatch::Found(2_usize, ElixirLexKind::OpNeq, ElixirTokenKind::OpNeq),
        b"=~" => ElixirOpMatch::Found(
            2_usize,
            ElixirLexKind::OpRegexMatch,
            ElixirTokenKind::OpRegexMatch,
        ),
        b"=>" => ElixirOpMatch::Found(
            2_usize,
            ElixirLexKind::OpFatArrow,
            ElixirTokenKind::OpFatArrow,
        ),
        b"<=" => ElixirOpMatch::Found(2_usize, ElixirLexKind::OpLe, ElixirTokenKind::OpLe),
        b">=" => ElixirOpMatch::Found(2_usize, ElixirLexKind::OpGe, ElixirTokenKind::OpGe),
        b"&&" => ElixirOpMatch::Found(2_usize, ElixirLexKind::OpAnd, ElixirTokenKind::OpAnd),
        b"||" => ElixirOpMatch::Found(2_usize, ElixirLexKind::OpOr, ElixirTokenKind::OpOr),
        b"**" => ElixirOpMatch::Found(2_usize, ElixirLexKind::OpPower, ElixirTokenKind::OpPower),
        b"++" => ElixirOpMatch::Found(
            2_usize,
            ElixirLexKind::OpPlusPlus,
            ElixirTokenKind::OpPlusPlus,
        ),
        b"--" => ElixirOpMatch::Found(
            2_usize,
            ElixirLexKind::OpMinusMinus,
            ElixirTokenKind::OpMinusMinus,
        ),
        b"<>" => ElixirOpMatch::Found(2_usize, ElixirLexKind::OpConcat, ElixirTokenKind::OpConcat),
        b"<-" => ElixirOpMatch::Found(
            2_usize,
            ElixirLexKind::OpLeftArrow,
            ElixirTokenKind::OpLeftArrow,
        ),
        b"<~" => ElixirOpMatch::Found(
            2_usize,
            ElixirLexKind::OpLtTilde,
            ElixirTokenKind::OpLtTilde,
        ),
        b"<<" => ElixirOpMatch::Found(
            2_usize,
            ElixirLexKind::LBitstring,
            ElixirTokenKind::LBitstring,
        ),
        b">>" => ElixirOpMatch::Found(
            2_usize,
            ElixirLexKind::RBitstring,
            ElixirTokenKind::RBitstring,
        ),
        b"->" => ElixirOpMatch::Found(2_usize, ElixirLexKind::OpArrow, ElixirTokenKind::OpArrow),
        b".." => ElixirOpMatch::Found(2_usize, ElixirLexKind::OpRange, ElixirTokenKind::OpRange),
        b"//" => ElixirOpMatch::Found(2_usize, ElixirLexKind::OpStep, ElixirTokenKind::OpStep),
        b"\\\\" => ElixirOpMatch::Found(
            2_usize,
            ElixirLexKind::OpDefault,
            ElixirTokenKind::OpDefault,
        ),
        _ => ElixirOpMatch::Unknown,
    }
}

/// Match 1-byte Elixir operators starting at `b0`.
const fn match_op_1(b0: u8) -> ElixirOpMatch {
    match b0 {
        b'+' => ElixirOpMatch::Found(1_usize, ElixirLexKind::OpPlus, ElixirTokenKind::OpPlus),
        b'-' => ElixirOpMatch::Found(1_usize, ElixirLexKind::OpMinus, ElixirTokenKind::OpMinus),
        b'*' => ElixirOpMatch::Found(1_usize, ElixirLexKind::OpStar, ElixirTokenKind::OpStar),
        b'/' => ElixirOpMatch::Found(1_usize, ElixirLexKind::OpSlash, ElixirTokenKind::OpSlash),
        b'<' => ElixirOpMatch::Found(1_usize, ElixirLexKind::OpLt, ElixirTokenKind::OpLt),
        b'>' => ElixirOpMatch::Found(1_usize, ElixirLexKind::OpGt, ElixirTokenKind::OpGt),
        b'=' => ElixirOpMatch::Found(1_usize, ElixirLexKind::OpMatch, ElixirTokenKind::OpMatch),
        b'!' => ElixirOpMatch::Found(1_usize, ElixirLexKind::OpBang, ElixirTokenKind::OpBang),
        b'|' => ElixirOpMatch::Found(1_usize, ElixirLexKind::OpBar, ElixirTokenKind::OpBar),
        b'&' => ElixirOpMatch::Found(1_usize, ElixirLexKind::OpAmp, ElixirTokenKind::OpAmp),
        b'@' => ElixirOpMatch::Found(1_usize, ElixirLexKind::OpAt, ElixirTokenKind::OpAt),
        b'^' => ElixirOpMatch::Found(1_usize, ElixirLexKind::OpCaret, ElixirTokenKind::OpCaret),
        b'.' => ElixirOpMatch::Found(1_usize, ElixirLexKind::OpDot, ElixirTokenKind::OpDot),
        _ => ElixirOpMatch::Unknown,
    }
}

/// Return the byte length of an Elixir operator atom body starting at `pos` (after `:`), or `0`.
fn match_atom_operator_len(bytes: &[u8], pos: usize) -> usize {
    let Some(&b0) = bytes.get(pos) else {
        return 0_usize;
    };
    let b1 = bytes.get(pos.saturating_add(1_usize)).copied();
    let b2 = bytes.get(pos.saturating_add(2_usize)).copied();
    let b3 = bytes.get(pos.saturating_add(3_usize)).copied();
    match (b0, b1, b2, b3) {
        (b'<', Some(b'<'), Some(b'>'), Some(b'>')) | (b'.', Some(b'.'), Some(b'/'), Some(b'/')) => {
            4_usize
        }
        (b'%', Some(b'{'), Some(b'}'), _)
        | (b'=' | b'!', Some(b'='), Some(b'='), _)
        | (b'&', Some(b'&'), Some(b'&'), _)
        | (b'|', Some(b'|'), Some(b'|'), _)
        | (b'^', Some(b'^'), Some(b'^'), _)
        | (b'~', Some(b'~'), Some(b'~'), _)
        | (b'+', Some(b'+'), Some(b'+'), _)
        | (b'-', Some(b'-'), Some(b'-'), _)
        | (b'<', Some(b'<'), Some(b'<' | b'~'), _)
        | (b'>' | b'~', Some(b'>'), Some(b'>'), _)
        | (b'<', Some(b'~' | b'|'), Some(b'>'), _)
        | (b'.', Some(b'.'), Some(b'.'), _) => 3_usize,
        (b'{', Some(b'}'), _, _)
        | (b'|' | b'=' | b'<' | b'-' | b'~' | b'>', Some(b'>'), _, _)
        | (b'=' | b'!' | b'<' | b'>', Some(b'='), _, _)
        | (b'=' | b'<', Some(b'~'), _, _)
        | (b'&', Some(b'&'), _, _)
        | (b'|', Some(b'|'), _, _)
        | (b'*', Some(b'*'), _, _)
        | (b'+', Some(b'+'), _, _)
        | (b'-' | b'<', Some(b'-'), _, _)
        | (b'.', Some(b'.'), _, _)
        | (b'/', Some(b'/'), _, _)
        | (b'\\', Some(b'\\'), _, _)
        | (b':', Some(b':'), _, _)
        | (b'<', Some(b'<'), _, _) => 2_usize,
        (
            b'+' | b'-' | b'*' | b'/' | b'<' | b'>' | b'=' | b'!' | b'|' | b'&' | b'@' | b'^'
            | b'.' | b'%',
            _,
            _,
            _,
        ) => 1_usize,
        _ => 0_usize,
    }
}
