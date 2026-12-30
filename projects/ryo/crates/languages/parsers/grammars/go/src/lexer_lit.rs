//! Go 1.24 string, raw string, rune, escape, and numeric literal scanners.

use crate::constants::{
    GO_ERR_BIN_DIGIT, GO_ERR_CONSEC_UNDERSCORE, GO_ERR_DOT_UNDERSCORE, GO_ERR_EMPTY_RUNE,
    GO_ERR_EXP_CONSEC_UNDERSCORE, GO_ERR_EXP_LEADING_UNDERSCORE, GO_ERR_EXP_MISSING_DIGITS,
    GO_ERR_EXP_TRAILING_UNDERSCORE, GO_ERR_HEX_DIGIT, GO_ERR_HEX_DOT_UNDERSCORE,
    GO_ERR_HEX_FLOAT_EXP, GO_ERR_INCOMPLETE_ESCAPE, GO_ERR_INVALID_HEX_DIGIT,
    GO_ERR_INVALID_OCT_DIGIT, GO_ERR_INVALID_OCTAL_ESCAPE, GO_ERR_INVALID_UNICODE_HEX,
    GO_ERR_INVALID_UNICODE_SCALAR, GO_ERR_OCT_DIGIT, GO_ERR_OCTAL_OVERFLOW,
    GO_ERR_RADIX_CONSEC_UNDERSCORE, GO_ERR_RADIX_TRAILING_UNDERSCORE, GO_ERR_TRAILING_UNDERSCORE,
    GO_ERR_TRUNCATED_HEX_ESCAPE, GO_ERR_TRUNCATED_UNICODE_ESCAPE, GO_ERR_UNCLOSED_RUNE,
    GO_ERR_UNKNOWN_ESCAPE, GO_ERR_UNTERM_RAW_STRING, GO_ERR_UNTERM_RUNE, GO_ERR_UNTERM_STRING,
    STR_FLAG_ESCAPED,
};
use crate::lexer_state::{self, GoLexer};
use crate::schema::{
    GoAsciiByte, GoByteCount, GoBytePos, GoLexFlags, GoSourceBytes, GoSourceSlice, GoSwarWord,
    GoSyntaxMsg,
};
use crate::syntax::GoFlag;
use crate::tokens::{GoLexKind, GoTokenKind};
use ryo_parser::ParseError;

/// Replicated `` ` `` byte across 8 lanes for SWAR raw-string scanning.
const WORD_BQUOTE: u64 = 0x6060_6060_6060_6060_u64;

/// Outcome of scanning digits with optional single `_` separators.
#[derive(Clone, Copy)]
struct GoDigitScan {
    /// Byte offset after the last digit.
    end: GoBytePos,
    /// Number of actual digits (excluding `_`) scanned.
    digits: GoByteCount,
    /// Whether any `8` or `9` digit appeared (invalid in legacy octal integers).
    saw_non_octal: GoFlag,
}

/// Outcome of scanning a hexadecimal number body before optional imaginary suffix.
#[derive(Clone, Copy)]
struct GoHexScan {
    /// Byte offset after the hex number and optional `p` exponent.
    end: GoBytePos,
    /// Integer or float token kind before trailing `i` check.
    kind: GoLexKind,
}

/// Scan decimal digits (`0..=9`) with Go `_` separator rules starting at `start`.
fn scan_dec_digits(bytes: GoSourceBytes<'_>, start: GoBytePos) -> Result<GoDigitScan, ParseError> {
    let mut pos = start;
    let mut digits = 0_usize;
    let mut prev_under = GoFlag::No;
    let mut saw_non_octal = GoFlag::No;
    while let Some(&byte) = bytes.0.get(pos.0) {
        if byte.is_ascii_digit() {
            if byte >= b'8' {
                saw_non_octal = GoFlag::Yes;
            }
            digits = digits.saturating_add(1_usize);
            prev_under = GoFlag::No;
            pos = pos.add_one();
        } else if byte == b'_' {
            if prev_under == GoFlag::Yes {
                return Err(lexer_state::syntax_err(
                    pos,
                    pos.add_one(),
                    GoSyntaxMsg(GO_ERR_CONSEC_UNDERSCORE),
                )?);
            }
            prev_under = GoFlag::Yes;
            pos = pos.add_one();
        } else {
            break;
        }
    }
    if prev_under == GoFlag::Yes {
        return Err(lexer_state::syntax_err(
            GoBytePos(pos.0.saturating_sub(1_usize)),
            pos,
            GoSyntaxMsg(GO_ERR_TRAILING_UNDERSCORE),
        )?);
    }
    Ok(GoDigitScan {
        end: pos,
        digits: GoByteCount(digits),
        saw_non_octal,
    })
}

