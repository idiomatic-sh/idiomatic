//! Elixir operator, colon/atom, and operator-keyword lexing helpers.

use crate::constants::{
    ELIXIR_B2_AND, ELIXIR_B2_ARROW, ELIXIR_B2_CONCAT, ELIXIR_B2_DEFAULT, ELIXIR_B2_EQ,
    ELIXIR_B2_FAT_ARROW, ELIXIR_B2_GE, ELIXIR_B2_LBITSTRING, ELIXIR_B2_LE, ELIXIR_B2_LEFT_ARROW,
    ELIXIR_B2_LT_TILDE, ELIXIR_B2_MINUS_MINUS, ELIXIR_B2_NEQ, ELIXIR_B2_OR, ELIXIR_B2_PIPE,
    ELIXIR_B2_PLUS_PLUS, ELIXIR_B2_POWER, ELIXIR_B2_RANGE, ELIXIR_B2_RBITSTRING,
    ELIXIR_B2_REGEX_MATCH, ELIXIR_B2_STEP, ELIXIR_B3_ARROW_L_TILDE, ELIXIR_B3_ARROW_L3,
    ELIXIR_B3_ARROW_R3, ELIXIR_B3_BIT_AND, ELIXIR_B3_BIT_OR, ELIXIR_B3_BIT_XOR, ELIXIR_B3_CHOICE,
    ELIXIR_B3_ELLIPSIS, ELIXIR_B3_LT_TILDE_GT, ELIXIR_B3_MINUS3, ELIXIR_B3_PLUS3,
    ELIXIR_B3_STRICT_EQ, ELIXIR_B3_STRICT_NEQ, ELIXIR_ERR_CHAR, ELIXIR_ERR_EOF, ELIXIR_ERR_TILDE,
};
use crate::lexer_state::{self, ElixirLexer};
use crate::schema::{ExAsciiByte, ExBytePos, ExSourceBytes, ExSyntaxMsg, ExUnicodeChar, LexFlags};
use crate::syntax::LexFlag;
use crate::tokens::{LexKind, Token};
use crate::unicode_ident;
use ryo_parser::tree::errors::ParseError;

/// Closed match outcome for Elixir operator byte sequences.
enum ElixirOpMatch {
    /// Matched operator with byte length, lex kind, and vocabulary token kind.
    Found(ExBytePos, LexKind, Token),
    /// Byte does not start any valid Elixir operator.
    Unknown,
}

/// 2-byte operator lookup entry.
const OP2_TABLE: [(&[u8; 2], LexKind, Token); 21] = [
    (ELIXIR_B2_PIPE, LexKind::OpPipe, Token::OpPipe),
    (ELIXIR_B2_EQ, LexKind::OpEq, Token::OpEq),
    (ELIXIR_B2_NEQ, LexKind::OpNeq, Token::OpNeq),
    (
        ELIXIR_B2_REGEX_MATCH,
        LexKind::OpRegexMatch,
        Token::OpRegexMatch,
    ),
    (ELIXIR_B2_FAT_ARROW, LexKind::OpFatArrow, Token::OpFatArrow),
    (ELIXIR_B2_LE, LexKind::OpLe, Token::OpLe),
    (ELIXIR_B2_GE, LexKind::OpGe, Token::OpGe),
    (ELIXIR_B2_AND, LexKind::OpAnd, Token::OpAnd),
    (ELIXIR_B2_OR, LexKind::OpOr, Token::OpOr),
    (ELIXIR_B2_POWER, LexKind::OpPower, Token::OpPower),
    (ELIXIR_B2_PLUS_PLUS, LexKind::OpPlusPlus, Token::OpPlusPlus),
    (
        ELIXIR_B2_MINUS_MINUS,
        LexKind::OpMinusMinus,
        Token::OpMinusMinus,
    ),
    (ELIXIR_B2_CONCAT, LexKind::OpConcat, Token::OpConcat),
    (
        ELIXIR_B2_LEFT_ARROW,
        LexKind::OpLeftArrow,
        Token::OpLeftArrow,
    ),
    (ELIXIR_B2_LT_TILDE, LexKind::OpLtTilde, Token::OpLtTilde),
    (ELIXIR_B2_LBITSTRING, LexKind::LBitstring, Token::LBitstring),
    (ELIXIR_B2_RBITSTRING, LexKind::RBitstring, Token::RBitstring),
    (ELIXIR_B2_ARROW, LexKind::OpArrow, Token::OpArrow),
    (ELIXIR_B2_RANGE, LexKind::OpRange, Token::OpRange),
    (ELIXIR_B2_STEP, LexKind::OpStep, Token::OpStep),
    (ELIXIR_B2_DEFAULT, LexKind::OpDefault, Token::OpDefault),
];

