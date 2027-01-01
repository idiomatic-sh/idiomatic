//! Single-pass pure-Rust Go 1.24 lexer with exact ASI and 128-bit `Mask` accumulation.

use crate::constants::{
    BYTES_PER_TOKEN_ESTIMATE, GO_BOM, GO_ERR_INVALID_OP, GO_ERR_UNEXPECTED_CHAR, MIN_TOKEN_CAP,
};
use crate::lexer_lit;
use crate::lexer_state::{self, GoAsiTrigger, GoLexer, GoPeekByte};
use crate::schema::{
    GoAsciiByte, GoByteCount, GoBytePos, GoSourceBytes, GoSourceSlice, GoSyntaxMsg, LexFlags,
};
use crate::syntax::WhitespacePresence;
use crate::tokens::{LexKind, LexToken, Mask, ParseSummary, Token};
use ryo_parser::tree::errors::ParseError;
use ryo_parser::tree::schema::SourceOffset;
use ryo_parser::tree::types::ParserSource;

/// Outcome of classifying a Go operator byte sequence.
enum GoOpMatch {
    /// Matched operator kind, vocabulary token, and byte width.
    Found(LexKind, Token, GoByteCount),
    /// Unrecognized operator byte.
    Invalid,
}

/// Classify arithmetic and bitwise Go operators (`+`, `-`, `*`, `/`, `%`, `&`, `|`, `^`).
#[inline]
const fn classify_arith_op(byte: GoAsciiByte, next: GoPeekByte, third: GoPeekByte) -> GoOpMatch {
    match (byte.0, next, third) {
        (b'+', GoPeekByte::Byte(GoAsciiByte(b'=')), _) => {
            GoOpMatch::Found(LexKind::AddAssign, Token::AddAssign, GoByteCount(2_usize))
        }
        (b'+', GoPeekByte::Byte(GoAsciiByte(b'+')), _) => {
            GoOpMatch::Found(LexKind::Inc, Token::Inc, GoByteCount(2_usize))
        }
        (b'+', _, _) => GoOpMatch::Found(LexKind::Add, Token::Add, GoByteCount(1_usize)),
        (b'-', GoPeekByte::Byte(GoAsciiByte(b'=')), _) => {
            GoOpMatch::Found(LexKind::SubAssign, Token::SubAssign, GoByteCount(2_usize))
        }
        (b'-', GoPeekByte::Byte(GoAsciiByte(b'-')), _) => {
            GoOpMatch::Found(LexKind::Dec, Token::Dec, GoByteCount(2_usize))
        }
        (b'-', _, _) => GoOpMatch::Found(LexKind::Sub, Token::Sub, GoByteCount(1_usize)),
        (b'*', GoPeekByte::Byte(GoAsciiByte(b'=')), _) => {
            GoOpMatch::Found(LexKind::MulAssign, Token::MulAssign, GoByteCount(2_usize))
        }
        (b'*', _, _) => GoOpMatch::Found(LexKind::Mul, Token::Mul, GoByteCount(1_usize)),
        (b'/', GoPeekByte::Byte(GoAsciiByte(b'=')), _) => {
            GoOpMatch::Found(LexKind::QuoAssign, Token::QuoAssign, GoByteCount(2_usize))
        }
        (b'/', _, _) => GoOpMatch::Found(LexKind::Quo, Token::Quo, GoByteCount(1_usize)),
        (b'%', GoPeekByte::Byte(GoAsciiByte(b'=')), _) => {
            GoOpMatch::Found(LexKind::RemAssign, Token::RemAssign, GoByteCount(2_usize))
        }
        (b'%', _, _) => GoOpMatch::Found(LexKind::Rem, Token::Rem, GoByteCount(1_usize)),
        (b'&', GoPeekByte::Byte(GoAsciiByte(b'^')), GoPeekByte::Byte(GoAsciiByte(b'='))) => {
            GoOpMatch::Found(
                LexKind::AndNotAssign,
                Token::AndNotAssign,
                GoByteCount(3_usize),
            )
        }
        (b'&', GoPeekByte::Byte(GoAsciiByte(b'^')), _) => {
            GoOpMatch::Found(LexKind::AndNot, Token::AndNot, GoByteCount(2_usize))
        }
        (b'&', GoPeekByte::Byte(GoAsciiByte(b'&')), _) => {
            GoOpMatch::Found(LexKind::Land, Token::Land, GoByteCount(2_usize))
        }
        (b'&', GoPeekByte::Byte(GoAsciiByte(b'=')), _) => {
            GoOpMatch::Found(LexKind::AndAssign, Token::AndAssign, GoByteCount(2_usize))
        }
        (b'&', _, _) => GoOpMatch::Found(LexKind::And, Token::And, GoByteCount(1_usize)),
        (b'|', GoPeekByte::Byte(GoAsciiByte(b'|')), _) => {
            GoOpMatch::Found(LexKind::Lor, Token::Lor, GoByteCount(2_usize))
        }
        (b'|', GoPeekByte::Byte(GoAsciiByte(b'=')), _) => {
            GoOpMatch::Found(LexKind::OrAssign, Token::OrAssign, GoByteCount(2_usize))
        }
        (b'|', _, _) => GoOpMatch::Found(LexKind::Or, Token::Or, GoByteCount(1_usize)),
        (b'^', GoPeekByte::Byte(GoAsciiByte(b'=')), _) => {
            GoOpMatch::Found(LexKind::XorAssign, Token::XorAssign, GoByteCount(2_usize))
        }
        (b'^', _, _) => GoOpMatch::Found(LexKind::Xor, Token::Xor, GoByteCount(1_usize)),
        _ => GoOpMatch::Invalid,
    }
}