/// Scan radix digits (hex/octal/binary) with Go `_` separator rules starting at `start`.
fn scan_radix_digits(
    bytes: GoSourceBytes<'_>,
    start: GoBytePos,
    max_byte: GoAsciiByte,
) -> Result<GoDigitScan, ParseError> {
    let mut pos = start;
    let mut digits = 0_usize;
    let mut prev_under = GoFlag::No;
    while let Some(&byte) = bytes.0.get(pos.0) {
        let is_digit = if max_byte.0 == b'f' {
            byte.is_ascii_hexdigit()
        } else {
            byte >= b'0' && byte <= max_byte.0
        };
        if is_digit {
            digits = digits.saturating_add(1_usize);
            prev_under = GoFlag::No;
            pos = pos.add_one();
        } else if byte == b'_' {
            if prev_under == GoFlag::Yes {
                return Err(lexer_state::syntax_err(
                    pos,
                    pos.add_one(),
                    GoSyntaxMsg(GO_ERR_RADIX_CONSEC_UNDERSCORE),
                )?);
            }
            prev_under = GoFlag::Yes;
            pos = pos.add_one();
        } else {
            break;
        }
    }
    if prev_under == GoFlag::Yes {
        return Err(lexer_state::syntax_err(
            GoBytePos(pos.0.saturating_sub(1_usize)),
            pos,
            GoSyntaxMsg(GO_ERR_RADIX_TRAILING_UNDERSCORE),
        )?);
    }
    Ok(GoDigitScan {
        end: pos,
        digits: GoByteCount(digits),
        saw_non_octal: GoFlag::No,
    })
}

/// Validate a backslash escape sequence starting immediately after `\` at `pos`.
fn scan_escape(
    text: GoSourceSlice<'_>,
    bytes: GoSourceBytes<'_>,
    pos: GoBytePos,
    quote: GoAsciiByte,
) -> Result<GoBytePos, ParseError> {
    let Some(&esc) = bytes.0.get(pos.0) else {
        return Err(lexer_state::syntax_err(
            GoBytePos(pos.0.saturating_sub(1_usize)),
            pos,
            GoSyntaxMsg(GO_ERR_INCOMPLETE_ESCAPE),
        )?);
    };
    match esc {
        b'a' | b'b' | b'f' | b'n' | b'r' | b't' | b'v' | b'\\' => Ok(pos.add_one()),
        b'"' if quote.0 == b'"' => Ok(pos.add_one()),
        b'\'' if quote.0 == b'\'' => Ok(pos.add_one()),
        b'x' => scan_fixed_hex(text, bytes, pos.add_one(), GoByteCount(2_usize)),
        b'u' => scan_unicode_escape(text, bytes, pos.add_one(), GoByteCount(4_usize)),
        b'U' => scan_unicode_escape(text, bytes, pos.add_one(), GoByteCount(8_usize)),
        b'0'..=b'7' => {
            let p1 = pos.add_one();
            let p2 = pos.add_two();
            let b1 = bytes.0.get(p1.0).copied();
            let b2 = bytes.0.get(p2.0).copied();
            if matches!(b1, Some(b'0'..=b'7')) && matches!(b2, Some(b'0'..=b'7')) {
                let end = pos.add_three();
                if esc > b'3' {
                    return Err(lexer_state::syntax_err(
                        GoBytePos(pos.0.saturating_sub(1_usize)),
                        end,
                        GoSyntaxMsg(GO_ERR_OCTAL_OVERFLOW),
                    )?);
                }
                Ok(end)
            } else {
                Err(lexer_state::syntax_err(
                    GoBytePos(pos.0.saturating_sub(1_usize)),
                    p1,
                    GoSyntaxMsg(GO_ERR_INVALID_OCTAL_ESCAPE),
                )?)
            }
        }
        _ => Err(lexer_state::syntax_err(
            GoBytePos(pos.0.saturating_sub(1_usize)),
            lexer_state::utf8_char_end(text, pos),
            GoSyntaxMsg(GO_ERR_UNKNOWN_ESCAPE),
        )?),
    }
}

