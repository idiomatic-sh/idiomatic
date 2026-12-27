//! Literal scanners (strings, chars, numbers, quasiquotes, TH quotes) and O(N) delimiter matcher.

use crate::arena::checked_u32;
use crate::constants::TOK_HAS_ESCAPE;
use crate::lex_tokens::HaskellLexKind;
use crate::syntax::HaskellFlag;
use ryo_parser::ParseError;

/// Outcome of scanning a quoted or bracketed Haskell literal starting at `start`.
#[derive(Clone, Copy, Debug)]
pub(crate) struct HsLitScan {
    /// Exclusive UTF-8 byte offset after the literal.
    pub(crate) end: usize,
    /// Visual 1-based column immediately after the literal.
    pub(crate) col: u32,
    /// Lexical kind (`IntLit`, `FloatLit`, `CharLit`, `StringLit`, `Quasiquote`, `ThQuote`, `ThTypedQuote`).
    pub(crate) kind: HaskellLexKind,
    /// Additional `TOK_*` flag bits (such as `TOK_HAS_ESCAPE`).
    pub(crate) flags: u8,
}

/// Construct a valid UTF-8 [`ParseError::Syntax`] span at `start..end`.
#[inline]
pub(crate) fn syntax_err(source: &str, start: usize, end: usize) -> ParseError {
    let clamped_start = start.min(source.len());
    let clamped_end = end.max(clamped_start).min(source.len());
    let start_bound = source.floor_char_boundary(clamped_start);
    let end_bound = source.ceil_char_boundary(clamped_end);
    match (checked_u32(start_bound), checked_u32(end_bound)) {
        (Ok(start_u32), Ok(end_u32)) => ParseError::Syntax {
            start: start_u32,
            end: end_u32,
            message: "invalid Haskell syntax",
        },
        _ => ParseError::SourceTooLarge {
            byte_len: source.len(),
        },
    }
}

/// Check whether an ASCII byte is a Haskell 2010 newline (`\n`, `\r`, or form feed `\f` `0x0c`).
#[inline]
pub(crate) const fn is_newline_byte(byte: u8) -> HaskellFlag {
    if matches!(byte, b'\n' | b'\r' | 0x0c_u8) {
        HaskellFlag::Yes
    } else {
        HaskellFlag::No
    }
}

/// Advance 1-based visual column across one byte (tabs expand to multiples of 8, newlines reset to 1).
#[inline]
pub(crate) const fn advance_col_byte(col: u32, byte: u8) -> u32 {
    if matches!(byte, b'\n' | b'\r' | 0x0c_u8) {
        1_u32
    } else if byte == b'\t' {
        let zero_based = col.saturating_sub(1_u32);
        let next_tab = (zero_based / 8_u32)
            .saturating_add(1_u32)
            .saturating_mul(8_u32);
        next_tab.saturating_add(1_u32)
    } else {
        col.saturating_add(1_u32)
    }
}

/// Scan an integer or floating-point literal starting at ASCII digit `bytes[start]`.
pub(crate) fn scan_number(bytes: &[u8], start: usize, col: u32) -> Result<HsLitScan, ParseError> {
    if bytes.get(start) == Some(&b'0')
        && let Some(&prefix) = bytes.get(start.saturating_add(1_usize))
        && matches!(prefix, b'x' | b'X' | b'o' | b'O' | b'b' | b'B')
    {
        return scan_prefixed_number(bytes, start, col, prefix);
    }
    scan_decimal_number(bytes, start, col)
}

/// Scan a `0x`, `0o`, or `0b` prefixed integer or hex-float literal.
fn scan_prefixed_number(
    bytes: &[u8],
    start: usize,
    col: u32,
    prefix: u8,
) -> Result<HsLitScan, ParseError> {
    let mut pos = start.saturating_add(2_usize);
    let mut kind = HaskellLexKind::IntLit;
    if matches!(prefix, b'x' | b'X') {
        while let Some(&byte) = bytes.get(pos) {
            if byte.is_ascii_hexdigit() || byte == b'_' {
                pos = pos.saturating_add(1_usize);
            } else {
                break;
            }
        }
        if bytes.get(pos) == Some(&b'.')
            && bytes
                .get(pos.saturating_add(1_usize))
                .is_some_and(u8::is_ascii_hexdigit)
        {
            kind = HaskellLexKind::FloatLit;
            pos = pos.saturating_add(1_usize);
            while let Some(&byte) = bytes.get(pos) {
                if byte.is_ascii_hexdigit() || byte == b'_' {
                    pos = pos.saturating_add(1_usize);
                } else {
                    break;
                }
            }
        }
        if bytes
            .get(pos)
            .is_some_and(|&byte| matches!(byte, b'p' | b'P'))
        {
            kind = HaskellLexKind::FloatLit;
            pos = scan_exponent(bytes, pos);
        }
    } else if matches!(prefix, b'o' | b'O') {
        while let Some(&byte) = bytes.get(pos) {
            if matches!(byte, b'0'..=b'7' | b'_') {
                pos = pos.saturating_add(1_usize);
            } else {
                break;
            }
        }
    } else {
        while let Some(&byte) = bytes.get(pos) {
            if matches!(byte, b'0' | b'1' | b'_') {
                pos = pos.saturating_add(1_usize);
            } else {
                break;
            }
        }
    }
    pos = scan_magic_hash_suffix(bytes, pos);
    let width = checked_u32(pos.saturating_sub(start))?;
    Ok(HsLitScan {
        end: pos,
        col: col.saturating_add(width),
        kind,
        flags: 0_u8,
    })
}