/// Lex `~~~`, `~>>`, or `~>` when `~` does not start a sigil.
pub(crate) fn lex_tilde_op(lexer: &mut ElixirLexer<'_, '_>) -> Result<(), ParseError> {
    let start = lexer.pos;
    let b1 = lexer.bytes.0.get(start.0.saturating_add(1_usize)).copied();
    let b2 = lexer.bytes.0.get(start.0.saturating_add(2_usize)).copied();
    let (len, kind, tok) = match (b1, b2) {
        (Some(b'~'), Some(b'~')) => (3_usize, LexKind::OpBitNot, Token::OpBitNot),
        (Some(b'>'), Some(b'>')) => (3_usize, LexKind::OpArrowRTilde, Token::OpArrowRTilde),
        (Some(b'>'), _) => (2_usize, LexKind::OpTildeGt, Token::OpTildeGt),
        _ => {
            return Err(lexer_state::syntax_err(
                start,
                start.add_one(),
                ExSyntaxMsg(ELIXIR_ERR_TILDE),
            ));
        }
    };
    finish_operator_or_keyword(lexer, start, start.add(ExBytePos(len)), kind, tok)
}

/// Lex `::`, `:atom`, `:op`, or bare `:`.
pub(crate) fn lex_colon_or_atom(lexer: &mut ElixirLexer<'_, '_>) -> Result<(), ParseError> {
    let start = lexer.pos;
    let next = start.add_one();
    let Some(&b1) = lexer.bytes.0.get(next.0) else {
        lexer.pos = next;
        lexer.mark_token(Token::Colon);
        return lexer.push_token(start, lexer.pos, LexKind::Colon, LexFlags::EMPTY);
    };
    if b1 == b':' {
        let end = next.add_one();
        return finish_operator_or_keyword(
            lexer,
            start,
            end,
            LexKind::OpDoubleColon,
            Token::OpDoubleColon,
        );
    }
    if b1.is_ascii_alphabetic() || b1 == b'_' {
        lexer.pos = next.add_one();
        consume_atom_tail(lexer);
        lexer.mark_token(Token::AtomLex);
        return lexer.push_token(start, lexer.pos, LexKind::Atom, LexFlags::EMPTY);
    }
    if b1 >= 0x80_u8
        && let Some(ch) = lexer
            .source
            .0
            .get(next.0..)
            .and_then(|tail| tail.chars().next())
        && unicode_ident::is_unicode_atom_start(ExUnicodeChar(ch)) == LexFlag::Yes
    {
        lexer.pos = next.add(ExBytePos(ch.len_utf8()));
        consume_atom_tail(lexer);
        lexer.mark_token(Token::AtomLex);
        return lexer.push_token(start, lexer.pos, LexKind::Atom, LexFlags::EMPTY);
    }
    let op_len = match_atom_operator_len(lexer.bytes, next);
    if op_len.0 > 0_usize {
        lexer.pos = next.add(ExBytePos(op_len.0));
        lexer.mark_token(Token::AtomLex);
        return lexer.push_token(start, lexer.pos, LexKind::Atom, LexFlags::EMPTY);
    }
    lexer.pos = next;
    lexer.mark_token(Token::Colon);
    lexer.push_token(start, lexer.pos, LexKind::Colon, LexFlags::EMPTY)
}