/// Validate `count` consecutive ASCII hexadecimal digits starting at `pos`.
fn scan_fixed_hex(
    text: GoSourceSlice<'_>,
    bytes: GoSourceBytes<'_>,
    pos: GoBytePos,
    count: GoByteCount,
) -> Result<GoBytePos, ParseError> {
    let end = pos.add(GoBytePos(count.0));
    let Some(slice) = bytes.0.get(pos.0..end.0) else {
        return Err(lexer_state::syntax_err(
            GoBytePos(pos.0.saturating_sub(2_usize)),
            GoBytePos(bytes.0.len()),
            GoSyntaxMsg(GO_ERR_TRUNCATED_HEX_ESCAPE),
        )?);
    };
    for (offset, &hex_byte) in slice.iter().enumerate() {
        if !hex_byte.is_ascii_hexdigit() {
            let bad = pos.add(GoBytePos(offset));
            let err_end = lexer_state::utf8_char_end(text, bad);
            return Err(lexer_state::syntax_err(
                GoBytePos(pos.0.saturating_sub(2_usize)),
                err_end,
                GoSyntaxMsg(GO_ERR_INVALID_HEX_DIGIT),
            )?);
        }
    }
    Ok(end)
}

/// Validate `count` hex digits (`\uHHHH` or `\UHHHHHHHH`) and verify a valid Unicode scalar value.
fn scan_unicode_escape(
    text: GoSourceSlice<'_>,
    bytes: GoSourceBytes<'_>,
    pos: GoBytePos,
    count: GoByteCount,
) -> Result<GoBytePos, ParseError> {
    let end = pos.add(GoBytePos(count.0));
    let Some(slice) = bytes.0.get(pos.0..end.0) else {
        return Err(lexer_state::syntax_err(
            GoBytePos(pos.0.saturating_sub(2_usize)),
            GoBytePos(bytes.0.len()),
            GoSyntaxMsg(GO_ERR_TRUNCATED_UNICODE_ESCAPE),
        )?);
    };
    let mut code_point = 0_u32;
    for (offset, &hex_byte) in slice.iter().enumerate() {
        let nibble = match hex_byte {
            b'0'..=b'9' => u32::from(hex_byte.saturating_sub(b'0')),
            b'a'..=b'f' => u32::from(hex_byte.saturating_sub(b'a')).saturating_add(10_u32),
            b'A'..=b'F' => u32::from(hex_byte.saturating_sub(b'A')).saturating_add(10_u32),
            _ => {
                let bad = pos.add(GoBytePos(offset));
                let err_end = lexer_state::utf8_char_end(text, bad);
                return Err(lexer_state::syntax_err(
                    GoBytePos(pos.0.saturating_sub(2_usize)),
                    err_end,
                    GoSyntaxMsg(GO_ERR_INVALID_UNICODE_HEX),
                )?);
            }
        };
        code_point = (code_point << 4_u32) | nibble;
    }
    if char::from_u32(code_point).is_none() {
        return Err(lexer_state::syntax_err(
            GoBytePos(pos.0.saturating_sub(2_usize)),
            end,
            GoSyntaxMsg(GO_ERR_INVALID_UNICODE_SCALAR),
        )?);
    }
    Ok(end)
}