/// Scan a decimal integer or floating-point literal (never eating `..` in `1..10`).
fn scan_decimal_number(bytes: &[u8], start: usize, col: u32) -> Result<HsLitScan, ParseError> {
    let mut pos = start;
    let mut kind = HaskellLexKind::IntLit;
    while let Some(&byte) = bytes.get(pos) {
        if byte.is_ascii_digit() || byte == b'_' {
            pos = pos.saturating_add(1_usize);
        } else {
            break;
        }
    }
    if bytes.get(pos) == Some(&b'.')
        && bytes
            .get(pos.saturating_add(1_usize))
            .is_some_and(u8::is_ascii_digit)
    {
        kind = HaskellLexKind::FloatLit;
        pos = pos.saturating_add(1_usize);
        while let Some(&byte) = bytes.get(pos) {
            if byte.is_ascii_digit() || byte == b'_' {
                pos = pos.saturating_add(1_usize);
            } else {
                break;
            }
        }
    }
    if bytes
        .get(pos)
        .is_some_and(|&byte| matches!(byte, b'e' | b'E'))
        && has_exponent_digits(bytes, pos) == HaskellFlag::Yes
    {
        kind = HaskellLexKind::FloatLit;
        pos = scan_exponent(bytes, pos);
    }
    pos = scan_magic_hash_suffix(bytes, pos);
    let width = checked_u32(pos.saturating_sub(start))?;
    Ok(HsLitScan {
        end: pos,
        col: col.saturating_add(width),
        kind,
        flags: 0_u8,
    })
}

/// Check whether `e`/`E` at `pos` is followed by optional `+/-` and at least one digit.
fn has_exponent_digits(bytes: &[u8], pos: usize) -> HaskellFlag {
    let mut cur = pos.saturating_add(1_usize);
    if bytes
        .get(cur)
        .is_some_and(|&sign| matches!(sign, b'+' | b'-'))
    {
        cur = cur.saturating_add(1_usize);
    }
    if bytes.get(cur).is_some_and(u8::is_ascii_digit) {
        HaskellFlag::Yes
    } else {
        HaskellFlag::No
    }
}

/// Consume `[eEpP][+-]?[0-9_]+`.
fn scan_exponent(bytes: &[u8], pos: usize) -> usize {
    let mut cur = pos.saturating_add(1_usize);
    if bytes
        .get(cur)
        .is_some_and(|&sign| matches!(sign, b'+' | b'-'))
    {
        cur = cur.saturating_add(1_usize);
    }
    while let Some(&byte) = bytes.get(cur) {
        if byte.is_ascii_digit() || byte == b'_' {
            cur = cur.saturating_add(1_usize);
        } else {
            break;
        }
    }
    cur
}

/// Consume optional GHC `MagicHash` `#` or `##` suffix on unboxed literals (`1#`, `1##`, `1.0#`).
#[inline]
fn scan_magic_hash_suffix(bytes: &[u8], mut pos: usize) -> usize {
    if bytes.get(pos) == Some(&b'#') {
        pos = pos.saturating_add(1_usize);
        if bytes.get(pos) == Some(&b'#') {
            pos = pos.saturating_add(1_usize);
        }
    }
    pos
}

/// Outcome of inspecting a leading `'` byte (char literal vs `DataKinds`/TH tick).
#[derive(Clone, Copy, Debug)]
pub(crate) enum HsTickScan {
    /// Complete character literal (`'a'`, `'\n'`, `'\x1f'`, `'a'#`).
    Char(HsLitScan),
    /// Template Haskell type quote `''`.
    DoubleTick {
        /// Exclusive end offset.
        end: usize,
        /// Visual column after `''`.
        col: u32,
    },
    /// Single `'` `DataKinds` promotion or TH name quote.
    SingleTick {
        /// Exclusive end offset.
        end: usize,
        /// Visual column after `'`.
        col: u32,
    },
}