/// Consume unquoted atom continuation bytes (`[a-zA-Z0-9_@]` + optional trailing `?` or `!`).
pub(crate) fn consume_atom_tail(lexer: &mut ElixirLexer<'_, '_>) {
    while let Some(&byte) = lexer.bytes.0.get(lexer.pos.0) {
        if byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'@' {
            lexer.pos = lexer.pos.add_one();
        } else if byte >= 0x80_u8
            && let Some(ch) = lexer
                .source
                .0
                .get(lexer.pos.0..)
                .and_then(|tail| tail.chars().next())
            && unicode_ident::is_unicode_ident_continue(ExUnicodeChar(ch)) == LexFlag::Yes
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

/// Lex an Elixir operator, bitstring delimiter (`<<`, `>>`), or `<<>>:` keyword key.
pub(crate) fn lex_operator(lexer: &mut ElixirLexer<'_, '_>) -> Result<(), ParseError> {
    let start = lexer.pos;
    let Some(&b0) = lexer.bytes.0.get(start.0) else {
        return Err(lexer_state::syntax_err(
            start,
            start,
            ExSyntaxMsg(ELIXIR_ERR_EOF),
        ));
    };
    let b2 = lexer.bytes.0.get(start.0.saturating_add(2_usize)).copied();
    let b3 = lexer.bytes.0.get(start.0.saturating_add(3_usize)).copied();

    let matched = match match_op_3(lexer.bytes, start) {
        ElixirOpMatch::Unknown => match match_op_2(lexer.bytes, start) {
            ElixirOpMatch::Unknown => match_op_1(ExAsciiByte(b0)),
            found @ ElixirOpMatch::Found(..) => found,
        },
        found @ ElixirOpMatch::Found(..) => found,
    };
    let ElixirOpMatch::Found(len, kind, tok) = matched else {
        let err_end = lexer_state::next_char_end(lexer.source, start);
        return Err(lexer_state::syntax_err(
            start,
            err_end,
            ExSyntaxMsg(ELIXIR_ERR_CHAR),
        ));
    };
    if kind == LexKind::LBitstring
        && b2 == Some(b'>')
        && b3 == Some(b'>')
        && lexer_state::has_keyword_colon(lexer.bytes, start.add(ExBytePos(4_usize)))
            == LexFlag::Yes
    {
        lexer.pos = start.add(ExBytePos(5_usize));
        lexer.mark_token(Token::KeywordLex);
        return lexer.push_token(start, lexer.pos, LexKind::Keyword, LexFlags::EMPTY);
    }
    if matches!(kind, LexKind::LBitstring | LexKind::RBitstring) {
        lexer.pos = start.add(ExBytePos(len.0));
        lexer.mark_token(tok);
        return lexer.push_token(start, lexer.pos, kind, LexFlags::EMPTY);
    }
    finish_operator_or_keyword(lexer, start, start.add(ExBytePos(len.0)), kind, tok)
}

/// Emit either a keyword key (when operator is followed by `:` + ws) or the operator.
pub(super) fn finish_operator_or_keyword(
    lexer: &mut ElixirLexer<'_, '_>,
    start: ExBytePos,
    op_end: ExBytePos,
    kind: LexKind,
    tok: Token,
) -> Result<(), ParseError> {
    if lexer_state::has_keyword_colon(lexer.bytes, op_end) == LexFlag::Yes {
        lexer.pos = op_end.add_one();
        lexer.mark_token(Token::KeywordLex);
        return lexer.push_token(start, lexer.pos, LexKind::Keyword, LexFlags::EMPTY);
    }
    lexer.pos = op_end;
    lexer.mark_token(tok);
    lexer.push_token(start, op_end, kind, LexFlags::EMPTY)
}

/// Match 3-byte Elixir operators at `bytes[start..]`.
fn match_op_3(bytes: ExSourceBytes<'_>, start: ExBytePos) -> ElixirOpMatch {
    let Some(tri) = bytes.0.get(start.0..start.0.saturating_add(3_usize)) else {
        return ElixirOpMatch::Unknown;
    };
    let next = bytes.0.get(start.0.saturating_add(3_usize)).copied();
    let Ok(tri_arr) = <&[u8; 3]>::try_from(tri) else {
        return ElixirOpMatch::Unknown;
    };
    match tri_arr {
        ELIXIR_B3_STRICT_EQ => {
            ElixirOpMatch::Found(ExBytePos(3_usize), LexKind::OpStrictEq, Token::OpStrictEq)
        }
        ELIXIR_B3_STRICT_NEQ => {
            ElixirOpMatch::Found(ExBytePos(3_usize), LexKind::OpStrictNeq, Token::OpStrictNeq)
        }
        ELIXIR_B3_BIT_AND => {
            ElixirOpMatch::Found(ExBytePos(3_usize), LexKind::OpBitAnd, Token::OpBitAnd)
        }
        ELIXIR_B3_BIT_OR => {
            ElixirOpMatch::Found(ExBytePos(3_usize), LexKind::OpBitOr, Token::OpBitOr)
        }
        ELIXIR_B3_BIT_XOR => {
            ElixirOpMatch::Found(ExBytePos(3_usize), LexKind::OpBitXor, Token::OpBitXor)
        }
        ELIXIR_B3_PLUS3 => {
            ElixirOpMatch::Found(ExBytePos(3_usize), LexKind::OpPlus3, Token::OpPlus3)
        }
        ELIXIR_B3_MINUS3 => {
            ElixirOpMatch::Found(ExBytePos(3_usize), LexKind::OpMinus3, Token::OpMinus3)
        }
        ELIXIR_B3_ARROW_L3 => {
            ElixirOpMatch::Found(ExBytePos(3_usize), LexKind::OpArrowL3, Token::OpArrowL3)
        }
        ELIXIR_B3_ARROW_L_TILDE => ElixirOpMatch::Found(
            ExBytePos(3_usize),
            LexKind::OpArrowLTilde,
            Token::OpArrowLTilde,
        ),
        ELIXIR_B3_LT_TILDE_GT => {
            ElixirOpMatch::Found(ExBytePos(3_usize), LexKind::OpLtTildeGt, Token::OpLtTildeGt)
        }
        ELIXIR_B3_CHOICE => {
            ElixirOpMatch::Found(ExBytePos(3_usize), LexKind::OpChoice, Token::OpChoice)
        }
        ELIXIR_B3_ARROW_R3 if next != Some(b'>') => {
            ElixirOpMatch::Found(ExBytePos(3_usize), LexKind::OpArrowR3, Token::OpArrowR3)
        }
        ELIXIR_B3_ELLIPSIS => {
            ElixirOpMatch::Found(ExBytePos(3_usize), LexKind::Ellipsis, Token::IdentifierLex)
        }
        _ => ElixirOpMatch::Unknown,
    }
}

/// Match 2-byte Elixir operators at `bytes[start..]`.
fn match_op_2(bytes: ExSourceBytes<'_>, start: ExBytePos) -> ElixirOpMatch {
    let Some(pair) = bytes.0.get(start.0..start.0.saturating_add(2_usize)) else {
        return ElixirOpMatch::Unknown;
    };
    let Ok(pair_arr) = <&[u8; 2]>::try_from(pair) else {
        return ElixirOpMatch::Unknown;
    };
    for &(pat, kind, tok) in &OP2_TABLE {
        if pair_arr == pat {
            return ElixirOpMatch::Found(ExBytePos(2_usize), kind, tok);
        }
    }
    ElixirOpMatch::Unknown
}

/// Match 1-byte Elixir operators starting at `b0`.
const fn match_op_1(b0: ExAsciiByte) -> ElixirOpMatch {
    match b0.0 {
        b'+' => ElixirOpMatch::Found(ExBytePos(1_usize), LexKind::OpPlus, Token::OpPlus),
        b'-' => ElixirOpMatch::Found(ExBytePos(1_usize), LexKind::OpMinus, Token::OpMinus),
        b'*' => ElixirOpMatch::Found(ExBytePos(1_usize), LexKind::OpStar, Token::OpStar),
        b'/' => ElixirOpMatch::Found(ExBytePos(1_usize), LexKind::OpSlash, Token::OpSlash),
        b'<' => ElixirOpMatch::Found(ExBytePos(1_usize), LexKind::OpLt, Token::OpLt),
        b'>' => ElixirOpMatch::Found(ExBytePos(1_usize), LexKind::OpGt, Token::OpGt),
        b'=' => ElixirOpMatch::Found(ExBytePos(1_usize), LexKind::OpMatch, Token::OpMatch),
        b'!' => ElixirOpMatch::Found(ExBytePos(1_usize), LexKind::OpBang, Token::OpBang),
        b'|' => ElixirOpMatch::Found(ExBytePos(1_usize), LexKind::OpBar, Token::OpBar),
        b'&' => ElixirOpMatch::Found(ExBytePos(1_usize), LexKind::OpAmp, Token::OpAmp),
        b'@' => ElixirOpMatch::Found(ExBytePos(1_usize), LexKind::OpAt, Token::OpAt),
        b'^' => ElixirOpMatch::Found(ExBytePos(1_usize), LexKind::OpCaret, Token::OpCaret),
        b'.' => ElixirOpMatch::Found(ExBytePos(1_usize), LexKind::OpDot, Token::OpDot),
        _ => ElixirOpMatch::Unknown,
    }
}

/// Return the byte length of an Elixir operator atom body starting at `pos` (after `:`), or `0`.
fn match_atom_operator_len(bytes: ExSourceBytes<'_>, pos: ExBytePos) -> ExBytePos {
    let Some(&b0) = bytes.0.get(pos.0) else {
        return ExBytePos::ZERO;
    };
    let b1 = bytes.0.get(pos.0.saturating_add(1_usize)).copied();
    let b2 = bytes.0.get(pos.0.saturating_add(2_usize)).copied();
    let b3 = bytes.0.get(pos.0.saturating_add(3_usize)).copied();
    let len = match (b0, b1, b2, b3) {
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
    };
    ExBytePos(len)
}
