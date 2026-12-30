//! Literal scanners (strings, chars, numbers) and visual column helpers for the Haskell lexer.

use crate::arena;
use crate::constants::{HS_B_TRIPLE_QUOTE, HS_ERR_SYNTAX, TOK_HAS_ESCAPE};
use crate::lex_tokens::HaskellLexKind;
use crate::schema::{
    HaskellLexFlags, HsAsciiByte, HsBytePos, HsSourceBytes, HsSourceSlice, VisualCol,
};
use crate::syntax::HaskellFlag;
use ryo_parser::ParseError;

/// Outcome of scanning a quoted or bracketed Haskell literal starting at `start`.
#[derive(Clone, Copy, Debug)]
pub(crate) struct HsLitScan {
    /// Exclusive UTF-8 byte offset after the literal.
    pub(crate) end: HsBytePos,
    /// Visual 1-based column immediately after the literal.
    pub(crate) col: VisualCol,
    /// Lexical kind (`IntLit`, `FloatLit`, `CharLit`, `StringLit`, `Quasiquote`, `ThQuote`, `ThTypedQuote`).
    pub(crate) kind: HaskellLexKind,
    /// Additional `TOK_*` flag bits (such as `TOK_HAS_ESCAPE`).
    pub(crate) flags: HaskellLexFlags,
}

/// Construct a valid UTF-8 [`ParseError::Syntax`] span at `start..end`.
#[inline]
pub(crate) fn syntax_err(
    source: HsSourceSlice<'_>,
    start: HsBytePos,
    end: HsBytePos,
) -> ParseError {
    let clamped_start = start.0.min(source.0.len());
    let clamped_end = end.0.max(clamped_start).min(source.0.len());
    let start_bound = HsBytePos(source.0.floor_char_boundary(clamped_start));
    let end_bound = HsBytePos(source.0.ceil_char_boundary(clamped_end));
    match (
        arena::checked_source_offset(start_bound),
        arena::checked_source_offset(end_bound),
    ) {
        (Ok(start_off), Ok(end_off)) => ParseError::Syntax {
            start: u32::from(start_off),
            end: u32::from(end_off),
            message: HS_ERR_SYNTAX,
        },
        _ => ParseError::SourceTooLarge {
            byte_len: source.0.len(),
        },
    }
}

/// Check whether an ASCII byte is a Haskell 2010 newline (`\n`, `\r`, or form feed `\f` `0x0c`).
#[inline]
pub(crate) const fn is_newline_byte(byte: HsAsciiByte) -> HaskellFlag {
    if matches!(byte.0, b'\n' | b'\r' | 0x0c_u8) {
        HaskellFlag::Yes
    } else {
        HaskellFlag::No
    }
}

/// Advance 1-based visual column across one byte (tabs expand to multiples of 8, newlines reset to 1).
#[inline]
pub(crate) const fn advance_col_byte(col: VisualCol, byte: HsAsciiByte) -> VisualCol {
    if matches!(byte.0, b'\n' | b'\r' | 0x0c_u8) {
        VisualCol::FIRST
    } else if byte.0 == b'\t' {
        let zero_based = col.0.saturating_sub(1_u32);
        let next_tab = (zero_based / 8_u32)
            .saturating_add(1_u32)
            .saturating_mul(8_u32);
        VisualCol(next_tab.saturating_add(1_u32))
    } else {
        col.add_one()
    }
}

/// Scan an integer or floating-point literal starting at ASCII digit `bytes[start]`.
pub(crate) fn scan_number(
    bytes: HsSourceBytes<'_>,
    start: HsBytePos,
    col: VisualCol,
) -> Result<HsLitScan, ParseError> {
    if bytes.0.get(start.0) == Some(&b'0')
        && let Some(&prefix) = bytes.0.get(start.add_one().0)
        && matches!(prefix, b'x' | b'X' | b'o' | b'O' | b'b' | b'B')
    {
        return scan_prefixed_number(bytes, start, col, HsAsciiByte(prefix));
    }
    scan_decimal_number(bytes, start, col)
}

