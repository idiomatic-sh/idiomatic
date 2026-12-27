//! Single-pass Go lexical byte scanners for raw comments and exact lexical token-kind masks.

use super::super::schemas;
use super::super::types::{BytePos, SourceText};
use crate::domain::extras::types::Extra;
use crate::domain::syntax::types::{self as syntax_types, Kind};
use crate::domain::tokens::types::Token;
use ryo_language::walk::concepts::syntax_stream::schema::RawComment;
use ryo_language::walk::concepts::syntax_tree::schema::KindMask;
use ryo_language::{ByteSpan, Flag, Offset};

/// Outcome of inspecting a Go identifier slice for keyword membership.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum KeywordMatch {
    /// Identifier spelling matches a Go keyword token.
    Keyword(Token),
    /// Ordinary identifier (not a keyword).
    Identifier,
}

/// Convert a byte offset inside `source` into a checked BOM-shifted `Offset`.
#[inline]
fn shifted_offset(pos: usize, bom: Offset) -> Offset {
    schemas::to_offset(pos, bom)
}

/// Scan a Go interpreted string literal starting at the opening `"` byte.
#[inline]
fn skip_interpreted_string(bytes: &[u8], start: BytePos) -> BytePos {
    let mut pos = start.0.saturating_add(1_usize);
    while let Some(&byte) = bytes.get(pos) {
        if byte == b'"' {
            return BytePos(pos.saturating_add(1_usize));
        }
        if byte == b'\\' {
            pos = pos.saturating_add(2_usize);
        } else if byte == b'\n' {
            return BytePos(pos);
        } else {
            pos = pos.saturating_add(1_usize);
        }
    }
    BytePos(bytes.len())
}

/// Bitmask with `0x01` in every lane of a 64-bit SWAR word.
const SWAR_LO: u64 = 0x0101_0101_0101_0101_u64;
/// Bitmask with `0x80` in every lane of a 64-bit SWAR word.
const SWAR_HI: u64 = 0x8080_8080_8080_8080_u64;
/// Replicated `/` byte across 8 lanes.
const WORD_SLASH: u64 = 0x2f2f_2f2f_2f2f_2f2f_u64;
/// Replicated `"` byte across 8 lanes.
const WORD_DQUOTE: u64 = 0x2222_2222_2222_2222_u64;
/// Replicated `` ` `` byte across 8 lanes.
const WORD_BQUOTE: u64 = 0x6060_6060_6060_6060_u64;
/// Replicated `'` byte across 8 lanes.
const WORD_SQUOTE: u64 = 0x2727_2727_2727_2727_u64;
/// Replicated `\n` byte across 8 lanes.
const WORD_NEWLINE: u64 = 0x0a0a_0a0a_0a0a_0a0a_u64;

/// Non-zero when any byte lane in `word` is `0x00`.
#[inline]
const fn has_zero_byte(word: u64) -> u64 {
    word.wrapping_sub(SWAR_LO) & !word & SWAR_HI
}

/// Advance `pos` past contiguous plain bytes containing none of `/`, `"`, `` ` ``, or `'`.
#[inline]
fn skip_plain_comment_bytes(bytes: &[u8], mut pos: usize) -> usize {
    while let Some(chunk) = bytes.get(pos..pos.saturating_add(8_usize)) {
        let Ok(arr) = <[u8; 8]>::try_from(chunk) else {
            break;
        };
        let word = u64::from_le_bytes(arr);
        let hit = has_zero_byte(word ^ WORD_SLASH)
            | has_zero_byte(word ^ WORD_DQUOTE)
            | has_zero_byte(word ^ WORD_BQUOTE)
            | has_zero_byte(word ^ WORD_SQUOTE);
        if hit != 0_u64 {
            let offset = usize::try_from(hit.trailing_zeros() / 8_u32).unwrap_or(0_usize);
            return pos.saturating_add(offset);
        }
        pos = pos.saturating_add(8_usize);
    }
    pos
}