/// Scan an `e`/`E`/`p`/`P` decimal exponent with optional `+`/`-` sign.
fn scan_exponent(bytes: GoSourceBytes<'_>, exp_pos: GoBytePos) -> Result<GoBytePos, ParseError> {
    let mut pos = exp_pos.add_one();
    if matches!(bytes.0.get(pos.0), Some(b'+' | b'-')) {
        pos = pos.add_one();
    }
    if bytes.0.get(pos.0) == Some(&b'_') {
        return Err(lexer_state::syntax_err(
            exp_pos,
            pos.add_one(),
            GoSyntaxMsg(GO_ERR_EXP_LEADING_UNDERSCORE),
        )?);
    }
    let mut digits = 0_usize;
    let mut prev_under = GoFlag::No;
    while let Some(&byte) = bytes.0.get(pos.0) {
        if byte.is_ascii_digit() {
            digits = digits.saturating_add(1_usize);
            prev_under = GoFlag::No;
            pos = pos.add_one();
        } else if byte == b'_' {
            if prev_under == GoFlag::Yes {
                return Err(lexer_state::syntax_err(
                    pos,
                    pos.add_one(),
                    GoSyntaxMsg(GO_ERR_EXP_CONSEC_UNDERSCORE),
                )?);
            }
            prev_under = GoFlag::Yes;
            pos = pos.add_one();
        } else {
            break;
        }
    }
    if prev_under == GoFlag::Yes {
        return Err(lexer_state::syntax_err(
            GoBytePos(pos.0.saturating_sub(1_usize)),
            pos,
            GoSyntaxMsg(GO_ERR_EXP_TRAILING_UNDERSCORE),
        )?);
    }
    if digits == 0_usize {
        return Err(lexer_state::syntax_err(
            exp_pos,
            pos,
            GoSyntaxMsg(GO_ERR_EXP_MISSING_DIGITS),
        )?);
    }
    Ok(pos)
}

/// Scan a `0x`/`0X` hexadecimal integer or float body starting at `start`.
fn scan_hex_body(bytes: GoSourceBytes<'_>, start: GoBytePos) -> Result<GoHexScan, ParseError> {
    let after_prefix = start.add_two();
    let mut pos = if bytes.0.get(after_prefix.0) == Some(&b'_') {
        after_prefix.add_one()
    } else {
        after_prefix
    };
    let int_scan = scan_radix_digits(bytes, pos, GoAsciiByte(b'f'))?;
    pos = int_scan.end;
    let mut total_digits = int_scan.digits.0;
    let mut saw_dot = GoFlag::No;
    if bytes.0.get(pos.0) == Some(&b'.') {
        saw_dot = GoFlag::Yes;
        let frac_start = pos.add_one();
        if bytes.0.get(frac_start.0) == Some(&b'_') {
            return Err(lexer_state::syntax_err(
                frac_start,
                frac_start.add_one(),
                GoSyntaxMsg(GO_ERR_HEX_DOT_UNDERSCORE),
            )?);
        }
        let frac = scan_radix_digits(bytes, frac_start, GoAsciiByte(b'f'))?;
        total_digits = total_digits.saturating_add(frac.digits.0);
        pos = frac.end;
    }
    if total_digits == 0_usize {
        return Err(lexer_state::syntax_err(
            start,
            pos,
            GoSyntaxMsg(GO_ERR_HEX_DIGIT),
        )?);
    }
    let kind = if matches!(bytes.0.get(pos.0), Some(b'p' | b'P')) {
        pos = scan_exponent(bytes, pos)?;
        GoLexKind::FloatLit
    } else if saw_dot == GoFlag::Yes {
        return Err(lexer_state::syntax_err(
            start,
            pos,
            GoSyntaxMsg(GO_ERR_HEX_FLOAT_EXP),
        )?);
    } else {
        GoLexKind::IntLit
    };
    Ok(GoHexScan { end: pos, kind })
}

