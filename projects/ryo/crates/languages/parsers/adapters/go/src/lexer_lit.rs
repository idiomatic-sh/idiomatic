//! Go 1.24 string, raw string, rune, escape, and numeric literal scanners implemented on [`GoLexer`].

use crate::constants::STR_FLAG_ESCAPED;
use crate::lexer::{GoLexer, skip_until_byte_swar};
use crate::syntax::GoFlag;
use crate::tokens::{GoLexKind, GoTokenKind};
use ryo_parser::{ParseError, checked_offset};

/// Replicated `` ` `` byte across 8 lanes for SWAR raw-string scanning.
const WORD_BQUOTE: u64 = 0x6060_6060_6060_6060_u64;

/// Outcome of scanning digits with optional single `_` separators.
#[derive(Clone, Copy)]
struct GoDigitScan {
    /// Byte offset after the last digit.
    end: usize,
    /// Number of actual digits (excluding `_`) scanned.
    digits: usize,
    /// Whether any `8` or `9` digit appeared (invalid in legacy octal integers).
    saw_non_octal: GoFlag,
}

/// Construct a checked UTF-8 [`ParseError::Syntax`] covering `start..end`.
#[inline]
pub(crate) fn syntax_err(
    start: usize,
    end: usize,
    message: &'static str,
) -> Result<ParseError, ParseError> {
    let start_off = checked_offset(start)?;
    let end_off = checked_offset(end.max(start))?;
    Ok(ParseError::Syntax {
        start: u32::from(start_off),
        end: u32::from(end_off),
        message,
    })
}

/// Advance `pos` to the end of the UTF-8 character starting at `pos` (preserving char boundaries).
fn utf8_char_end(text: &str, pos: usize) -> usize {
    text.get(pos..)
        .and_then(|rest| rest.chars().next())
        .map_or(pos, |ch| pos.saturating_add(ch.len_utf8()))
}

/// Construct a checked UTF-8 [`ParseError::Syntax`] covering the character at `pos`.
pub(crate) fn syntax_char_err(
    text: &str,
    pos: usize,
    message: &'static str,
) -> Result<ParseError, ParseError> {
    syntax_err(pos, utf8_char_end(text, pos), message)
}

/// Scan decimal digits (`0..=9`) with Go `_` separator rules starting at `start`.
fn scan_dec_digits(bytes: &[u8], start: usize) -> Result<GoDigitScan, ParseError> {
    let mut pos = start;
    let mut digits = 0_usize;
    let mut prev_under = GoFlag::No;
    let mut saw_non_octal = GoFlag::No;
    while let Some(&byte) = bytes.get(pos) {
        if byte.is_ascii_digit() {
            if byte >= b'8' {
                saw_non_octal = GoFlag::Yes;
            }
            digits = digits.saturating_add(1_usize);
            prev_under = GoFlag::No;
            pos = pos.saturating_add(1_usize);
        } else if byte == b'_' {
            if prev_under == GoFlag::Yes {
                return Err(syntax_err(
                    pos,
                    pos.saturating_add(1_usize),
                    "consecutive underscore in numeric literal",
                )?);
            }
            prev_under = GoFlag::Yes;
            pos = pos.saturating_add(1_usize);
        } else {
            break;
        }
    }
    if prev_under == GoFlag::Yes {
        return Err(syntax_err(
            pos.saturating_sub(1_usize),
            pos,
            "trailing underscore in numeric literal",
        )?);
    }
    Ok(GoDigitScan {
        end: pos,
        digits,
        saw_non_octal,
    })
}

/// Scan radix digits (hex/octal/binary) with Go `_` separator rules starting at `start`.
fn scan_radix_digits(bytes: &[u8], start: usize, max_byte: u8) -> Result<GoDigitScan, ParseError> {
    let mut pos = start;
    let mut digits = 0_usize;
    let mut prev_under = GoFlag::No;
    while let Some(&byte) = bytes.get(pos) {
        let is_digit = if max_byte == b'f' {
            byte.is_ascii_hexdigit()
        } else {
            byte >= b'0' && byte <= max_byte
        };
        if is_digit {
            digits = digits.saturating_add(1_usize);
            prev_under = GoFlag::No;
            pos = pos.saturating_add(1_usize);
        } else if byte == b'_' {
            if prev_under == GoFlag::Yes {
                return Err(syntax_err(
                    pos,
                    pos.saturating_add(1_usize),
                    "consecutive underscore in radix literal",
                )?);
            }
            prev_under = GoFlag::Yes;
            pos = pos.saturating_add(1_usize);
        } else {
            break;
        }
    }
    if prev_under == GoFlag::Yes {
        return Err(syntax_err(
            pos.saturating_sub(1_usize),
            pos,
            "trailing underscore in radix literal",
        )?);
    }
    Ok(GoDigitScan {
        end: pos,
        digits,
        saw_non_octal: GoFlag::No,
    })
}