/// Scan a `0x`, `0o`, or `0b` prefixed integer or hex-float literal.
fn scan_prefixed_number(
    bytes: HsSourceBytes<'_>,
    start: HsBytePos,
    col: VisualCol,
    prefix: HsAsciiByte,
) -> Result<HsLitScan, ParseError> {
    let mut pos = start.add_two();
    let mut kind = HaskellLexKind::IntLit;
    if matches!(prefix.0, b'x' | b'X') {
        while let Some(&byte) = bytes.0.get(pos.0) {
            if byte.is_ascii_hexdigit() || byte == b'_' {
                pos = pos.add_one();
            } else {
                break;
            }
        }
        if bytes.0.get(pos.0) == Some(&b'.')
            && bytes
                .0
                .get(pos.add_one().0)
                .is_some_and(u8::is_ascii_hexdigit)
        {
            kind = HaskellLexKind::FloatLit;
            pos = pos.add_one();
            while let Some(&byte) = bytes.0.get(pos.0) {
                if byte.is_ascii_hexdigit() || byte == b'_' {
                    pos = pos.add_one();
                } else {
                    break;
                }
            }
        }
        if bytes
            .0
            .get(pos.0)
            .is_some_and(|&byte| matches!(byte, b'p' | b'P'))
        {
            kind = HaskellLexKind::FloatLit;
            pos = scan_exponent(bytes, pos);
        }
    } else if matches!(prefix.0, b'o' | b'O') {
        while let Some(&byte) = bytes.0.get(pos.0) {
            if matches!(byte, b'0'..=b'7' | b'_') {
                pos = pos.add_one();
            } else {
                break;
            }
        }
    } else {
        while let Some(&byte) = bytes.0.get(pos.0) {
            if matches!(byte, b'0' | b'1' | b'_') {
                pos = pos.add_one();
            } else {
                break;
            }
        }
    }
    pos = scan_magic_hash_suffix(bytes, pos);
    let width = arena::checked_col_width(pos.sub(start))?;
    Ok(HsLitScan {
        end: pos,
        col: col.add(VisualCol(width.0)),
        kind,
        flags: HaskellLexFlags::EMPTY,
    })
}

/// Scan a decimal integer or floating-point literal (never eating `..` in `1..10`).
fn scan_decimal_number(
    bytes: HsSourceBytes<'_>,
    start: HsBytePos,
    col: VisualCol,
) -> Result<HsLitScan, ParseError> {
    let mut pos = start;
    let mut kind = HaskellLexKind::IntLit;
    while let Some(&byte) = bytes.0.get(pos.0) {
        if byte.is_ascii_digit() || byte == b'_' {
            pos = pos.add_one();
        } else {
            break;
        }
    }
    if bytes.0.get(pos.0) == Some(&b'.')
        && bytes.0.get(pos.add_one().0).is_some_and(u8::is_ascii_digit)
    {
        kind = HaskellLexKind::FloatLit;
        pos = pos.add_one();
        while let Some(&byte) = bytes.0.get(pos.0) {
            if byte.is_ascii_digit() || byte == b'_' {
                pos = pos.add_one();
            } else {
                break;
            }
        }
    }
    if bytes
        .0
        .get(pos.0)
        .is_some_and(|&byte| matches!(byte, b'e' | b'E'))
        && has_exponent_digits(bytes, pos) == HaskellFlag::Yes
    {
        kind = HaskellLexKind::FloatLit;
        pos = scan_exponent(bytes, pos);
    }
    pos = scan_magic_hash_suffix(bytes, pos);
    let width = arena::checked_col_width(pos.sub(start))?;
    Ok(HsLitScan {
        end: pos,
        col: col.add(VisualCol(width.0)),
        kind,
        flags: HaskellLexFlags::EMPTY,
    })
}

/// Check whether `e`/`E` at `pos` is followed by optional `+/-` and at least one digit.
fn has_exponent_digits(bytes: HsSourceBytes<'_>, pos: HsBytePos) -> HaskellFlag {
    let mut cur = pos.add_one();
    if bytes
        .0
        .get(cur.0)
        .is_some_and(|&sign| matches!(sign, b'+' | b'-'))
    {
        cur = cur.add_one();
    }
    if bytes.0.get(cur.0).is_some_and(u8::is_ascii_digit) {
        HaskellFlag::Yes
    } else {
        HaskellFlag::No
    }
}

/// Consume `[eEpP][+-]?[0-9_]+`.
fn scan_exponent(bytes: HsSourceBytes<'_>, pos: HsBytePos) -> HsBytePos {
    let mut cur = pos.add_one();
    if bytes
        .0
        .get(cur.0)
        .is_some_and(|&sign| matches!(sign, b'+' | b'-'))
    {
        cur = cur.add_one();
    }
    while let Some(&byte) = bytes.0.get(cur.0) {
        if byte.is_ascii_digit() || byte == b'_' {
            cur = cur.add_one();
        } else {
            break;
        }
    }
    cur
}