/// Scan an interpreted string literal `"..."` starting at `"`.
pub(crate) fn scan_interpreted_string(lexer: &mut GoLexer<'_, '_>) -> Result<(), ParseError> {
    let start = lexer.pos;
    lexer.mark_token(GoTokenKind::DoubleQuote);
    let mut pos = start.add_one();
    let mut flags = 0_u8;
    while let Some(&byte) = lexer.bytes.0.get(pos.0) {
        if byte == b'"' {
            let end = pos.add_one();
            lexer.pos = end;
            return lexer.push_tok_with_flags(start, end, GoLexKind::StringLit, GoLexFlags(flags));
        }
        if byte == b'\\' {
            flags |= STR_FLAG_ESCAPED;
            pos = scan_escape(lexer.text, lexer.bytes, pos.add_one(), GoAsciiByte(b'"'))?;
        } else if byte == b'\n' {
            return Err(lexer_state::syntax_err(
                start,
                pos,
                GoSyntaxMsg(GO_ERR_UNTERM_STRING),
            )?);
        } else {
            pos = pos.add_one();
        }
    }
    Err(lexer_state::syntax_err(
        start,
        GoBytePos(lexer.bytes.0.len()),
        GoSyntaxMsg(GO_ERR_UNTERM_STRING),
    )?)
}

/// Scan a raw backtick string literal `` `...` `` starting at `` ` ``.
pub(crate) fn scan_raw_string(lexer: &mut GoLexer<'_, '_>) -> Result<(), ParseError> {
    let start = lexer.pos;
    lexer.mark_token(GoTokenKind::Backtick);
    let mut pos =
        lexer_state::skip_until_byte_swar(lexer.bytes, start.add_one(), GoSwarWord(WORD_BQUOTE));
    while let Some(&byte) = lexer.bytes.0.get(pos.0) {
        if byte == b'`' {
            let end = pos.add_one();
            lexer.pos = end;
            return lexer.push_tok(start, end, GoLexKind::RawStringLit);
        }
        pos = pos.add_one();
    }
    Err(lexer_state::syntax_err(
        start,
        GoBytePos(lexer.bytes.0.len()),
        GoSyntaxMsg(GO_ERR_UNTERM_RAW_STRING),
    )?)
}

/// Scan a Go rune literal `'...'` starting at `'`.
pub(crate) fn scan_rune(lexer: &mut GoLexer<'_, '_>) -> Result<(), ParseError> {
    let start = lexer.pos;
    let pos = start.add_one();
    let Some(&byte) = lexer.bytes.0.get(pos.0) else {
        return Err(lexer_state::syntax_err(
            start,
            GoBytePos(lexer.bytes.0.len()),
            GoSyntaxMsg(GO_ERR_UNTERM_RUNE),
        )?);
    };
    if byte == b'\'' || byte == b'\n' {
        return Err(lexer_state::syntax_err(
            start,
            pos.add_one(),
            GoSyntaxMsg(GO_ERR_EMPTY_RUNE),
        )?);
    }
    let after_char = if byte == b'\\' {
        scan_escape(lexer.text, lexer.bytes, pos.add_one(), GoAsciiByte(b'\''))?
    } else if byte < 0x80_u8 {
        pos.add_one()
    } else {
        let Some(ch) = lexer
            .text
            .0
            .get(pos.0..)
            .and_then(|rest| rest.chars().next())
        else {
            return Err(lexer_state::syntax_err(
                start,
                GoBytePos(lexer.bytes.0.len()),
                GoSyntaxMsg(GO_ERR_UNTERM_RUNE),
            )?);
        };
        pos.add(GoBytePos(ch.len_utf8()))
    };
    if lexer.bytes.0.get(after_char.0) != Some(&b'\'') {
        return Err(lexer_state::syntax_err(
            start,
            lexer_state::utf8_char_end(lexer.text, after_char),
            GoSyntaxMsg(GO_ERR_UNCLOSED_RUNE),
        )?);
    }
    let end = after_char.add_one();
    lexer.pos = end;
    lexer.push_tok(start, end, GoLexKind::RuneLit)
}