/// Advance `pos` past contiguous bytes not equal to `target` using 8-byte SWAR chunks.
#[inline]
fn skip_until_byte_swar(bytes: &[u8], mut pos: usize, target_word: u64) -> usize {
    while let Some(chunk) = bytes.get(pos..pos.saturating_add(8_usize)) {
        let Ok(arr) = <[u8; 8]>::try_from(chunk) else {
            break;
        };
        let hit = has_zero_byte(u64::from_le_bytes(arr) ^ target_word);
        if hit != 0_u64 {
            let offset = usize::try_from(hit.trailing_zeros() / 8_u32).unwrap_or(0_usize);
            return pos.saturating_add(offset);
        }
        pos = pos.saturating_add(8_usize);
    }
    pos
}

/// Scan a Go raw string literal starting at the opening `` ` `` byte.
#[inline]
fn skip_raw_string(bytes: &[u8], start: BytePos) -> BytePos {
    let mut pos = skip_until_byte_swar(bytes, start.0.saturating_add(1_usize), WORD_BQUOTE);
    while let Some(&byte) = bytes.get(pos) {
        if byte == b'`' {
            return BytePos(pos.saturating_add(1_usize));
        }
        pos = pos.saturating_add(1_usize);
    }
    BytePos(bytes.len())
}

/// Scan a Go rune literal starting at the opening `'` byte.
#[inline]
fn skip_rune_literal(bytes: &[u8], start: BytePos) -> BytePos {
    let mut pos = start.0.saturating_add(1_usize);
    while let Some(&byte) = bytes.get(pos) {
        if byte == b'\'' {
            return BytePos(pos.saturating_add(1_usize));
        }
        if byte == b'\\' {
            pos = pos.saturating_add(2_usize);
        } else if byte == b'\n' {
            return BytePos(pos);
        } else {
            pos = pos.saturating_add(1_usize);
        }
    }
    BytePos(bytes.len())
}

/// Scan a Go line comment starting at `//` and return the index of `\n` or EOF.
#[inline]
fn skip_line_comment(bytes: &[u8], start: BytePos) -> BytePos {
    let mut pos = skip_until_byte_swar(bytes, start.0.saturating_add(2_usize), WORD_NEWLINE);
    while let Some(&byte) = bytes.get(pos) {
        if byte == b'\n' {
            return BytePos(pos);
        }
        pos = pos.saturating_add(1_usize);
    }
    BytePos(bytes.len())
}

/// Scan a Go non-nesting block comment starting at `/*` and return the index after `*/` or EOF.
#[inline]
fn skip_block_comment(bytes: &[u8], start: BytePos) -> BytePos {
    let mut pos = start.0.saturating_add(2_usize);
    while let Some(&byte) = bytes.get(pos) {
        if byte == b'*' && bytes.get(pos.saturating_add(1_usize)) == Some(&b'/') {
            return BytePos(pos.saturating_add(2_usize));
        }
        pos = pos.saturating_add(1_usize);
    }
    BytePos(bytes.len())
}

/// Collect every Go line (`//`) and block (`/*...*/`) comment in source byte order into `out`.
pub(in super::super) fn collect_comments_into(
    source: SourceText<'_>,
    bom: Offset,
    out: &mut Vec<RawComment>,
) {
    let bytes = source.0.as_bytes();
    let mut pos = 0_usize;

    while let Some(&byte) = bytes.get(pos) {
        match byte {
            b'"' => pos = skip_interpreted_string(bytes, BytePos(pos)).0,
            b'`' => pos = skip_raw_string(bytes, BytePos(pos)).0,
            b'\'' => pos = skip_rune_literal(bytes, BytePos(pos)).0,
            b'/' => {
                let next = bytes.get(pos.saturating_add(1_usize)).copied();
                if next == Some(b'/') {
                    let end = skip_line_comment(bytes, BytePos(pos)).0;
                    let body_start = pos.saturating_add(2_usize);
                    let body_end = if end > body_start
                        && bytes.get(end.saturating_sub(1_usize)) == Some(&b'\r')
                    {
                        end.saturating_sub(1_usize)
                    } else {
                        end
                    };
                    out.push(RawComment {
                        span: ByteSpan {
                            start: shifted_offset(pos, bom),
                            end: shifted_offset(end, bom),
                        },
                        body: ByteSpan {
                            start: shifted_offset(body_start, bom),
                            end: shifted_offset(body_end.max(body_start), bom),
                        },
                    });
                    pos = end;
                } else if next == Some(b'*') {
                    let end = skip_block_comment(bytes, BytePos(pos)).0;
                    let closed = end >= pos.saturating_add(4_usize)
                        && bytes.get(end.saturating_sub(2_usize)) == Some(&b'*')
                        && bytes.get(end.saturating_sub(1_usize)) == Some(&b'/');
                    let span = ByteSpan {
                        start: shifted_offset(pos, bom),
                        end: shifted_offset(end, bom),
                    };
                    let body = if closed {
                        let body_start = pos.saturating_add(2_usize);
                        let body_end = end.saturating_sub(2_usize);
                        ByteSpan {
                            start: shifted_offset(body_start, bom),
                            end: shifted_offset(body_end.max(body_start), bom),
                        }
                    } else {
                        span
                    };
                    out.push(RawComment { span, body });
                    pos = end;
                } else {
                    pos = skip_plain_comment_bytes(bytes, pos.saturating_add(1_usize));
                }
            }
            _ => pos = skip_plain_comment_bytes(bytes, pos.saturating_add(1_usize)),
        }
    }
}