/// Disambiguate `'` at `start` between `CharLit`, `DoubleTick` (`''`), and `SingleTick` (`'`).
pub(crate) fn scan_tick_or_char(source: &str, start: usize, col: u32) -> HsTickScan {
    let bytes = source.as_bytes();
    let after_open = start.saturating_add(1_usize);
    let Some(&first) = bytes.get(after_open) else {
        return HsTickScan::SingleTick {
            end: after_open,
            col: col.saturating_add(1_u32),
        };
    };
    if first == b'\'' {
        return HsTickScan::DoubleTick {
            end: after_open.saturating_add(1_usize),
            col: col.saturating_add(2_u32),
        };
    }
    if is_newline_byte(first) == HaskellFlag::Yes {
        return HsTickScan::SingleTick {
            end: after_open,
            col: col.saturating_add(1_u32),
        };
    }
    if first == b'\\' {
        return scan_escaped_char(bytes, after_open, col);
    }

    if let Some(rest) = source.get(after_open..)
        && let Some(ch) = rest.chars().next()
    {
        let next_pos = after_open.saturating_add(ch.len_utf8());
        if bytes.get(next_pos) == Some(&b'\'') {
            let mut end = next_pos.saturating_add(1_usize);
            let mut end_col = col.saturating_add(3_u32);
            if bytes.get(end) == Some(&b'#') {
                end = end.saturating_add(1_usize);
                end_col = end_col.saturating_add(1_u32);
            }
            return HsTickScan::Char(HsLitScan {
                end,
                col: end_col,
                kind: HaskellLexKind::CharLit,
                flags: 0_u8,
            });
        }
    }

    HsTickScan::SingleTick {
        end: after_open,
        col: col.saturating_add(1_u32),
    }
}

/// Scan an escaped Haskell character literal `'\...'`.
fn scan_escaped_char(bytes: &[u8], after_open: usize, col: u32) -> HsTickScan {
    let mut cur = after_open.saturating_add(1_usize);
    let mut cur_col = col.saturating_add(2_u32);
    let Some(&esc) = bytes.get(cur) else {
        return HsTickScan::SingleTick {
            end: after_open,
            col: col.saturating_add(1_u32),
        };
    };
    if is_newline_byte(esc) == HaskellFlag::Yes {
        return HsTickScan::SingleTick {
            end: after_open,
            col: col.saturating_add(1_u32),
        };
    }
    cur = cur.saturating_add(1_usize);
    cur_col = cur_col.saturating_add(1_u32);
    if esc == b'^'
        && bytes
            .get(cur)
            .is_some_and(|&nb| is_newline_byte(nb) == HaskellFlag::No)
    {
        cur = cur.saturating_add(1_usize);
        cur_col = cur_col.saturating_add(1_u32);
    } else {
        while let Some(&nb) = bytes.get(cur) {
            if nb == b'\'' || is_newline_byte(nb) == HaskellFlag::Yes {
                break;
            }
            if nb.is_ascii_alphanumeric() {
                cur = cur.saturating_add(1_usize);
                cur_col = cur_col.saturating_add(1_u32);
            } else {
                break;
            }
        }
    }
    if bytes.get(cur) == Some(&b'\'') {
        let mut end = cur.saturating_add(1_usize);
        let mut end_col = cur_col.saturating_add(1_u32);
        if bytes.get(end) == Some(&b'#') {
            end = end.saturating_add(1_usize);
            end_col = end_col.saturating_add(1_u32);
        }
        return HsTickScan::Char(HsLitScan {
            end,
            col: end_col,
            kind: HaskellLexKind::CharLit,
            flags: TOK_HAS_ESCAPE,
        });
    }
    HsTickScan::SingleTick {
        end: after_open,
        col: col.saturating_add(1_u32),
    }
}

/// Scan a Haskell double-quoted string literal (including string gaps `\  \n  \` and GHC `"""..."""`).
pub(crate) fn scan_string(source: &str, start: usize, col: u32) -> Result<HsLitScan, ParseError> {
    let bytes = source.as_bytes();
    if bytes.get(start..start.saturating_add(3_usize)) == Some(b"\"\"\"") {
        return scan_multiline_string(source, start, col);
    }
    scan_singleline_string(source, start, col)
}

