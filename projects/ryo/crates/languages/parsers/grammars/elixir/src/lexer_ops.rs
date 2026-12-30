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
use crate::schema::{
    ElixirLexFlags, ExAsciiByte, ExBytePos, ExSourceBytes, ExSyntaxMsg, ExUnicodeChar,
};
use crate::syntax::ElixirFlag;
use crate::tokens::{ElixirLexKind, ElixirTokenKind};
use crate::unicode_ident;
use ryo_parser::ParseError;

/// Closed match outcome for Elixir operator byte sequences.
enum ElixirOpMatch {
    /// Matched operator with byte length, lex kind, and vocabulary token kind.
    Found(ExBytePos, ElixirLexKind, ElixirTokenKind),
    /// Byte does not start any valid Elixir operator.
    Unknown,
}

/// 2-byte operator lookup entry.
const OP2_TABLE: [(&[u8; 2], ElixirLexKind, ElixirTokenKind); 21] = [
    (
        ELIXIR_B2_PIPE,
        ElixirLexKind::OpPipe,
        ElixirTokenKind::OpPipe,
    ),
    (ELIXIR_B2_EQ, ElixirLexKind::OpEq, ElixirTokenKind::OpEq),
    (ELIXIR_B2_NEQ, ElixirLexKind::OpNeq, ElixirTokenKind::OpNeq),
    (
        ELIXIR_B2_REGEX_MATCH,
        ElixirLexKind::OpRegexMatch,
        ElixirTokenKind::OpRegexMatch,
    ),
    (
        ELIXIR_B2_FAT_ARROW,
        ElixirLexKind::OpFatArrow,
        ElixirTokenKind::OpFatArrow,
    ),
    (ELIXIR_B2_LE, ElixirLexKind::OpLe, ElixirTokenKind::OpLe),
    (ELIXIR_B2_GE, ElixirLexKind::OpGe, ElixirTokenKind::OpGe),
    (ELIXIR_B2_AND, ElixirLexKind::OpAnd, ElixirTokenKind::OpAnd),
    (ELIXIR_B2_OR, ElixirLexKind::OpOr, ElixirTokenKind::OpOr),
    (
        ELIXIR_B2_POWER,
        ElixirLexKind::OpPower,
        ElixirTokenKind::OpPower,
    ),
    (
        ELIXIR_B2_PLUS_PLUS,
        ElixirLexKind::OpPlusPlus,
        ElixirTokenKind::OpPlusPlus,
    ),
    (
        ELIXIR_B2_MINUS_MINUS,
        ElixirLexKind::OpMinusMinus,
        ElixirTokenKind::OpMinusMinus,
    ),
    (
        ELIXIR_B2_CONCAT,
        ElixirLexKind::OpConcat,
        ElixirTokenKind::OpConcat,
    ),
    (
        ELIXIR_B2_LEFT_ARROW,
        ElixirLexKind::OpLeftArrow,
        ElixirTokenKind::OpLeftArrow,
    ),
    (
        ELIXIR_B2_LT_TILDE,
        ElixirLexKind::OpLtTilde,
        ElixirTokenKind::OpLtTilde,
    ),
    (
        ELIXIR_B2_LBITSTRING,
        ElixirLexKind::LBitstring,
        ElixirTokenKind::LBitstring,
    ),
    (
        ELIXIR_B2_RBITSTRING,
        ElixirLexKind::RBitstring,
        ElixirTokenKind::RBitstring,
    ),
    (
        ELIXIR_B2_ARROW,
        ElixirLexKind::OpArrow,
        ElixirTokenKind::OpArrow,
    ),
    (
        ELIXIR_B2_RANGE,
        ElixirLexKind::OpRange,
        ElixirTokenKind::OpRange,
    ),
    (
        ELIXIR_B2_STEP,
        ElixirLexKind::OpStep,
        ElixirTokenKind::OpStep,
    ),
    (
        ELIXIR_B2_DEFAULT,
        ElixirLexKind::OpDefault,
        ElixirTokenKind::OpDefault,
    ),
];