/// Classify relational, channel, assignment, and punctuation operators.
#[inline]
const fn classify_operator(byte: GoAsciiByte, next: GoPeekByte, third: GoPeekByte) -> GoOpMatch {
    match (byte.0, next, third) {
        (b'<', GoPeekByte::Byte(GoAsciiByte(b'<')), GoPeekByte::Byte(GoAsciiByte(b'='))) => {
            GoOpMatch::Found(LexKind::ShlAssign, Token::ShlAssign, GoByteCount(3_usize))
        }
        (b'<', GoPeekByte::Byte(GoAsciiByte(b'<')), _) => {
            GoOpMatch::Found(LexKind::Shl, Token::Shl, GoByteCount(2_usize))
        }
        (b'<', GoPeekByte::Byte(GoAsciiByte(b'-')), _) => {
            GoOpMatch::Found(LexKind::Arrow, Token::Arrow, GoByteCount(2_usize))
        }
        (b'<', GoPeekByte::Byte(GoAsciiByte(b'=')), _) => {
            GoOpMatch::Found(LexKind::Leq, Token::Leq, GoByteCount(2_usize))
        }
        (b'<', _, _) => GoOpMatch::Found(LexKind::Lss, Token::Lss, GoByteCount(1_usize)),
        (b'>', GoPeekByte::Byte(GoAsciiByte(b'>')), GoPeekByte::Byte(GoAsciiByte(b'='))) => {
            GoOpMatch::Found(LexKind::ShrAssign, Token::ShrAssign, GoByteCount(3_usize))
        }
        (b'>', GoPeekByte::Byte(GoAsciiByte(b'>')), _) => {
            GoOpMatch::Found(LexKind::Shr, Token::Shr, GoByteCount(2_usize))
        }
        (b'>', GoPeekByte::Byte(GoAsciiByte(b'=')), _) => {
            GoOpMatch::Found(LexKind::Geq, Token::Geq, GoByteCount(2_usize))
        }
        (b'>', _, _) => GoOpMatch::Found(LexKind::Gtr, Token::Gtr, GoByteCount(1_usize)),
        (b'=', GoPeekByte::Byte(GoAsciiByte(b'=')), _) => {
            GoOpMatch::Found(LexKind::Eql, Token::Eql, GoByteCount(2_usize))
        }
        (b'=', _, _) => GoOpMatch::Found(LexKind::Assign, Token::Assign, GoByteCount(1_usize)),
        (b'!', GoPeekByte::Byte(GoAsciiByte(b'=')), _) => {
            GoOpMatch::Found(LexKind::Neq, Token::Neq, GoByteCount(2_usize))
        }
        (b'!', _, _) => GoOpMatch::Found(LexKind::Not, Token::Not, GoByteCount(1_usize)),
        (b':', GoPeekByte::Byte(GoAsciiByte(b'=')), _) => {
            GoOpMatch::Found(LexKind::Define, Token::Define, GoByteCount(2_usize))
        }
        (b':', _, _) => GoOpMatch::Found(LexKind::Colon, Token::Colon, GoByteCount(1_usize)),
        (b'.', GoPeekByte::Byte(GoAsciiByte(b'.')), GoPeekByte::Byte(GoAsciiByte(b'.'))) => {
            GoOpMatch::Found(LexKind::Ellipsis, Token::Ellipsis, GoByteCount(3_usize))
        }
        (b'.', _, _) => GoOpMatch::Found(LexKind::Period, Token::Period, GoByteCount(1_usize)),
        _ => classify_arith_op(byte, next, third),
    }
}