/// Scan GHC 9.10 multiline string literal `""" ... """`.
fn scan_multiline_string(source: &str, start: usize, col: u32) -> Result<HsLitScan, ParseError> {
    let bytes = source.as_bytes();
    let mut pos = start.saturating_add(3_usize);
    let mut cur_col = col.saturating_add(3_u32);
    let mut flags = 0_u8;
    while let Some(&byte) = bytes.get(pos) {
        if bytes.get(pos..pos.saturating_add(3_usize)) == Some(b"\"\"\"") {
            pos = pos.saturating_add(3_usize);
            cur_col = cur_col.saturating_add(3_u32);
            if bytes.get(pos) == Some(&b'#') {
                pos = pos.saturating_add(1_usize);
                cur_col = cur_col.saturating_add(1_u32);
            }
            return Ok(HsLitScan {
                end: pos,
                col: cur_col,
                kind: HaskellLexKind::StringLit,
                flags,
            });
        }
        if byte == b'\\' {
            flags |= TOK_HAS_ESCAPE;
            pos = pos.saturating_add(1_usize);
            cur_col = cur_col.saturating_add(1_u32);
            if let Some(&esc) = bytes.get(pos) {
                pos = pos.saturating_add(1_usize);
                cur_col = advance_col_byte(cur_col, esc);
            }
            continue;
        }
        if byte == b'\r' && bytes.get(pos.saturating_add(1_usize)) == Some(&b'\n') {
            pos = pos.saturating_add(2_usize);
            cur_col = 1_u32;
            continue;
        }
        if byte < 0x80_u8 {
            pos = pos.saturating_add(1_usize);
            cur_col = advance_col_byte(cur_col, byte);
        } else if let Some(ch) = source.get(pos..).and_then(|rest| rest.chars().next()) {
            pos = pos.saturating_add(ch.len_utf8());
            cur_col = cur_col.saturating_add(1_u32);
        } else {
            break;
        }
    }
    Err(syntax_err(source, start, bytes.len()))
}

/// Flat state machine mode for single-line Haskell string scanning (zero nested loops).
#[derive(Clone, Copy, PartialEq, Eq)]
enum HsStringScanMode {
    /// Ordinary string body characters.
    Body,
    /// Inside a backslash-delimited string gap `\ ... \`.
    Gap,
}

/// Scan a standard Haskell double-quoted string literal (supporting escapes and string gaps).
fn scan_singleline_string(source: &str, start: usize, col: u32) -> Result<HsLitScan, ParseError> {
    let bytes = source.as_bytes();
    let mut pos = start.saturating_add(1_usize);
    let mut cur_col = col.saturating_add(1_u32);
    let mut flags = 0_u8;
    let mut mode = HsStringScanMode::Body;
    while let Some(&byte) = bytes.get(pos) {
        if mode == HsStringScanMode::Gap {
            if byte == b'\r' && bytes.get(pos.saturating_add(1_usize)) == Some(&b'\n') {
                pos = pos.saturating_add(2_usize);
                cur_col = 1_u32;
                continue;
            }
            if matches!(byte, b' ' | b'\t' | b'\n' | b'\r' | 0x0b_u8 | 0x0c_u8) {
                pos = pos.saturating_add(1_usize);
                cur_col = advance_col_byte(cur_col, byte);
                continue;
            }
            if byte != b'\\' {
                return Err(syntax_err(source, start, pos));
            }
            pos = pos.saturating_add(1_usize);
            cur_col = cur_col.saturating_add(1_u32);
            mode = HsStringScanMode::Body;
            continue;
        }
        if byte == b'"' {
            pos = pos.saturating_add(1_usize);
            cur_col = cur_col.saturating_add(1_u32);
            if bytes.get(pos) == Some(&b'#') {
                pos = pos.saturating_add(1_usize);
                cur_col = cur_col.saturating_add(1_u32);
            }
            return Ok(HsLitScan {
                end: pos,
                col: cur_col,
                kind: HaskellLexKind::StringLit,
                flags,
            });
        }
        if is_newline_byte(byte) == HaskellFlag::Yes {
            return Err(syntax_err(source, start, pos));
        }
        if byte == b'\\' {
            flags |= TOK_HAS_ESCAPE;
            pos = pos.saturating_add(1_usize);
            cur_col = cur_col.saturating_add(1_u32);
            let Some(&next) = bytes.get(pos) else {
                return Err(syntax_err(source, start, pos));
            };
            if matches!(next, b' ' | b'\t' | b'\n' | b'\r' | 0x0b_u8 | 0x0c_u8) {
                mode = HsStringScanMode::Gap;
            } else if next < 0x80_u8 {
                pos = pos.saturating_add(1_usize);
                cur_col = advance_col_byte(cur_col, next);
            } else if let Some(ch) = source.get(pos..).and_then(|rest| rest.chars().next()) {
                pos = pos.saturating_add(ch.len_utf8());
                cur_col = cur_col.saturating_add(1_u32);
            } else {
                return Err(syntax_err(source, start, pos));
            }
            continue;
        }
        if byte < 0x80_u8 {
            pos = pos.saturating_add(1_usize);
            cur_col = advance_col_byte(cur_col, byte);
        } else if let Some(ch) = source.get(pos..).and_then(|rest| rest.chars().next()) {
            pos = pos.saturating_add(ch.len_utf8());
            cur_col = cur_col.saturating_add(1_u32);
        } else {
            break;
        }
    }
    Err(syntax_err(source, start, bytes.len()))
}
