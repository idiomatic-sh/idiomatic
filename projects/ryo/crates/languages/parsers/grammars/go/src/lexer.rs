//! Single-pass pure-Rust Go 1.24 lexer with exact ASI and 128-bit `GoTokenMask` accumulation.

use crate::constants::{
    BYTES_PER_TOKEN_ESTIMATE, GO_BOM, GO_ERR_INVALID_OP, GO_ERR_UNEXPECTED_CHAR, MIN_TOKEN_CAP,
};
use crate::lexer_lit;
use crate::lexer_state::{self, GoAsiTrigger, GoLexer, GoPeekByte};
use crate::schema::{
    GoAsciiByte, GoByteCount, GoBytePos, GoLexFlags, GoSourceBytes, GoSourceSlice, GoSyntaxMsg,
};
use crate::syntax::GoWhitespacePresence;
use crate::tokens::{GoLexKind, GoLexToken, GoParseSummary, GoTokenKind, GoTokenMask};
use ryo_parser::{ParseError, ParserSource};

/// Outcome of classifying a Go operator byte sequence.
enum GoOpMatch {
    /// Matched operator kind, vocabulary token, and byte width.
    Found(GoLexKind, GoTokenKind, GoByteCount),
    /// Unrecognized operator byte.
    Invalid,
}

/// Classify arithmetic and bitwise Go operators (`+`, `-`, `*`, `/`, `%`, `&`, `|`, `^`).
#[inline]
const fn classify_arith_op(byte: GoAsciiByte, next: GoPeekByte, third: GoPeekByte) -> GoOpMatch {
    match (byte.0, next, third) {
        (b'+', GoPeekByte::Byte(GoAsciiByte(b'=')), _) => GoOpMatch::Found(
            GoLexKind::AddAssign,
            GoTokenKind::AddAssign,
            GoByteCount(2_usize),
        ),
        (b'+', GoPeekByte::Byte(GoAsciiByte(b'+')), _) => {
            GoOpMatch::Found(GoLexKind::Inc, GoTokenKind::Inc, GoByteCount(2_usize))
        }
        (b'+', _, _) => GoOpMatch::Found(GoLexKind::Add, GoTokenKind::Add, GoByteCount(1_usize)),
        (b'-', GoPeekByte::Byte(GoAsciiByte(b'=')), _) => GoOpMatch::Found(
            GoLexKind::SubAssign,
            GoTokenKind::SubAssign,
            GoByteCount(2_usize),
        ),
        (b'-', GoPeekByte::Byte(GoAsciiByte(b'-')), _) => {
            GoOpMatch::Found(GoLexKind::Dec, GoTokenKind::Dec, GoByteCount(2_usize))
        }
        (b'-', _, _) => GoOpMatch::Found(GoLexKind::Sub, GoTokenKind::Sub, GoByteCount(1_usize)),
        (b'*', GoPeekByte::Byte(GoAsciiByte(b'=')), _) => GoOpMatch::Found(
            GoLexKind::MulAssign,
            GoTokenKind::MulAssign,
            GoByteCount(2_usize),
        ),
        (b'*', _, _) => GoOpMatch::Found(GoLexKind::Mul, GoTokenKind::Mul, GoByteCount(1_usize)),
        (b'/', GoPeekByte::Byte(GoAsciiByte(b'=')), _) => GoOpMatch::Found(
            GoLexKind::QuoAssign,
            GoTokenKind::QuoAssign,
            GoByteCount(2_usize),
        ),
        (b'/', _, _) => GoOpMatch::Found(GoLexKind::Quo, GoTokenKind::Quo, GoByteCount(1_usize)),
        (b'%', GoPeekByte::Byte(GoAsciiByte(b'=')), _) => GoOpMatch::Found(
            GoLexKind::RemAssign,
            GoTokenKind::RemAssign,
            GoByteCount(2_usize),
        ),
        (b'%', _, _) => GoOpMatch::Found(GoLexKind::Rem, GoTokenKind::Rem, GoByteCount(1_usize)),
        (b'&', GoPeekByte::Byte(GoAsciiByte(b'^')), GoPeekByte::Byte(GoAsciiByte(b'='))) => {
            GoOpMatch::Found(
                GoLexKind::AndNotAssign,
                GoTokenKind::AndNotAssign,
                GoByteCount(3_usize),
            )
        }
        (b'&', GoPeekByte::Byte(GoAsciiByte(b'^')), _) => {
            GoOpMatch::Found(GoLexKind::AndNot, GoTokenKind::AndNot, GoByteCount(2_usize))
        }
        (b'&', GoPeekByte::Byte(GoAsciiByte(b'&')), _) => {
            GoOpMatch::Found(GoLexKind::Land, GoTokenKind::Land, GoByteCount(2_usize))
        }
        (b'&', GoPeekByte::Byte(GoAsciiByte(b'=')), _) => GoOpMatch::Found(
            GoLexKind::AndAssign,
            GoTokenKind::AndAssign,
            GoByteCount(2_usize),
        ),
        (b'&', _, _) => GoOpMatch::Found(GoLexKind::And, GoTokenKind::And, GoByteCount(1_usize)),
        (b'|', GoPeekByte::Byte(GoAsciiByte(b'|')), _) => {
            GoOpMatch::Found(GoLexKind::Lor, GoTokenKind::Lor, GoByteCount(2_usize))
        }
        (b'|', GoPeekByte::Byte(GoAsciiByte(b'=')), _) => GoOpMatch::Found(
            GoLexKind::OrAssign,
            GoTokenKind::OrAssign,
            GoByteCount(2_usize),
        ),
        (b'|', _, _) => GoOpMatch::Found(GoLexKind::Or, GoTokenKind::Or, GoByteCount(1_usize)),
        (b'^', GoPeekByte::Byte(GoAsciiByte(b'=')), _) => GoOpMatch::Found(
            GoLexKind::XorAssign,
            GoTokenKind::XorAssign,
            GoByteCount(2_usize),
        ),
        (b'^', _, _) => GoOpMatch::Found(GoLexKind::Xor, GoTokenKind::Xor, GoByteCount(1_usize)),
        _ => GoOpMatch::Invalid,
    }
}