/// Set one `Token` bit inside the compact 128-bit lexical token accumulator.
#[inline]
fn set_token_bit(bits: &mut u128, tok: Token, token_base: u16) {
    let offset = u16::from(syntax_types::kind_bits(Kind::Token(tok))).saturating_sub(token_base);
    *bits |= 1_u128 << u32::from(offset);
}

/// Consume contiguous ASCII decimal digits and underscores.
#[inline]
fn skip_dec_digits(bytes: &[u8], mut pos: usize) -> usize {
    while let Some(&byte) = bytes.get(pos) {
        if byte.is_ascii_digit() || byte == b'_' {
            pos = pos.saturating_add(1_usize);
        } else {
            break;
        }
    }
    pos
}

/// Consume contiguous ASCII hexadecimal digits and underscores.
#[inline]
fn skip_hex_digits(bytes: &[u8], mut pos: usize) -> usize {
    while let Some(&byte) = bytes.get(pos) {
        if byte.is_ascii_hexdigit() || byte == b'_' {
            pos = pos.saturating_add(1_usize);
        } else {
            break;
        }
    }
    pos
}

/// Scan a Go integer, floating-point, or imaginary literal starting at an ASCII digit.
fn skip_number(bytes: &[u8], start: BytePos) -> BytePos {
    let mut pos = start.0;
    if bytes.get(pos) == Some(&b'0') {
        match bytes.get(pos.saturating_add(1_usize)).copied() {
            Some(b'x' | b'X') => {
                pos = skip_hex_digits(bytes, pos.saturating_add(2_usize));
                if bytes.get(pos) == Some(&b'.') {
                    pos = skip_hex_digits(bytes, pos.saturating_add(1_usize));
                }
                if matches!(bytes.get(pos), Some(b'p' | b'P')) {
                    pos = pos.saturating_add(1_usize);
                    if matches!(bytes.get(pos), Some(b'+' | b'-')) {
                        pos = pos.saturating_add(1_usize);
                    }
                    pos = skip_dec_digits(bytes, pos);
                }
                if bytes.get(pos) == Some(&b'i') {
                    pos = pos.saturating_add(1_usize);
                }
                return BytePos(pos);
            }
            Some(b'b' | b'B') => {
                pos = pos.saturating_add(2_usize);
                while let Some(&byte) = bytes.get(pos) {
                    if matches!(byte, b'0' | b'1' | b'_') {
                        pos = pos.saturating_add(1_usize);
                    } else {
                        break;
                    }
                }
                if bytes.get(pos) == Some(&b'i') {
                    pos = pos.saturating_add(1_usize);
                }
                return BytePos(pos);
            }
            Some(b'o' | b'O') => {
                pos = pos.saturating_add(2_usize);
                while let Some(&byte) = bytes.get(pos) {
                    if matches!(byte, b'0'..=b'7' | b'_') {
                        pos = pos.saturating_add(1_usize);
                    } else {
                        break;
                    }
                }
                if bytes.get(pos) == Some(&b'i') {
                    pos = pos.saturating_add(1_usize);
                }
                return BytePos(pos);
            }
            Some(_) | None => {}
        }
    }

    pos = skip_dec_digits(bytes, pos);
    if bytes.get(pos) == Some(&b'.') {
        pos = skip_dec_digits(bytes, pos.saturating_add(1_usize));
    }
    if matches!(bytes.get(pos), Some(b'e' | b'E')) {
        pos = pos.saturating_add(1_usize);
        if matches!(bytes.get(pos), Some(b'+' | b'-')) {
            pos = pos.saturating_add(1_usize);
        }
        pos = skip_dec_digits(bytes, pos);
    }
    if bytes.get(pos) == Some(&b'i') {
        pos = pos.saturating_add(1_usize);
    }
    BytePos(pos)
}