/// Validate a backslash escape sequence starting immediately after `\` at `pos`.
fn scan_escape(text: &str, bytes: &[u8], pos: usize, quote: u8) -> Result<usize, ParseError> {
    let Some(&esc) = bytes.get(pos) else {
        return Err(syntax_err(
            pos.saturating_sub(1_usize),
            pos,
            "incomplete escape sequence",
        )?);
    };
    match esc {
        b'a' | b'b' | b'f' | b'n' | b'r' | b't' | b'v' | b'\\' => Ok(pos.saturating_add(1_usize)),
        b'"' if quote == b'"' => Ok(pos.saturating_add(1_usize)),
        b'\'' if quote == b'\'' => Ok(pos.saturating_add(1_usize)),
        b'x' => scan_fixed_hex(text, bytes, pos.saturating_add(1_usize), 2_usize),
        b'u' => scan_unicode_escape(text, bytes, pos.saturating_add(1_usize), 4_usize),
        b'U' => scan_unicode_escape(text, bytes, pos.saturating_add(1_usize), 8_usize),
        b'0'..=b'7' => {
            let p1 = pos.saturating_add(1_usize);
            let p2 = pos.saturating_add(2_usize);
            let b1 = bytes.get(p1).copied();
            let b2 = bytes.get(p2).copied();
            if matches!(b1, Some(b'0'..=b'7')) && matches!(b2, Some(b'0'..=b'7')) {
                let end = pos.saturating_add(3_usize);
                if esc > b'3' {
                    return Err(syntax_err(
                        pos.saturating_sub(1_usize),
                        end,
                        "octal escape value exceeds 255",
                    )?);
                }
                Ok(end)
            } else {
                Err(syntax_err(
                    pos.saturating_sub(1_usize),
                    p1,
                    "invalid octal escape sequence",
                )?)
            }
        }
        _ => Err(syntax_err(
            pos.saturating_sub(1_usize),
            utf8_char_end(text, pos),
            "unknown escape sequence",
        )?),
    }
}

/// Validate `count` consecutive ASCII hexadecimal digits starting at `pos`.
fn scan_fixed_hex(text: &str, bytes: &[u8], pos: usize, count: usize) -> Result<usize, ParseError> {
    let end = pos.saturating_add(count);
    let Some(slice) = bytes.get(pos..end) else {
        return Err(syntax_err(
            pos.saturating_sub(2_usize),
            bytes.len(),
            "truncated hex escape sequence",
        )?);
    };
    for (offset, &hex_byte) in slice.iter().enumerate() {
        if !hex_byte.is_ascii_hexdigit() {
            let bad = pos.saturating_add(offset);
            let err_end = text
                .get(bad..)
                .and_then(|rest| rest.chars().next())
                .map_or(bad, |ch| bad.saturating_add(ch.len_utf8()));
            return Err(syntax_err(
                pos.saturating_sub(2_usize),
                err_end,
                "invalid hex digit in escape sequence",
            )?);
        }
    }
    Ok(end)
}