/// Classify relational, channel, assignment, and punctuation operators.
#[inline]
const fn classify_operator(byte: GoAsciiByte, next: GoPeekByte, third: GoPeekByte) -> GoOpMatch {
    match (byte.0, next, third) {
        (b'<', GoPeekByte::Byte(GoAsciiByte(b'<')), GoPeekByte::Byte(GoAsciiByte(b'='))) => {
            GoOpMatch::Found(
                GoLexKind::ShlAssign,
                GoTokenKind::ShlAssign,
                GoByteCount(3_usize),
            )
        }
        (b'<', GoPeekByte::Byte(GoAsciiByte(b'<')), _) => {
            GoOpMatch::Found(GoLexKind::Shl, GoTokenKind::Shl, GoByteCount(2_usize))
        }
        (b'<', GoPeekByte::Byte(GoAsciiByte(b'-')), _) => {
            GoOpMatch::Found(GoLexKind::Arrow, GoTokenKind::Arrow, GoByteCount(2_usize))
        }
        (b'<', GoPeekByte::Byte(GoAsciiByte(b'=')), _) => {
            GoOpMatch::Found(GoLexKind::Leq, GoTokenKind::Leq, GoByteCount(2_usize))
        }
        (b'<', _, _) => GoOpMatch::Found(GoLexKind::Lss, GoTokenKind::Lss, GoByteCount(1_usize)),
        (b'>', GoPeekByte::Byte(GoAsciiByte(b'>')), GoPeekByte::Byte(GoAsciiByte(b'='))) => {
            GoOpMatch::Found(
                GoLexKind::ShrAssign,
                GoTokenKind::ShrAssign,
                GoByteCount(3_usize),
            )
        }
        (b'>', GoPeekByte::Byte(GoAsciiByte(b'>')), _) => {
            GoOpMatch::Found(GoLexKind::Shr, GoTokenKind::Shr, GoByteCount(2_usize))
        }
        (b'>', GoPeekByte::Byte(GoAsciiByte(b'=')), _) => {
            GoOpMatch::Found(GoLexKind::Geq, GoTokenKind::Geq, GoByteCount(2_usize))
        }
        (b'>', _, _) => GoOpMatch::Found(GoLexKind::Gtr, GoTokenKind::Gtr, GoByteCount(1_usize)),
        (b'=', GoPeekByte::Byte(GoAsciiByte(b'=')), _) => {
            GoOpMatch::Found(GoLexKind::Eql, GoTokenKind::Eql, GoByteCount(2_usize))
        }
        (b'=', _, _) => {
            GoOpMatch::Found(GoLexKind::Assign, GoTokenKind::Assign, GoByteCount(1_usize))
        }
        (b'!', GoPeekByte::Byte(GoAsciiByte(b'=')), _) => {
            GoOpMatch::Found(GoLexKind::Neq, GoTokenKind::Neq, GoByteCount(2_usize))
        }
        (b'!', _, _) => GoOpMatch::Found(GoLexKind::Not, GoTokenKind::Not, GoByteCount(1_usize)),
        (b':', GoPeekByte::Byte(GoAsciiByte(b'=')), _) => {
            GoOpMatch::Found(GoLexKind::Define, GoTokenKind::Define, GoByteCount(2_usize))
        }
        (b':', _, _) => {
            GoOpMatch::Found(GoLexKind::Colon, GoTokenKind::Colon, GoByteCount(1_usize))
        }
        (b'.', GoPeekByte::Byte(GoAsciiByte(b'.')), GoPeekByte::Byte(GoAsciiByte(b'.'))) => {
            GoOpMatch::Found(
                GoLexKind::Ellipsis,
                GoTokenKind::Ellipsis,
                GoByteCount(3_usize),
            )
        }
        (b'.', _, _) => {
            GoOpMatch::Found(GoLexKind::Period, GoTokenKind::Period, GoByteCount(1_usize))
        }
        _ => classify_arith_op(byte, next, third),
    }
}