/// Scan a Go decimal float literal starting with `.` followed by an ASCII digit.
fn skip_dot_float(bytes: &[u8], start: BytePos) -> BytePos {
    let mut pos = skip_dec_digits(bytes, start.0.saturating_add(1_usize));
    if matches!(bytes.get(pos), Some(b'e' | b'E')) {
        pos = pos.saturating_add(1_usize);
        if matches!(bytes.get(pos), Some(b'+' | b'-')) {
            pos = pos.saturating_add(1_usize);
        }
        pos = skip_dec_digits(bytes, pos);
    }
    if bytes.get(pos) == Some(&b'i') {
        pos = pos.saturating_add(1_usize);
    }
    BytePos(pos)
}

/// Classify a Go identifier byte slice against the 25 reserved Go keywords.
#[inline]
fn classify_keyword(word: &[u8]) -> KeywordMatch {
    match word {
        b"go" => KeywordMatch::Keyword(Token::Go),
        b"if" => KeywordMatch::Keyword(Token::If),
        b"for" => KeywordMatch::Keyword(Token::For),
        b"map" => KeywordMatch::Keyword(Token::Map),
        b"var" => KeywordMatch::Keyword(Token::Var),
        b"case" => KeywordMatch::Keyword(Token::Case),
        b"chan" => KeywordMatch::Keyword(Token::Chan),
        b"else" => KeywordMatch::Keyword(Token::Else),
        b"func" => KeywordMatch::Keyword(Token::Func),
        b"goto" => KeywordMatch::Keyword(Token::Goto),
        b"type" => KeywordMatch::Keyword(Token::Type),
        b"break" => KeywordMatch::Keyword(Token::Break),
        b"const" => KeywordMatch::Keyword(Token::Const),
        b"defer" => KeywordMatch::Keyword(Token::Defer),
        b"range" => KeywordMatch::Keyword(Token::Range),
        b"import" => KeywordMatch::Keyword(Token::Import),
        b"return" => KeywordMatch::Keyword(Token::Return),
        b"select" => KeywordMatch::Keyword(Token::Select),
        b"struct" => KeywordMatch::Keyword(Token::Struct),
        b"switch" => KeywordMatch::Keyword(Token::Switch),
        b"default" => KeywordMatch::Keyword(Token::Default),
        b"package" => KeywordMatch::Keyword(Token::Package),
        b"continue" => KeywordMatch::Keyword(Token::Continue),
        b"interface" => KeywordMatch::Keyword(Token::Interface),
        b"fallthrough" => KeywordMatch::Keyword(Token::Fallthrough),
        _ => KeywordMatch::Identifier,
    }
}

/// Scan an identifier or keyword starting at `start`, setting its bit if it is a Go keyword.
#[inline]
fn scan_ident(bytes: &[u8], start: BytePos, bits: &mut u128, token_base: u16) -> BytePos {
    let mut pos = start.0.saturating_add(1_usize);
    while let Some(&byte) = bytes.get(pos) {
        if byte.is_ascii_alphanumeric() || byte == b'_' || byte >= 0x80_u8 {
            pos = pos.saturating_add(1_usize);
        } else {
            break;
        }
    }
    let len = pos.saturating_sub(start.0);
    if (2_usize..=11_usize).contains(&len)
        && let Some(word) = bytes.get(start.0..pos)
        && let KeywordMatch::Keyword(tok) = classify_keyword(word)
    {
        set_token_bit(bits, tok, token_base);
    }
    BytePos(pos)
}