/// Validate `count` hex digits (`\uXXXX` or `\UXXXXXXXX`) and verify a valid Unicode scalar value.
fn scan_unicode_escape(
    text: &str,
    bytes: &[u8],
    pos: usize,
    count: usize,
) -> Result<usize, ParseError> {
    let end = pos.saturating_add(count);
    let Some(slice) = bytes.get(pos..end) else {
        return Err(syntax_err(
            pos.saturating_sub(2_usize),
            bytes.len(),
            "truncated Unicode escape sequence",
        )?);
    };
    let mut code_point = 0_u32;
    for (offset, &hex_byte) in slice.iter().enumerate() {
        let nibble = match hex_byte {
            b'0'..=b'9' => u32::from(hex_byte.saturating_sub(b'0')),
            b'a'..=b'f' => u32::from(hex_byte.saturating_sub(b'a')).saturating_add(10_u32),
            b'A'..=b'F' => u32::from(hex_byte.saturating_sub(b'A')).saturating_add(10_u32),
            _ => {
                let bad = pos.saturating_add(offset);
                let err_end = text
                    .get(bad..)
                    .and_then(|rest| rest.chars().next())
                    .map_or(bad, |ch| bad.saturating_add(ch.len_utf8()));
                return Err(syntax_err(
                    pos.saturating_sub(2_usize),
                    err_end,
                    "invalid hex digit in Unicode escape",
                )?);
            }
        };
        code_point = (code_point << 4_u32) | nibble;
    }
    if char::from_u32(code_point).is_none() {
        return Err(syntax_err(
            pos.saturating_sub(2_usize),
            end,
            "invalid Unicode scalar value in escape",
        )?);
    }
    Ok(end)
}

/// Scan an `e`/`E`/`p`/`P` decimal exponent with optional `+`/`-` sign.
fn scan_exponent(bytes: &[u8], exp_pos: usize) -> Result<usize, ParseError> {
    let mut pos = exp_pos.saturating_add(1_usize);
    if matches!(bytes.get(pos), Some(b'+' | b'-')) {
        pos = pos.saturating_add(1_usize);
    }
    if bytes.get(pos) == Some(&b'_') {
        return Err(syntax_err(
            exp_pos,
            pos.saturating_add(1_usize),
            "leading underscore in exponent",
        )?);
    }
    let mut digits = 0_usize;
    let mut prev_under = GoFlag::No;
    while let Some(&byte) = bytes.get(pos) {
        if byte.is_ascii_digit() {
            digits = digits.saturating_add(1_usize);
            prev_under = GoFlag::No;
            pos = pos.saturating_add(1_usize);
        } else if byte == b'_' {
            if prev_under == GoFlag::Yes {
                return Err(syntax_err(
                    pos,
                    pos.saturating_add(1_usize),
                    "consecutive underscore in exponent",
                )?);
            }
            prev_under = GoFlag::Yes;
            pos = pos.saturating_add(1_usize);
        } else {
            break;
        }
    }
    if prev_under == GoFlag::Yes {
        return Err(syntax_err(
            pos.saturating_sub(1_usize),
            pos,
            "trailing underscore in exponent",
        )?);
    }
    if digits == 0_usize {
        return Err(syntax_err(exp_pos, pos, "missing digits in exponent")?);
    }
    Ok(pos)
}

/// Internal literal-scanning operations implemented directly on [`GoLexer`] without wrapper structs.
pub(crate) trait GoLitScan {
    /// Scan an interpreted string literal `"..."` starting at `"`.
    fn scan_interpreted_string(&mut self) -> Result<(), ParseError>;
    /// Scan a raw backtick string literal `` `...` `` starting at `` ` ``.
    fn scan_raw_string(&mut self) -> Result<(), ParseError>;
    /// Scan a Go rune literal `'...'` starting at `'`.
    fn scan_rune(&mut self) -> Result<(), ParseError>;
    /// Scan a Go decimal/hex/octal/binary integer, float, or imaginary literal.
    fn scan_number(&mut self) -> Result<(), ParseError>;
    /// Scan a `.digits` decimal floating-point literal starting at `.`.
    fn scan_dot_float(&mut self) -> Result<(), ParseError>;
    /// Scan a `0x`/`0X` hexadecimal integer, float, or imaginary literal.
    fn scan_hex_number(&mut self, start: usize) -> Result<(), ParseError>;
    /// Finish a numeric literal, consuming optional trailing `i` imaginary suffix.
    fn finish_number(
        &mut self,
        start: usize,
        end: usize,
        kind: GoLexKind,
    ) -> Result<(), ParseError>;
}