/// Lex `source` into `out` with Go's exact ASI rules and return its lexical [`GoParseSummary`].
///
/// Leading UTF-8 BOM bytes are skipped while preserving exact byte offsets relative to `source`.
///
/// # Errors
/// Returns [`ParseError::SourceTooLarge`] if `source` exceeds `u32::MAX` bytes, or
/// [`ParseError::Syntax`] with a UTF-8 char-boundary span on any lexical violation.
pub fn lex_go(
    source: ParserSource<'_>,
    out: &mut Vec<GoLexToken>,
) -> Result<GoParseSummary, ParseError> {
    let text = source.as_ref();
    let eof_pos = ryo_parser::checked_offset(text.len())?;
    let bom_width = if text.starts_with(GO_BOM) {
        GO_BOM.len_utf8()
    } else {
        0_usize
    };
    let bom_len = ryo_parser::checked_offset(bom_width)?;
    out.clear();
    let estimated = (text.len() / BYTES_PER_TOKEN_ESTIMATE).max(MIN_TOKEN_CAP);
    if out.capacity() < estimated {
        out.reserve(estimated.saturating_sub(out.len()));
    }
    let mut lexer = GoLexer {
        text: GoSourceSlice(text),
        bytes: GoSourceBytes(text.as_bytes()),
        pos: GoBytePos(bom_width),
        token_mask: GoTokenMask::EMPTY,
        has_ws: GoWhitespacePresence::Absent,
        asi: GoAsiTrigger::Silent,
        out,
    };

    loop {
        lexer.skip_trivia()?;
        let Some(&byte) = lexer.bytes.0.get(lexer.pos.0) else {
            break;
        };
        match byte {
            b'"' => lexer_lit::scan_interpreted_string(&mut lexer)?,
            b'`' => lexer_lit::scan_raw_string(&mut lexer)?,
            b'\'' => lexer_lit::scan_rune(&mut lexer)?,
            b'0'..=b'9' => lexer_lit::scan_number(&mut lexer)?,
            b'a'..=b'z' | b'A'..=b'Z' | b'_' | 0x80_u8..=0xff_u8 => lexer.scan_ident()?,
            b'(' => lexer.push_delim(GoLexKind::Lparen, GoTokenKind::Lparen)?,
            b')' => lexer.push_delim(GoLexKind::Rparen, GoTokenKind::Rparen)?,
            b'[' => lexer.push_delim(GoLexKind::Lbrack, GoTokenKind::Lbrack)?,
            b']' => lexer.push_delim(GoLexKind::Rbrack, GoTokenKind::Rbrack)?,
            b'{' => lexer.push_delim(GoLexKind::Lbrace, GoTokenKind::Lbrace)?,
            b'}' => lexer.push_delim(GoLexKind::Rbrace, GoTokenKind::Rbrace)?,
            b',' => lexer.push_delim(GoLexKind::Comma, GoTokenKind::Comma)?,
            b';' => lexer.push_delim(GoLexKind::Semi, GoTokenKind::Semicolon)?,
            b'~' => lexer.push_delim(GoLexKind::Tilde, GoTokenKind::Tilde)?,
            b'+' | b'-' | b'*' | b'/' | b'%' | b'&' | b'|' | b'^' | b'<' | b'>' | b'=' | b'!'
            | b':' | b'.' => {
                let start = lexer.pos;
                let next = lexer_state::peek_byte(lexer.bytes, start.add_one());
                let third = lexer_state::peek_byte(lexer.bytes, start.add_two());
                if byte == b'.' && matches!(next, GoPeekByte::Byte(GoAsciiByte(b'0'..=b'9'))) {
                    lexer_lit::scan_dot_float(&mut lexer)?;
                } else {
                    let GoOpMatch::Found(kind, tok, width) =
                        classify_operator(GoAsciiByte(byte), next, third)
                    else {
                        return Err(lexer_state::syntax_char_err(
                            lexer.text,
                            start,
                            GoSyntaxMsg(GO_ERR_INVALID_OP),
                        )?);
                    };
                    let end = start.add(GoBytePos(width.0));
                    lexer.pos = end;
                    lexer.mark_token(tok);
                    lexer.push_tok(start, end, kind)?;
                }
            }
            _ => {
                return Err(lexer_state::syntax_char_err(
                    lexer.text,
                    lexer.pos,
                    GoSyntaxMsg(GO_ERR_UNEXPECTED_CHAR),
                )?);
            }
        }
    }

    if lexer.asi == GoAsiTrigger::Triggers {
        lexer.out.push(GoLexToken {
            start: eof_pos,
            end: eof_pos,
            kind: GoLexKind::AsiSemi,
            flags: GoLexFlags::EMPTY,
        });
    }
    lexer.out.push(GoLexToken {
        start: eof_pos,
        end: eof_pos,
        kind: GoLexKind::Eof,
        flags: GoLexFlags::EMPTY,
    });
    Ok(GoParseSummary {
        tokens: lexer.token_mask,
        whitespace: lexer.has_ws,
        bom_len,
    })
}