/// Lex `~~~`, `~>>`, or `~>` when `~` does not start a sigil.
pub(crate) fn lex_tilde_op(lexer: &mut ElixirLexer<'_, '_>) -> Result<(), ParseError> {
    let start = lexer.pos;
    let b1 = lexer.bytes.0.get(start.0.saturating_add(1_usize)).copied();
    let b2 = lexer.bytes.0.get(start.0.saturating_add(2_usize)).copied();
    let (len, kind, tok) = match (b1, b2) {
        (Some(b'~'), Some(b'~')) => (3_usize, ElixirLexKind::OpBitNot, ElixirTokenKind::OpBitNot),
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
        lexer.mark_token(ElixirTokenKind::Colon);
        return lexer.push_token(
            start,
            lexer.pos,
            ElixirLexKind::Colon,
            ElixirLexFlags::EMPTY,
        );
    };
    if b1 == b':' {
        let end = next.add_one();
        return finish_operator_or_keyword(
            lexer,
            start,
            end,
            ElixirLexKind::OpDoubleColon,
            ElixirTokenKind::OpDoubleColon,
        );
    }
    if b1.is_ascii_alphabetic() || b1 == b'_' {
        lexer.pos = next.add_one();
        consume_atom_tail(lexer);
        lexer.mark_token(ElixirTokenKind::AtomLex);
        return lexer.push_token(start, lexer.pos, ElixirLexKind::Atom, ElixirLexFlags::EMPTY);
    }
    if b1 >= 0x80_u8
        && let Some(ch) = lexer
            .source
            .0
            .get(next.0..)
            .and_then(|tail| tail.chars().next())
        && unicode_ident::is_unicode_atom_start(ExUnicodeChar(ch)) == ElixirFlag::Yes
    {
        lexer.pos = next.add(ExBytePos(ch.len_utf8()));
        consume_atom_tail(lexer);
        lexer.mark_token(ElixirTokenKind::AtomLex);
        return lexer.push_token(start, lexer.pos, ElixirLexKind::Atom, ElixirLexFlags::EMPTY);
    }
    let op_len = match_atom_operator_len(lexer.bytes, next);
    if op_len.0 > 0_usize {
        lexer.pos = next.add(ExBytePos(op_len.0));
        lexer.mark_token(ElixirTokenKind::AtomLex);
        return lexer.push_token(start, lexer.pos, ElixirLexKind::Atom, ElixirLexFlags::EMPTY);
    }
    lexer.pos = next;
    lexer.mark_token(ElixirTokenKind::Colon);
    lexer.push_token(
        start,
        lexer.pos,
        ElixirLexKind::Colon,
        ElixirLexFlags::EMPTY,
    )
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
    if kind == ElixirLexKind::LBitstring
        && b2 == Some(b'>')
        && b3 == Some(b'>')
        && lexer_state::has_keyword_colon(lexer.bytes, start.add(ExBytePos(4_usize)))
            == ElixirFlag::Yes
    {
        lexer.pos = start.add(ExBytePos(5_usize));
        lexer.mark_token(ElixirTokenKind::KeywordLex);
        return lexer.push_token(
            start,
            lexer.pos,
            ElixirLexKind::Keyword,
            ElixirLexFlags::EMPTY,
        );
    }
    if matches!(kind, ElixirLexKind::LBitstring | ElixirLexKind::RBitstring) {
        lexer.pos = start.add(ExBytePos(len.0));
        lexer.mark_token(tok);
        return lexer.push_token(start, lexer.pos, kind, ElixirLexFlags::EMPTY);
    }
    finish_operator_or_keyword(lexer, start, start.add(ExBytePos(len.0)), kind, tok)
}