impl GoLitScan for GoLexer<'_, '_> {
    fn scan_interpreted_string(&mut self) -> Result<(), ParseError> {
        let start = self.pos;
        self.mark_token(GoTokenKind::DoubleQuote);
        let mut pos = start.saturating_add(1_usize);
        let mut flags = 0_u8;
        while let Some(&byte) = self.bytes.get(pos) {
            if byte == b'"' {
                let end = pos.saturating_add(1_usize);
                self.pos = end;
                return self.push_tok_with_flags(start, end, GoLexKind::StringLit, flags);
            }
            if byte == b'\\' {
                flags |= STR_FLAG_ESCAPED;
                pos = scan_escape(self.text, self.bytes, pos.saturating_add(1_usize), b'"')?;
            } else if byte == b'\n' {
                return Err(syntax_err(start, pos, "unterminated string literal")?);
            } else {
                pos = pos.saturating_add(1_usize);
            }
        }
        Err(syntax_err(
            start,
            self.bytes.len(),
            "unterminated string literal",
        )?)
    }

    fn scan_raw_string(&mut self) -> Result<(), ParseError> {
        let start = self.pos;
        self.mark_token(GoTokenKind::Backtick);
        let mut pos = skip_until_byte_swar(self.bytes, start.saturating_add(1_usize), WORD_BQUOTE);
        while let Some(&byte) = self.bytes.get(pos) {
            if byte == b'`' {
                let end = pos.saturating_add(1_usize);
                self.pos = end;
                return self.push_tok(start, end, GoLexKind::RawStringLit);
            }
            pos = pos.saturating_add(1_usize);
        }
        Err(syntax_err(
            start,
            self.bytes.len(),
            "unterminated raw string literal",
        )?)
    }

    fn scan_rune(&mut self) -> Result<(), ParseError> {
        let start = self.pos;
        let pos = start.saturating_add(1_usize);
        let Some(&byte) = self.bytes.get(pos) else {
            return Err(syntax_err(
                start,
                self.bytes.len(),
                "unterminated rune literal",
            )?);
        };
        if byte == b'\'' || byte == b'\n' {
            return Err(syntax_err(
                start,
                pos.saturating_add(1_usize),
                "empty or newline rune literal",
            )?);
        }
        let after_char = if byte == b'\\' {
            scan_escape(self.text, self.bytes, pos.saturating_add(1_usize), b'\'')?
        } else if byte < 0x80_u8 {
            pos.saturating_add(1_usize)
        } else {
            let Some(ch) = self.text.get(pos..).and_then(|rest| rest.chars().next()) else {
                return Err(syntax_err(
                    start,
                    self.bytes.len(),
                    "unterminated rune literal",
                )?);
            };
            pos.saturating_add(ch.len_utf8())
        };
        if self.bytes.get(after_char) != Some(&b'\'') {
            return Err(syntax_err(
                start,
                utf8_char_end(self.text, after_char),
                "unclosed rune literal",
            )?);
        }
        let end = after_char.saturating_add(1_usize);
        self.pos = end;
        self.push_tok(start, end, GoLexKind::RuneLit)
    }

    fn scan_number(&mut self) -> Result<(), ParseError> {
        let start = self.pos;
        let mut pos = start;
        if self.bytes.get(pos) == Some(&b'0') {
            match self.bytes.get(pos.saturating_add(1_usize)).copied() {
                Some(b'x' | b'X') => return self.scan_hex_number(start),
                Some(b'b' | b'B') => {
                    let body_start = pos.saturating_add(2_usize);
                    let scan_start = if self.bytes.get(body_start) == Some(&b'_') {
                        body_start.saturating_add(1_usize)
                    } else {
                        body_start
                    };
                    let scan = scan_radix_digits(self.bytes, scan_start, b'1')?;
                    if scan.digits == 0_usize {
                        return Err(syntax_err(
                            start,
                            scan.end,
                            "binary literal requires at least one digit",
                        )?);
                    }
                    return self.finish_number(start, scan.end, GoLexKind::IntLit);
                }
                Some(b'o' | b'O') => {
                    let body_start = pos.saturating_add(2_usize);
                    let scan_start = if self.bytes.get(body_start) == Some(&b'_') {
                        body_start.saturating_add(1_usize)
                    } else {
                        body_start
                    };
                    let scan = scan_radix_digits(self.bytes, scan_start, b'7')?;
                    if scan.digits == 0_usize {
                        return Err(syntax_err(
                            start,
                            scan.end,
                            "octal literal requires at least one digit",
                        )?);
                    }
                    return self.finish_number(start, scan.end, GoLexKind::IntLit);
                }
                Some(_) | None => {}
            }
        }

        let int_scan = scan_dec_digits(self.bytes, pos)?;
        pos = int_scan.end;
        let mut kind = GoLexKind::IntLit;
        if self.bytes.get(pos) == Some(&b'.') {
            kind = GoLexKind::FloatLit;
            let frac_start = pos.saturating_add(1_usize);
            if self.bytes.get(frac_start) == Some(&b'_') {
                return Err(syntax_err(
                    frac_start,
                    frac_start.saturating_add(1_usize),
                    "underscore immediately after decimal point",
                )?);
            }
            let frac = scan_dec_digits(self.bytes, frac_start)?;
            pos = frac.end;
        }
        if matches!(self.bytes.get(pos), Some(b'e' | b'E')) {
            kind = GoLexKind::FloatLit;
            pos = scan_exponent(self.bytes, pos)?;
        }
        if self.bytes.get(pos) == Some(&b'i') {
            pos = pos.saturating_add(1_usize);
            self.pos = pos;
            return self.push_tok(start, pos, GoLexKind::ImagLit);
        }
        if kind == GoLexKind::IntLit
            && self.bytes.get(start) == Some(&b'0')
            && int_scan.digits > 1_usize
            && int_scan.saw_non_octal == GoFlag::Yes
        {
            return Err(syntax_err(start, pos, "invalid digit in octal literal")?);
        }
        self.finish_number(start, pos, kind)
    }