/// Consume optional GHC `MagicHash` `#` or `##` suffix on unboxed literals (`1#`, `1##`, `1.0#`).
#[inline]
fn scan_magic_hash_suffix(bytes: HsSourceBytes<'_>, mut pos: HsBytePos) -> HsBytePos {
    if bytes.0.get(pos.0) == Some(&b'#') {
        pos = pos.add_one();
        if bytes.0.get(pos.0) == Some(&b'#') {
            pos = pos.add_one();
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
        end: HsBytePos,
        /// Visual column after `''`.
        col: VisualCol,
    },
    /// Single `'` `DataKinds` promotion or TH name quote.
    SingleTick {
        /// Exclusive end offset.
        end: HsBytePos,
        /// Visual column after `'`.
        col: VisualCol,
    },
}

/// Disambiguate `'` at `start` between `CharLit`, `DoubleTick` (`''`), and `SingleTick` (`'`).
pub(crate) fn scan_tick_or_char(
    source: HsSourceSlice<'_>,
    start: HsBytePos,
    col: VisualCol,
) -> HsTickScan {
    let bytes = HsSourceBytes(source.0.as_bytes());
    let after_open = start.add_one();
    let Some(&first) = bytes.0.get(after_open.0) else {
        return HsTickScan::SingleTick {
            end: after_open,
            col: col.add_one(),
        };
    };
    if first == b'\'' {
        return HsTickScan::DoubleTick {
            end: after_open.add_one(),
            col: col.add_two(),
        };
    }
    if is_newline_byte(HsAsciiByte(first)) == HaskellFlag::Yes {
        return HsTickScan::SingleTick {
            end: after_open,
            col: col.add_one(),
        };
    }
    if first == b'\\' {
        return scan_escaped_char(bytes, after_open, col);
    }

    if let Some(rest) = source.0.get(after_open.0..)
        && let Some(ch) = rest.chars().next()
    {
        let next_pos = after_open.add(HsBytePos(ch.len_utf8()));
        if bytes.0.get(next_pos.0) == Some(&b'\'') {
            let mut end = next_pos.add_one();
            let mut end_col = col.add_three();
            if bytes.0.get(end.0) == Some(&b'#') {
                end = end.add_one();
                end_col = end_col.add_one();
            }
            return HsTickScan::Char(HsLitScan {
                end,
                col: end_col,
                kind: HaskellLexKind::CharLit,
                flags: HaskellLexFlags::EMPTY,
            });
        }
    }

    HsTickScan::SingleTick {
        end: after_open,
        col: col.add_one(),
    }
}

/// Scan an escaped Haskell character literal `'\...'`.
fn scan_escaped_char(
    bytes: HsSourceBytes<'_>,
    after_open: HsBytePos,
    col: VisualCol,
) -> HsTickScan {
    let mut cur = after_open.add_one();
    let mut cur_col = col.add_two();
    let Some(&esc) = bytes.0.get(cur.0) else {
        return HsTickScan::SingleTick {
            end: after_open,
            col: col.add_one(),
        };
    };
    if is_newline_byte(HsAsciiByte(esc)) == HaskellFlag::Yes {
        return HsTickScan::SingleTick {
            end: after_open,
            col: col.add_one(),
        };
    }
    cur = cur.add_one();
    cur_col = cur_col.add_one();
    if esc == b'^'
        && bytes
            .0
            .get(cur.0)
            .is_some_and(|&nb| is_newline_byte(HsAsciiByte(nb)) == HaskellFlag::No)
    {
        cur = cur.add_one();
        cur_col = cur_col.add_one();
    } else {
        while let Some(&nb) = bytes.0.get(cur.0) {
            if nb == b'\'' || is_newline_byte(HsAsciiByte(nb)) == HaskellFlag::Yes {
                break;
            }
            if nb.is_ascii_alphanumeric() {
                cur = cur.add_one();
                cur_col = cur_col.add_one();
            } else {
                break;
            }
        }
    }
    if bytes.0.get(cur.0) == Some(&b'\'') {
        let mut end = cur.add_one();
        let mut end_col = cur_col.add_one();
        if bytes.0.get(end.0) == Some(&b'#') {
            end = end.add_one();
            end_col = end_col.add_one();
        }
        return HsTickScan::Char(HsLitScan {
            end,
            col: end_col,
            kind: HaskellLexKind::CharLit,
            flags: HaskellLexFlags(TOK_HAS_ESCAPE),
        });
    }
    HsTickScan::SingleTick {
        end: after_open,
        col: col.add_one(),
    }
}

/// Scan a Haskell double-quoted string literal (including string gaps `\  \n  \` and GHC `"""..."""`).
pub(crate) fn scan_string(
    source: HsSourceSlice<'_>,
    start: HsBytePos,
    col: VisualCol,
) -> Result<HsLitScan, ParseError> {
    let bytes = source.0.as_bytes();
    if bytes.get(start.0..start.add_three().0) == Some(HS_B_TRIPLE_QUOTE) {
        return scan_multiline_string(source, start, col);
    }
    scan_singleline_string(source, start, col)
}

/// Scan GHC 9.10 multiline string literal `""" ... """`.
fn scan_multiline_string(
    source: HsSourceSlice<'_>,
    start: HsBytePos,
    col: VisualCol,
) -> Result<HsLitScan, ParseError> {
    let bytes = source.0.as_bytes();
    let mut pos = start.add_three();
    let mut cur_col = col.add_three();
    let mut flags = 0_u8;
    while let Some(&byte) = bytes.get(pos.0) {
        if bytes.get(pos.0..pos.add_three().0) == Some(HS_B_TRIPLE_QUOTE) {
            pos = pos.add_three();
            cur_col = cur_col.add_three();
            if bytes.get(pos.0) == Some(&b'#') {
                pos = pos.add_one();
                cur_col = cur_col.add_one();
            }
            return Ok(HsLitScan {
                end: pos,
                col: cur_col,
                kind: HaskellLexKind::StringLit,
                flags: HaskellLexFlags(flags),
            });
        }
        if byte == b'\\' {
            flags |= TOK_HAS_ESCAPE;
            pos = pos.add_one();
            cur_col = cur_col.add_one();
            if let Some(&esc) = bytes.get(pos.0) {
                pos = pos.add_one();
                cur_col = advance_col_byte(cur_col, HsAsciiByte(esc));
            }
            continue;
        }
        if byte == b'\r' && bytes.get(pos.add_one().0) == Some(&b'\n') {
            pos = pos.add_two();
            cur_col = VisualCol::FIRST;
            continue;
        }
        if byte < 0x80_u8 {
            pos = pos.add_one();
            cur_col = advance_col_byte(cur_col, HsAsciiByte(byte));
        } else if let Some(ch) = source.0.get(pos.0..).and_then(|rest| rest.chars().next()) {
            pos = pos.add(HsBytePos(ch.len_utf8()));
            cur_col = cur_col.add_one();
        } else {
            break;
        }
    }
    Err(syntax_err(source, start, HsBytePos(bytes.len())))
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
fn scan_singleline_string(
    source: HsSourceSlice<'_>,
    start: HsBytePos,
    col: VisualCol,
) -> Result<HsLitScan, ParseError> {
    let bytes = source.0.as_bytes();
    let mut pos = start.add_one();
    let mut cur_col = col.add_one();
    let mut flags = 0_u8;
    let mut mode = HsStringScanMode::Body;
    while let Some(&byte) = bytes.get(pos.0) {
        if mode == HsStringScanMode::Gap {
            if byte == b'\r' && bytes.get(pos.add_one().0) == Some(&b'\n') {
                pos = pos.add_two();
                cur_col = VisualCol::FIRST;
                continue;
            }
            if matches!(byte, b' ' | b'\t' | b'\n' | b'\r' | 0x0b_u8 | 0x0c_u8) {
                pos = pos.add_one();
                cur_col = advance_col_byte(cur_col, HsAsciiByte(byte));
                continue;
            }
            if byte != b'\\' {
                return Err(syntax_err(source, start, pos));
            }
            pos = pos.add_one();
            cur_col = cur_col.add_one();
            mode = HsStringScanMode::Body;
            continue;
        }
        if byte == b'"' {
            pos = pos.add_one();
            cur_col = cur_col.add_one();
            if bytes.get(pos.0) == Some(&b'#') {
                pos = pos.add_one();
                cur_col = cur_col.add_one();
            }
            return Ok(HsLitScan {
                end: pos,
                col: cur_col,
                kind: HaskellLexKind::StringLit,
                flags: HaskellLexFlags(flags),
            });
        }
        if is_newline_byte(HsAsciiByte(byte)) == HaskellFlag::Yes {
            return Err(syntax_err(source, start, pos));
        }
        if byte == b'\\' {
            flags |= TOK_HAS_ESCAPE;
            pos = pos.add_one();
            cur_col = cur_col.add_one();
            let Some(&next) = bytes.get(pos.0) else {
                return Err(syntax_err(source, start, pos));
            };
            if matches!(next, b' ' | b'\t' | b'\n' | b'\r' | 0x0b_u8 | 0x0c_u8) {
                mode = HsStringScanMode::Gap;
            } else if next < 0x80_u8 {
                pos = pos.add_one();
                cur_col = advance_col_byte(cur_col, HsAsciiByte(next));
            } else if let Some(ch) = source.0.get(pos.0..).and_then(|rest| rest.chars().next()) {
                pos = pos.add(HsBytePos(ch.len_utf8()));
                cur_col = cur_col.add_one();
            } else {
                return Err(syntax_err(source, start, pos));
            }
            continue;
        }
        if byte < 0x80_u8 {
            pos = pos.add_one();
            cur_col = advance_col_byte(cur_col, HsAsciiByte(byte));
        } else if let Some(ch) = source.0.get(pos.0..).and_then(|rest| rest.chars().next()) {
            pos = pos.add(HsBytePos(ch.len_utf8()));
            cur_col = cur_col.add_one();
        } else {
            break;
        }
    }
    Err(syntax_err(source, start, HsBytePos(bytes.len())))
}