/// Scan a Go decimal/hex/octal/binary integer, float, or imaginary literal.
pub(crate) fn scan_number(lexer: &mut GoLexer<'_, '_>) -> Result<(), ParseError> {
    let start = lexer.pos;
    let mut pos = start;
    if lexer.bytes.0.get(pos.0) == Some(&b'0') {
        match lexer.bytes.0.get(pos.add_one().0).copied() {
            Some(b'x' | b'X') => {
                let hex = scan_hex_body(lexer.bytes, start)?;
                return lexer.finish_number(start, hex.end, hex.kind);
            }
            Some(b'b' | b'B') => {
                let body_start = pos.add_two();
                let scan_start = if lexer.bytes.0.get(body_start.0) == Some(&b'_') {
                    body_start.add_one()
                } else {
                    body_start
                };
                let scan = scan_radix_digits(lexer.bytes, scan_start, GoAsciiByte(b'1'))?;
                if scan.digits.0 == 0_usize {
                    return Err(lexer_state::syntax_err(
                        start,
                        scan.end,
                        GoSyntaxMsg(GO_ERR_BIN_DIGIT),
                    )?);
                }
                return lexer.finish_number(start, scan.end, GoLexKind::IntLit);
            }
            Some(b'o' | b'O') => {
                let body_start = pos.add_two();
                let scan_start = if lexer.bytes.0.get(body_start.0) == Some(&b'_') {
                    body_start.add_one()
                } else {
                    body_start
                };
                let scan = scan_radix_digits(lexer.bytes, scan_start, GoAsciiByte(b'7'))?;
                if scan.digits.0 == 0_usize {
                    return Err(lexer_state::syntax_err(
                        start,
                        scan.end,
                        GoSyntaxMsg(GO_ERR_OCT_DIGIT),
                    )?);
                }
                return lexer.finish_number(start, scan.end, GoLexKind::IntLit);
            }
            Some(_) | None => {}
        }
    }

    let int_scan = scan_dec_digits(lexer.bytes, pos)?;
    pos = int_scan.end;
    let mut kind = GoLexKind::IntLit;
    if lexer.bytes.0.get(pos.0) == Some(&b'.') {
        kind = GoLexKind::FloatLit;
        let frac_start = pos.add_one();
        if lexer.bytes.0.get(frac_start.0) == Some(&b'_') {
            return Err(lexer_state::syntax_err(
                frac_start,
                frac_start.add_one(),
                GoSyntaxMsg(GO_ERR_DOT_UNDERSCORE),
            )?);
        }
        let frac = scan_dec_digits(lexer.bytes, frac_start)?;
        pos = frac.end;
    }
    if matches!(lexer.bytes.0.get(pos.0), Some(b'e' | b'E')) {
        kind = GoLexKind::FloatLit;
        pos = scan_exponent(lexer.bytes, pos)?;
    }
    if lexer.bytes.0.get(pos.0) == Some(&b'i') {
        pos = pos.add_one();
        lexer.pos = pos;
        return lexer.push_tok(start, pos, GoLexKind::ImagLit);
    }
    if kind == GoLexKind::IntLit
        && lexer.bytes.0.get(start.0) == Some(&b'0')
        && int_scan.digits.0 > 1_usize
        && int_scan.saw_non_octal == GoFlag::Yes
    {
        return Err(lexer_state::syntax_err(
            start,
            pos,
            GoSyntaxMsg(GO_ERR_INVALID_OCT_DIGIT),
        )?);
    }
    lexer.finish_number(start, pos, kind)
}

/// Scan a `.digits` decimal floating-point literal starting at `.`.
pub(crate) fn scan_dot_float(lexer: &mut GoLexer<'_, '_>) -> Result<(), ParseError> {
    let start = lexer.pos;
    let frac = scan_dec_digits(lexer.bytes, start.add_one())?;
    let mut pos = frac.end;
    if matches!(lexer.bytes.0.get(pos.0), Some(b'e' | b'E')) {
        pos = scan_exponent(lexer.bytes, pos)?;
    }
    lexer.finish_number(start, pos, GoLexKind::FloatLit)
}
