//! Go 1.24 string, raw string, rune, escape, and numeric literal scanners for `passes::lexer`.

use super::super::schemas;
use super::super::types::{LexKind, LexToken};
use super::lexer::{AsiTrigger, Lexer, STR_FLAG_ESCAPED, skip_until_byte_swar};
use crate::domain::tokens::types::Token;
use ryo_language::{ByteSpan, Flag, Offset};

/// Replicated `` ` `` byte across 8 lanes for SWAR raw-string scanning.
const WORD_BQUOTE: u64 = 0x6060_6060_6060_6060_u64;

/// Outcome of scanning digits with optional single `_` separators.
#[derive(Clone, Copy)]
struct DigitScan {
    /// Byte offset after the last digit.
    end: usize,
    /// Number of actual digits (excluding `_`) scanned.
    digits: usize,
    /// Whether any `8` or `9` digit appeared (invalid in legacy octal integers).
    saw_non_octal: Flag,
}

/// Build a `ByteSpan` diagnostic covering `start..end` shifted by `bom`.
#[inline]
pub(super) fn err_span(start: usize, end: usize, bom: Offset) -> ByteSpan {
    ByteSpan {
        start: schemas::to_offset(start, bom),
        end: schemas::to_offset(end.max(start), bom),
    }
}

/// Build a `ByteSpan` covering the single UTF-8 character at `pos` (or empty span at EOF).
pub(super) fn err_char_span(text: &str, pos: usize, bom: Offset) -> ByteSpan {
    let end = text
        .get(pos..)
        .and_then(|rest| rest.chars().next())
        .map_or(pos, |ch| pos.saturating_add(ch.len_utf8()));
    err_span(pos, end, bom)
}

/// Scan decimal digits (`0..=9`) with Go `_` separator rules starting at `start`.
fn scan_dec_digits(bytes: &[u8], start: usize, bom: Offset) -> Result<DigitScan, ByteSpan> {
    let mut pos = start;
    let mut digits = 0_usize;
    let mut prev_under = Flag::Lowered;
    let mut saw_non_octal = Flag::Lowered;
    while let Some(&byte) = bytes.get(pos) {
        if byte.is_ascii_digit() {
            if byte >= b'8' {
                saw_non_octal = Flag::Raised;
            }
            digits = digits.saturating_add(1_usize);
            prev_under = Flag::Lowered;
            pos = pos.saturating_add(1_usize);
        } else if byte == b'_' {
            if prev_under == Flag::Raised {
                return Err(err_span(pos, pos.saturating_add(1_usize), bom));
            }
            prev_under = Flag::Raised;
            pos = pos.saturating_add(1_usize);
        } else {
            break;
        }
    }
    if prev_under == Flag::Raised {
        return Err(err_span(pos.saturating_sub(1_usize), pos, bom));
    }
    Ok(DigitScan {
        end: pos,
        digits,
        saw_non_octal,
    })
}

/// Scan radix digits (hex/octal/binary) with Go `_` separator rules starting at `start`.
fn scan_radix_digits(
    bytes: &[u8],
    start: usize,
    max_byte: u8,
    bom: Offset,
) -> Result<DigitScan, ByteSpan> {
    let mut pos = start;
    let mut digits = 0_usize;
    let mut prev_under = Flag::Lowered;
    while let Some(&byte) = bytes.get(pos) {
        let is_digit = if max_byte == b'f' {
            byte.is_ascii_hexdigit()
        } else {
            byte >= b'0' && byte <= max_byte
        };
        if is_digit {
            digits = digits.saturating_add(1_usize);
            prev_under = Flag::Lowered;
            pos = pos.saturating_add(1_usize);
        } else if byte == b'_' {
            if prev_under == Flag::Raised {
                return Err(err_span(pos, pos.saturating_add(1_usize), bom));
            }
            prev_under = Flag::Raised;
            pos = pos.saturating_add(1_usize);
        } else {
            break;
        }
    }
    if prev_under == Flag::Raised {
        return Err(err_span(pos.saturating_sub(1_usize), pos, bom));
    }
    Ok(DigitScan {
        end: pos,
        digits,
        saw_non_octal: Flag::Lowered,
    })
}