/// Emit either a keyword key (when operator is followed by `:` + ws) or the operator.
pub(super) fn finish_operator_or_keyword(
    lexer: &mut ElixirLexer<'_, '_>,
    start: ExBytePos,
    op_end: ExBytePos,
    kind: ElixirLexKind,
    tok: ElixirTokenKind,
) -> Result<(), ParseError> {
    if lexer_state::has_keyword_colon(lexer.bytes, op_end) == ElixirFlag::Yes {
        lexer.pos = op_end.add_one();
        lexer.mark_token(ElixirTokenKind::KeywordLex);
        return lexer.push_token(
            start,
            lexer.pos,
            ElixirLexKind::Keyword,
            ElixirLexFlags::EMPTY,
        );
    }
    lexer.pos = op_end;
    lexer.mark_token(tok);
    lexer.push_token(start, op_end, kind, ElixirLexFlags::EMPTY)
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
        ELIXIR_B3_STRICT_EQ => ElixirOpMatch::Found(
            ExBytePos(3_usize),
            ElixirLexKind::OpStrictEq,
            ElixirTokenKind::OpStrictEq,
        ),
        ELIXIR_B3_STRICT_NEQ => ElixirOpMatch::Found(
            ExBytePos(3_usize),
            ElixirLexKind::OpStrictNeq,
            ElixirTokenKind::OpStrictNeq,
        ),
        ELIXIR_B3_BIT_AND => ElixirOpMatch::Found(
            ExBytePos(3_usize),
            ElixirLexKind::OpBitAnd,
            ElixirTokenKind::OpBitAnd,
        ),
        ELIXIR_B3_BIT_OR => ElixirOpMatch::Found(
            ExBytePos(3_usize),
            ElixirLexKind::OpBitOr,
            ElixirTokenKind::OpBitOr,
        ),
        ELIXIR_B3_BIT_XOR => ElixirOpMatch::Found(
            ExBytePos(3_usize),
            ElixirLexKind::OpBitXor,
            ElixirTokenKind::OpBitXor,
        ),
        ELIXIR_B3_PLUS3 => ElixirOpMatch::Found(
            ExBytePos(3_usize),
            ElixirLexKind::OpPlus3,
            ElixirTokenKind::OpPlus3,
        ),
        ELIXIR_B3_MINUS3 => ElixirOpMatch::Found(
            ExBytePos(3_usize),
            ElixirLexKind::OpMinus3,
            ElixirTokenKind::OpMinus3,
        ),
        ELIXIR_B3_ARROW_L3 => ElixirOpMatch::Found(
            ExBytePos(3_usize),
            ElixirLexKind::OpArrowL3,
            ElixirTokenKind::OpArrowL3,
        ),
        ELIXIR_B3_ARROW_L_TILDE => ElixirOpMatch::Found(
            ExBytePos(3_usize),
            ElixirLexKind::OpArrowLTilde,
            ElixirTokenKind::OpArrowLTilde,
        ),
        ELIXIR_B3_LT_TILDE_GT => ElixirOpMatch::Found(
            ExBytePos(3_usize),
            ElixirLexKind::OpLtTildeGt,
            ElixirTokenKind::OpLtTildeGt,
        ),
        ELIXIR_B3_CHOICE => ElixirOpMatch::Found(
            ExBytePos(3_usize),
            ElixirLexKind::OpChoice,
            ElixirTokenKind::OpChoice,
        ),
        ELIXIR_B3_ARROW_R3 if next != Some(b'>') => ElixirOpMatch::Found(
            ExBytePos(3_usize),
            ElixirLexKind::OpArrowR3,
            ElixirTokenKind::OpArrowR3,
        ),
        ELIXIR_B3_ELLIPSIS => ElixirOpMatch::Found(
            ExBytePos(3_usize),
            ElixirLexKind::Ellipsis,
            ElixirTokenKind::IdentifierLex,
        ),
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
        b'+' => ElixirOpMatch::Found(
            ExBytePos(1_usize),
            ElixirLexKind::OpPlus,
            ElixirTokenKind::OpPlus,
        ),
        b'-' => ElixirOpMatch::Found(
            ExBytePos(1_usize),
            ElixirLexKind::OpMinus,
            ElixirTokenKind::OpMinus,
        ),
        b'*' => ElixirOpMatch::Found(
            ExBytePos(1_usize),
            ElixirLexKind::OpStar,
            ElixirTokenKind::OpStar,
        ),
        b'/' => ElixirOpMatch::Found(
            ExBytePos(1_usize),
            ElixirLexKind::OpSlash,
            ElixirTokenKind::OpSlash,
        ),
        b'<' => ElixirOpMatch::Found(
            ExBytePos(1_usize),
            ElixirLexKind::OpLt,
            ElixirTokenKind::OpLt,
        ),
        b'>' => ElixirOpMatch::Found(
            ExBytePos(1_usize),
            ElixirLexKind::OpGt,
            ElixirTokenKind::OpGt,
        ),
        b'=' => ElixirOpMatch::Found(
            ExBytePos(1_usize),
            ElixirLexKind::OpMatch,
            ElixirTokenKind::OpMatch,
        ),
        b'!' => ElixirOpMatch::Found(
            ExBytePos(1_usize),
            ElixirLexKind::OpBang,
            ElixirTokenKind::OpBang,
        ),
        b'|' => ElixirOpMatch::Found(
            ExBytePos(1_usize),
            ElixirLexKind::OpBar,
            ElixirTokenKind::OpBar,
        ),
        b'&' => ElixirOpMatch::Found(
            ExBytePos(1_usize),
            ElixirLexKind::OpAmp,
            ElixirTokenKind::OpAmp,
        ),
        b'@' => ElixirOpMatch::Found(
            ExBytePos(1_usize),
            ElixirLexKind::OpAt,
            ElixirTokenKind::OpAt,
        ),
        b'^' => ElixirOpMatch::Found(
            ExBytePos(1_usize),
            ElixirLexKind::OpCaret,
            ElixirTokenKind::OpCaret,
        ),
        b'.' => ElixirOpMatch::Found(
            ExBytePos(1_usize),
            ElixirLexKind::OpDot,
            ElixirTokenKind::OpDot,
        ),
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