/// Scan a Go operator or punctuator starting with `+`, `-`, `*`, `/`, `%`, `&`, `|`, `^`, `<`, `>`, `=`, `!`, `:`, or `.`.
#[inline]
fn scan_operator(
    bytes: &[u8],
    start: BytePos,
    byte: u8,
    bits: &mut u128,
    token_base: u16,
) -> BytePos {
    let next = bytes.get(start.0.saturating_add(1_usize)).copied();
    let third = bytes.get(start.0.saturating_add(2_usize)).copied();
    let (tok, width) = match (byte, next, third) {
        (b'+', Some(b'='), _) => (Token::AddAssign, 2_usize),
        (b'+', Some(b'+'), _) => (Token::Inc, 2_usize),
        (b'+', _, _) => (Token::Add, 1_usize),
        (b'-', Some(b'='), _) => (Token::SubAssign, 2_usize),
        (b'-', Some(b'-'), _) => (Token::Dec, 2_usize),
        (b'-', _, _) => (Token::Sub, 1_usize),
        (b'*', Some(b'='), _) => (Token::MulAssign, 2_usize),
        (b'*', _, _) => (Token::Mul, 1_usize),
        (b'/', Some(b'/'), _) => {
            set_token_bit(bits, Token::Comment, token_base);
            return skip_line_comment(bytes, start);
        }
        (b'/', Some(b'*'), _) => {
            set_token_bit(bits, Token::Comment, token_base);
            return skip_block_comment(bytes, start);
        }
        (b'/', Some(b'='), _) => (Token::QuoAssign, 2_usize),
        (b'/', _, _) => (Token::Quo, 1_usize),
        (b'%', Some(b'='), _) => (Token::RemAssign, 2_usize),
        (b'%', _, _) => (Token::Rem, 1_usize),
        (b'&', Some(b'^'), Some(b'=')) => (Token::AndNotAssign, 3_usize),
        (b'&', Some(b'^'), _) => (Token::AndNot, 2_usize),
        (b'&', Some(b'&'), _) => (Token::Land, 2_usize),
        (b'&', Some(b'='), _) => (Token::AndAssign, 2_usize),
        (b'&', _, _) => (Token::And, 1_usize),
        (b'|', Some(b'|'), _) => (Token::Lor, 2_usize),
        (b'|', Some(b'='), _) => (Token::OrAssign, 2_usize),
        (b'|', _, _) => (Token::Or, 1_usize),
        (b'^', Some(b'='), _) => (Token::XorAssign, 2_usize),
        (b'^', _, _) => (Token::Xor, 1_usize),
        (b'<', Some(b'<'), Some(b'=')) => (Token::ShlAssign, 3_usize),
        (b'<', Some(b'<'), _) => (Token::Shl, 2_usize),
        (b'<', Some(b'-'), _) => (Token::Arrow, 2_usize),
        (b'<', Some(b'='), _) => (Token::Leq, 2_usize),
        (b'<', _, _) => (Token::Lss, 1_usize),
        (b'>', Some(b'>'), Some(b'=')) => (Token::ShrAssign, 3_usize),
        (b'>', Some(b'>'), _) => (Token::Shr, 2_usize),
        (b'>', Some(b'='), _) => (Token::Geq, 2_usize),
        (b'>', _, _) => (Token::Gtr, 1_usize),
        (b'=', Some(b'='), _) => (Token::Eql, 2_usize),
        (b'=', _, _) => (Token::Assign, 1_usize),
        (b'!', Some(b'='), _) => (Token::Neq, 2_usize),
        (b'!', _, _) => (Token::Not, 1_usize),
        (b':', Some(b'='), _) => (Token::Define, 2_usize),
        (b':', _, _) => (Token::Colon, 1_usize),
        (b'.', Some(b'.'), Some(b'.')) => (Token::Ellipsis, 3_usize),
        (b'.', Some(b'0'..=b'9'), _) => return skip_dot_float(bytes, start),
        (b'.', _, _) => (Token::Period, 1_usize),
        _ => return BytePos(start.0.saturating_add(1_usize)),
    };
    set_token_bit(bits, tok, token_base);
    BytePos(start.0.saturating_add(width))
}