/// Validate a backslash escape sequence starting immediately after `\` at `pos`.
fn scan_escape(bytes: &[u8], pos: usize, quote: u8, bom: Offset) -> Result<usize, ByteSpan> {
    let Some(&esc) = bytes.get(pos) else {
        return Err(err_span(pos.saturating_sub(1_usize), pos, bom));
    };
    match esc {
        b'a' | b'b' | b'f' | b'n' | b'r' | b't' | b'v' | b'\\' => Ok(pos.saturating_add(1_usize)),
        b'"' if quote == b'"' => Ok(pos.saturating_add(1_usize)),
        b'\'' if quote == b'\'' => Ok(pos.saturating_add(1_usize)),
        b'x' => scan_fixed_hex(bytes, pos.saturating_add(1_usize), 2_usize, bom),
        b'u' => scan_fixed_hex(bytes, pos.saturating_add(1_usize), 4_usize, bom),
        b'U' => scan_fixed_hex(bytes, pos.saturating_add(1_usize), 8_usize, bom),
        b'0'..=b'7' => {
            let p1 = pos.saturating_add(1_usize);
            let p2 = pos.saturating_add(2_usize);
            let b1 = bytes.get(p1).copied();
            let b2 = bytes.get(p2).copied();
            if matches!(b1, Some(b'0'..=b'7')) && matches!(b2, Some(b'0'..=b'7')) {
                Ok(pos.saturating_add(3_usize))
            } else {
                Err(err_span(pos.saturating_sub(1_usize), p1, bom))
            }
        }
        _ => Err(err_span(
            pos.saturating_sub(1_usize),
            pos.saturating_add(1_usize),
            bom,
        )),
    }
}

/// Validate `count` consecutive ASCII hexadecimal digits starting at `pos`.
fn scan_fixed_hex(bytes: &[u8], pos: usize, count: usize, bom: Offset) -> Result<usize, ByteSpan> {
    let end = pos.saturating_add(count);
    let Some(slice) = bytes.get(pos..end) else {
        return Err(err_span(pos.saturating_sub(2_usize), bytes.len(), bom));
    };
    for &hex_byte in slice {
        if !hex_byte.is_ascii_hexdigit() {
            return Err(err_span(pos.saturating_sub(2_usize), end, bom));
        }
    }
    Ok(end)
}

/// Scan an interpreted string literal `"..."` starting at `"`.
pub(super) fn scan_interpreted_string(lexer: &mut Lexer<'_, '_>) -> Result<(), ByteSpan> {
    let start = lexer.pos;
    lexer.mark_token(Token::DoubleQuote);
    let mut pos = start.saturating_add(1_usize);
    let mut flags = 0_u8;
    while let Some(&byte) = lexer.bytes.get(pos) {
        if byte == b'"' {
            let end = pos.saturating_add(1_usize);
            lexer.pos = end;
            lexer.asi = AsiTrigger::Triggers;
            lexer.out.push(LexToken {
                start: schemas::usize_to_u32(start),
                end: schemas::usize_to_u32(end),
                kind: LexKind::StringLit,
                flags,
            });
            return Ok(());
        }
        if byte == b'\\' {
            flags |= STR_FLAG_ESCAPED;
            pos = scan_escape(lexer.bytes, pos.saturating_add(1_usize), b'"', lexer.bom)?;
        } else if byte == b'\n' {
            return Err(err_span(start, pos, lexer.bom));
        } else {
            pos = pos.saturating_add(1_usize);
        }
    }
    Err(err_span(start, lexer.bytes.len(), lexer.bom))
}

/// Scan a raw backtick string literal `` `...` `` starting at `` ` ``.
pub(super) fn scan_raw_string(lexer: &mut Lexer<'_, '_>) -> Result<(), ByteSpan> {
    let start = lexer.pos;
    lexer.mark_token(Token::Backtick);
    let mut pos = skip_until_byte_swar(lexer.bytes, start.saturating_add(1_usize), WORD_BQUOTE);
    while let Some(&byte) = lexer.bytes.get(pos) {
        if byte == b'`' {
            let end = pos.saturating_add(1_usize);
            lexer.pos = end;
            lexer.push_tok(start, end, LexKind::RawStringLit);
            return Ok(());
        }
        pos = pos.saturating_add(1_usize);
    }
    Err(err_span(start, lexer.bytes.len(), lexer.bom))
}