    fn scan_dot_float(&mut self) -> Result<(), ParseError> {
        let start = self.pos;
        let frac = scan_dec_digits(self.bytes, start.saturating_add(1_usize))?;
        let mut pos = frac.end;
        if matches!(self.bytes.get(pos), Some(b'e' | b'E')) {
            pos = scan_exponent(self.bytes, pos)?;
        }
        self.finish_number(start, pos, GoLexKind::FloatLit)
    }

    fn scan_hex_number(&mut self, start: usize) -> Result<(), ParseError> {
        let after_prefix = start.saturating_add(2_usize);
        let mut pos = if self.bytes.get(after_prefix) == Some(&b'_') {
            after_prefix.saturating_add(1_usize)
        } else {
            after_prefix
        };
        let int_scan = scan_radix_digits(self.bytes, pos, b'f')?;
        pos = int_scan.end;
        let mut total_digits = int_scan.digits;
        let mut saw_dot = GoFlag::No;
        if self.bytes.get(pos) == Some(&b'.') {
            saw_dot = GoFlag::Yes;
            let frac_start = pos.saturating_add(1_usize);
            if self.bytes.get(frac_start) == Some(&b'_') {
                return Err(syntax_err(
                    frac_start,
                    frac_start.saturating_add(1_usize),
                    "underscore immediately after hexadecimal point",
                )?);
            }
            let frac = scan_radix_digits(self.bytes, frac_start, b'f')?;
            total_digits = total_digits.saturating_add(frac.digits);
            pos = frac.end;
        }
        if total_digits == 0_usize {
            return Err(syntax_err(
                start,
                pos,
                "hexadecimal literal requires at least one digit",
            )?);
        }
        let kind = if matches!(self.bytes.get(pos), Some(b'p' | b'P')) {
            pos = scan_exponent(self.bytes, pos)?;
            GoLexKind::FloatLit
        } else if saw_dot == GoFlag::Yes {
            return Err(syntax_err(
                start,
                pos,
                "hexadecimal floating-point literal requires p exponent",
            )?);
        } else {
            GoLexKind::IntLit
        };
        self.finish_number(start, pos, kind)
    }

    fn finish_number(
        &mut self,
        start: usize,
        mut end: usize,
        mut kind: GoLexKind,
    ) -> Result<(), ParseError> {
        if self.bytes.get(end) == Some(&b'i') {
            end = end.saturating_add(1_usize);
            kind = GoLexKind::ImagLit;
        }
        if let Some(&next) = self.bytes.get(end)
            && (next.is_ascii_alphanumeric() || next == b'_')
        {
            return Err(syntax_err(
                start,
                end.saturating_add(1_usize),
                "unexpected identifier character after numeric literal",
            )?);
        }
        self.pos = end;
        self.push_tok(start, end, kind)
    }
}