/// Compute the exact set of Go lexical token kinds present in `source` in a single byte pass.
pub(in super::super) fn collect_token_kinds(source: SourceText<'_>) -> KindMask {
    let bytes = source.0.as_bytes();
    let token_base = u16::from(syntax_types::kind_bits(Kind::Token(Token::Comment)));
    let mut bits = 0_u128;
    let mut has_ws = Flag::Lowered;
    let mut pos = 0_usize;

    while let Some(&byte) = bytes.get(pos) {
        match byte {
            b' ' | b'\t' | b'\r' | b'\n' => {
                has_ws = Flag::Raised;
                pos = pos.saturating_add(1_usize);
            }
            b'"' => {
                set_token_bit(&mut bits, Token::DoubleQuote, token_base);
                pos = skip_interpreted_string(bytes, BytePos(pos)).0;
            }
            b'`' => {
                set_token_bit(&mut bits, Token::Backtick, token_base);
                pos = skip_raw_string(bytes, BytePos(pos)).0;
            }
            b'\'' => {
                pos = skip_rune_literal(bytes, BytePos(pos)).0;
            }
            b'0'..=b'9' => {
                pos = skip_number(bytes, BytePos(pos)).0;
            }
            b'a'..=b'z' | b'A'..=b'Z' | b'_' | 0x80_u8..=0xff_u8 => {
                pos = scan_ident(bytes, BytePos(pos), &mut bits, token_base).0;
            }
            b'(' => {
                set_token_bit(&mut bits, Token::Lparen, token_base);
                pos = pos.saturating_add(1_usize);
            }
            b')' => {
                set_token_bit(&mut bits, Token::Rparen, token_base);
                pos = pos.saturating_add(1_usize);
            }
            b'[' => {
                set_token_bit(&mut bits, Token::Lbrack, token_base);
                pos = pos.saturating_add(1_usize);
            }
            b']' => {
                set_token_bit(&mut bits, Token::Rbrack, token_base);
                pos = pos.saturating_add(1_usize);
            }
            b'{' => {
                set_token_bit(&mut bits, Token::Lbrace, token_base);
                pos = pos.saturating_add(1_usize);
            }
            b'}' => {
                set_token_bit(&mut bits, Token::Rbrace, token_base);
                pos = pos.saturating_add(1_usize);
            }
            b',' => {
                set_token_bit(&mut bits, Token::Comma, token_base);
                pos = pos.saturating_add(1_usize);
            }
            b';' => {
                set_token_bit(&mut bits, Token::Semicolon, token_base);
                pos = pos.saturating_add(1_usize);
            }
            b'~' => {
                set_token_bit(&mut bits, Token::Tilde, token_base);
                pos = pos.saturating_add(1_usize);
            }
            b'+' | b'-' | b'*' | b'/' | b'%' | b'&' | b'|' | b'^' | b'<' | b'>' | b'=' | b'!'
            | b':' | b'.' => {
                pos = scan_operator(bytes, BytePos(pos), byte, &mut bits, token_base).0;
            }
            _ => {
                pos = pos.saturating_add(1_usize);
            }
        }
    }

    let mut mask = KindMask::EMPTY;
    if has_ws == Flag::Raised {
        mask.extend([syntax_types::kind_bits(Kind::Extra(Extra::Whitespace))]);
    }
    let mut remaining = bits;
    while remaining != 0_u128 {
        let shift = remaining.trailing_zeros();
        if let Ok(offset) = u16::try_from(shift)
            && let Some(tok) = Token::from_repr(offset)
        {
            mask.extend([syntax_types::kind_bits(Kind::Token(tok))]);
        }
        remaining &= remaining - 1_u128;
    }
    mask
}

#[cfg(test)]
#[path = "scanner_test.rs"]
mod tests;