/// Scan a Go rune literal `'...'` starting at `'`.
pub(super) fn scan_rune(lexer: &mut Lexer<'_, '_>) -> Result<(), ByteSpan> {
    let start = lexer.pos;
    let pos = start.saturating_add(1_usize);
    let Some(&byte) = lexer.bytes.get(pos) else {
        return Err(err_span(start, lexer.bytes.len(), lexer.bom));
    };
    if byte == b'\'' || byte == b'\n' {
        return Err(err_span(start, pos.saturating_add(1_usize), lexer.bom));
    }
    let after_char = if byte == b'\\' {
        scan_escape(lexer.bytes, pos.saturating_add(1_usize), b'\'', lexer.bom)?
    } else if byte < 0x80_u8 {
        pos.saturating_add(1_usize)
    } else {
        let Some(ch) = lexer.text.get(pos..).and_then(|rest| rest.chars().next()) else {
            return Err(err_span(start, lexer.bytes.len(), lexer.bom));
        };
        pos.saturating_add(ch.len_utf8())
    };
    if lexer.bytes.get(after_char) != Some(&b'\'') {
        return Err(err_span(
            start,
            after_char.saturating_add(1_usize).min(lexer.bytes.len()),
            lexer.bom,
        ));
    }
    let end = after_char.saturating_add(1_usize);
    lexer.pos = end;
    lexer.push_tok(start, end, LexKind::RuneLit);
    Ok(())
}

/// Scan a Go decimal/hex/octal/binary integer, float, or imaginary literal.
pub(super) fn scan_number(lexer: &mut Lexer<'_, '_>) -> Result<(), ByteSpan> {
    let start = lexer.pos;
    let mut pos = start;
    if lexer.bytes.get(pos) == Some(&b'0') {
        match lexer.bytes.get(pos.saturating_add(1_usize)).copied() {
            Some(b'x' | b'X') => return LitScanner(lexer).scan_hex_number(start),
            Some(b'b' | b'B') => {
                let body_start = pos.saturating_add(2_usize);
                let scan_start = if lexer.bytes.get(body_start) == Some(&b'_') {
                    body_start.saturating_add(1_usize)
                } else {
                    body_start
                };
                let scan = scan_radix_digits(lexer.bytes, scan_start, b'1', lexer.bom)?;
                if scan.digits == 0_usize {
                    return Err(err_span(start, scan.end, lexer.bom));
                }
                return LitScanner(lexer).finish_number(start, scan.end, LexKind::IntLit);
            }
            Some(b'o' | b'O') => {
                let body_start = pos.saturating_add(2_usize);
                let scan_start = if lexer.bytes.get(body_start) == Some(&b'_') {
                    body_start.saturating_add(1_usize)
                } else {
                    body_start
                };
                let scan = scan_radix_digits(lexer.bytes, scan_start, b'7', lexer.bom)?;
                if scan.digits == 0_usize {
                    return Err(err_span(start, scan.end, lexer.bom));
                }
                return LitScanner(lexer).finish_number(start, scan.end, LexKind::IntLit);
            }
            Some(_) | None => {}
        }
    }

    let int_scan = scan_dec_digits(lexer.bytes, pos, lexer.bom)?;
    pos = int_scan.end;
    let mut kind = LexKind::IntLit;
    if lexer.bytes.get(pos) == Some(&b'.') {
        kind = LexKind::FloatLit;
        let frac_start = pos.saturating_add(1_usize);
        if lexer.bytes.get(frac_start) == Some(&b'_') {
            return Err(err_span(
                frac_start,
                frac_start.saturating_add(1_usize),
                lexer.bom,
            ));
        }
        let frac = scan_dec_digits(lexer.bytes, frac_start, lexer.bom)?;
        pos = frac.end;
    }
    if matches!(lexer.bytes.get(pos), Some(b'e' | b'E')) {
        kind = LexKind::FloatLit;
        pos = scan_exponent(lexer.bytes, pos, lexer.bom)?;
    }
    if lexer.bytes.get(pos) == Some(&b'i') {
        pos = pos.saturating_add(1_usize);
        lexer.pos = pos;
        lexer.push_tok(start, pos, LexKind::ImagLit);
        return Ok(());
    }
    if kind == LexKind::IntLit
        && lexer.bytes.get(start) == Some(&b'0')
        && int_scan.digits > 1_usize
        && int_scan.saw_non_octal == Flag::Raised
    {
        return Err(err_span(start, pos, lexer.bom));
    }
    LitScanner(lexer).finish_number(start, pos, kind)
}