/// Lex `source` into `out` with Go's exact ASI rules and return its lexical [`ParseSummary`].
///
/// Leading UTF-8 BOM bytes are skipped while preserving exact byte offsets relative to `source`.
///
/// # Errors
/// Returns [`ParseError::SourceTooLarge`] if `source` exceeds `u32::MAX` bytes, or
/// [`ParseError::Syntax`] with a UTF-8 char-boundary span on any lexical violation.
pub fn lex_go(
    source: ParserSource<'_>,
    out: &mut Vec<LexToken>,
) -> Result<ParseSummary, ParseError> {
    let text = source.as_ref();
    let eof_pos = SourceOffset::try_from(text.len())?;
    let bom_width = if text.starts_with(GO_BOM) {
        GO_BOM.len_utf8()
    } else {
        0_usize
    };
    let bom_len = SourceOffset::try_from(bom_width)?;
    out.clear();
    let estimated = (text.len() / BYTES_PER_TOKEN_ESTIMATE).max(MIN_TOKEN_CAP);
    if out.capacity() < estimated {
        out.reserve(estimated.saturating_sub(out.len()));
    }
    let mut lexer = GoLexer {
        text: GoSourceSlice(text),
        bytes: GoSourceBytes(text.as_bytes()),
        pos: GoBytePos(bom_width),
        token_mask: Mask::EMPTY,
        has_ws: WhitespacePresence::Absent,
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
            b'(' => lexer.push_delim(LexKind::Lparen, Token::Lparen)?,
            b')' => lexer.push_delim(LexKind::Rparen, Token::Rparen)?,
            b'[' => lexer.push_delim(LexKind::Lbrack, Token::Lbrack)?,
            b']' => lexer.push_delim(LexKind::Rbrack, Token::Rbrack)?,
            b'{' => lexer.push_delim(LexKind::Lbrace, Token::Lbrace)?,
            b'}' => lexer.push_delim(LexKind::Rbrace, Token::Rbrace)?,
            b',' => lexer.push_delim(LexKind::Comma, Token::Comma)?,
            b';' => lexer.push_delim(LexKind::Semi, Token::Semicolon)?,
            b'~' => lexer.push_delim(LexKind::Tilde, Token::Tilde)?,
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
        lexer.out.push(LexToken {
            start: eof_pos,
            end: eof_pos,
            kind: LexKind::AsiSemi,
            flags: LexFlags::EMPTY,
        });
    }
    lexer.out.push(LexToken {
        start: eof_pos,
        end: eof_pos,
        kind: LexKind::Eof,
        flags: LexFlags::EMPTY,
    });
    Ok(ParseSummary {
        tokens: lexer.token_mask,
        whitespace: lexer.has_ws,
        bom_len,
    })
}