/// Scan a `.digits` decimal floating-point literal starting at `.`.
pub(super) fn scan_dot_float(lexer: &mut Lexer<'_, '_>) -> Result<(), ByteSpan> {
    let start = lexer.pos;
    let frac = scan_dec_digits(lexer.bytes, start.saturating_add(1_usize), lexer.bom)?;
    let mut pos = frac.end;
    if matches!(lexer.bytes.get(pos), Some(b'e' | b'E')) {
        pos = scan_exponent(lexer.bytes, pos, lexer.bom)?;
    }
    LitScanner(lexer).finish_number(start, pos, LexKind::FloatLit)
}

/// Scan an `e`/`E`/`p`/`P` decimal exponent with optional `+`/`-` sign.
fn scan_exponent(bytes: &[u8], exp_pos: usize, bom: Offset) -> Result<usize, ByteSpan> {
    let mut pos = exp_pos.saturating_add(1_usize);
    if matches!(bytes.get(pos), Some(b'+' | b'-')) {
        pos = pos.saturating_add(1_usize);
    }
    if bytes.get(pos) == Some(&b'_') {
        return Err(err_span(exp_pos, pos.saturating_add(1_usize), bom));
    }
    let mut digits = 0_usize;
    let mut prev_under = Flag::Lowered;
    while let Some(&byte) = bytes.get(pos) {
        if byte.is_ascii_digit() {
            digits = digits.saturating_add(1_usize);
            prev_under = Flag::Lowered;
            pos = pos.saturating_add(1_usize);
        } else if byte == b'_' {
            if prev_under == Flag::Raised {
                return Err(err_span(pos, pos.saturating_add(1_usize), bom));
            }
            prev_under = Flag::Raised;
            pos = pos.saturating_add(1_usize);
        } else {
            break;
        }
    }
    if prev_under == Flag::Raised {
        return Err(err_span(pos.saturating_sub(1_usize), pos, bom));
    }
    if digits == 0_usize {
        return Err(err_span(exp_pos, pos, bom));
    }
    Ok(pos)
}

/// Stateful literal-scanner wrapper over [`Lexer`].
struct LitScanner<'a, 'src, 'buf>(&'a mut Lexer<'src, 'buf>);

impl LitScanner<'_, '_, '_> {
    /// Scan a `0x`/`0X` hexadecimal integer, float, or imaginary literal.
    fn scan_hex_number(&mut self, start: usize) -> Result<(), ByteSpan> {
        let after_prefix = start.saturating_add(2_usize);
        let mut pos = if self.0.bytes.get(after_prefix) == Some(&b'_') {
            after_prefix.saturating_add(1_usize)
        } else {
            after_prefix
        };
        let int_scan = scan_radix_digits(self.0.bytes, pos, b'f', self.0.bom)?;
        pos = int_scan.end;
        let mut total_digits = int_scan.digits;
        let mut saw_dot = Flag::Lowered;
        if self.0.bytes.get(pos) == Some(&b'.') {
            saw_dot = Flag::Raised;
            let frac_start = pos.saturating_add(1_usize);
            if self.0.bytes.get(frac_start) == Some(&b'_') {
                return Err(err_span(
                    frac_start,
                    frac_start.saturating_add(1_usize),
                    self.0.bom,
                ));
            }
            let frac = scan_radix_digits(self.0.bytes, frac_start, b'f', self.0.bom)?;
            total_digits = total_digits.saturating_add(frac.digits);
            pos = frac.end;
        }
        if total_digits == 0_usize {
            return Err(err_span(start, pos, self.0.bom));
        }
        let kind = if matches!(self.0.bytes.get(pos), Some(b'p' | b'P')) {
            pos = scan_exponent(self.0.bytes, pos, self.0.bom)?;
            LexKind::FloatLit
        } else if saw_dot == Flag::Raised {
            return Err(err_span(start, pos, self.0.bom));
        } else {
            LexKind::IntLit
        };
        self.finish_number(start, pos, kind)
    }

    /// Finish a numeric literal, consuming optional trailing `i` imaginary suffix.
    #[inline]
    fn finish_number(
        &mut self,
        start: usize,
        mut end: usize,
        mut kind: LexKind,
    ) -> Result<(), ByteSpan> {
        if self.0.bytes.get(end) == Some(&b'i') {
            end = end.saturating_add(1_usize);
            kind = LexKind::ImagLit;
        }
        if let Some(&next) = self.0.bytes.get(end)
            && (next.is_ascii_alphanumeric() || next == b'_')
        {
            return Err(err_span(start, end.saturating_add(1_usize), self.0.bom));
        }
        self.0.pos = end;
        self.0.push_tok(start, end, kind);
        Ok(())
    }
}
