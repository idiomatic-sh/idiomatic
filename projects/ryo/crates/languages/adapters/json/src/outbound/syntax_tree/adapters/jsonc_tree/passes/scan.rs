//! Zero-copy lexical scanner for RFC 8259 and JSONC strings, numbers, keywords, and trivia.

use super::super::schemas;
use super::super::types::{EscapePresence, FlatKind};
use crate::domain::syntax::types::JsonDialect;
use ryo_language::{ByteSpan, Flag, Offset};

/// Outcome of scanning one JSON string literal token.
#[derive(Clone, Copy)]
pub(super) struct ScannedString {
    /// Inclusive post-BOM start byte offset (at opening `"`).
    pub(super) start: u32,
    /// Exclusive post-BOM end byte offset (after closing `"`).
    pub(super) end: u32,
    /// Whether any backslash escape sequence was encountered.
    pub(super) escaped: EscapePresence,
}

/// Outcome of scanning one JSON scalar value token.
#[derive(Clone, Copy)]
pub(super) struct ScannedScalar {
    /// Inclusive post-BOM start byte offset.
    pub(super) start: u32,
    /// Exclusive post-BOM end byte offset.
    pub(super) end: u32,
    /// Concrete scalar AST production kind.
    pub(super) kind: FlatKind,
    /// Escape classification (`Plain` for non-strings).
    pub(super) escaped: EscapePresence,
}

/// Result of skipping whitespace and JSONC comments.
pub(super) enum TriviaStep {
    /// Advanced to next non-trivia byte or EOF.
    Ready,
    /// Encountered an invalid or disallowed comment token.
    Error(ByteSpan),
}

/// Outcome of parsing four ASCII hexadecimal digits.
enum Hex4Outcome {
    /// Valid 16-bit code unit.
    Code(u32),
    /// Missing or non-hexadecimal byte.
    Invalid,
}

/// Mutable byte cursor over validated UTF-8 JSON/JSONC source text.
pub(super) struct Cursor<'a> {
    /// Validated UTF-8 source text after optional BOM.
    pub(super) text: &'a str,
    /// Raw UTF-8 bytes of `text`.
    pub(super) bytes: &'a [u8],
    /// Current byte index into `bytes`.
    pub(super) pos: usize,
    /// Leading BOM byte length for error span conversion.
    pub(super) bom: Offset,
    /// Active JSON vs JSONC dialect rules.
    pub(super) dialect: JsonDialect,
}

/// Build a diagnostic `ByteSpan` covering `[start, end)` shifted by `bom`.
#[inline]
pub(super) fn err_span(start: usize, end: usize, bom: Offset) -> ByteSpan {
    ByteSpan {
        start: schemas::to_offset(start, bom),
        end: schemas::to_offset(end, bom),
    }
}

/// Build a single-character diagnostic `ByteSpan` starting at `start` in `text`.
pub(super) fn err_char_span(text: &str, start: usize, bom: Offset) -> ByteSpan {
    let end = text
        .get(start..)
        .and_then(|tail| tail.chars().next())
        .map_or(text.len(), |ch| start.saturating_add(ch.len_utf8()));
    err_span(start, end, bom)
}

/// Convert `usize` index into `u32` (guaranteed valid after `open_tree` checks length `<= u32::MAX`).
#[inline]
pub(super) fn to_u32(value: usize) -> u32 {
    u32::try_from(value).unwrap_or(u32::MAX)
}

/// Check whether `byte` is strict RFC 8259 §2 JSON whitespace (`SP`, `HTAB`, `LF`, `CR`).
#[inline]
const fn is_rfc8259_ws(byte: u8) -> Flag {
    if matches!(byte, b' ' | b'\t' | b'\n' | b'\r') {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Check whether `byte` is extra ASCII whitespace accepted in JSONC (`VT`, `FF`).
#[inline]
const fn is_jsonc_extra_ascii_ws(byte: u8) -> Flag {
    if matches!(byte, 0x0B_u8 | 0x0C_u8) {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Active scanning state for single-loop whitespace and comment trivia skipping.
enum TriviaScan {
    /// Outside any comment.
    Normal,
    /// Inside a `// ...` single-line comment starting at `start`.
    LineComment {
        /// Opening byte offset of the `//` marker.
        start: usize,
    },
    /// Inside a `/* ... */` block comment starting at `start`.
    BlockComment {
        /// Opening byte offset of the `/*` marker.
        start: usize,
    },
}

/// Advance past any whitespace and (in JSONC) line or block comments in one flat loop.
pub(super) fn skip_trivia(cursor: &mut Cursor<'_>) -> TriviaStep {
    let mut mode = TriviaScan::Normal;
    while let Some(&byte) = cursor.bytes.get(cursor.pos) {
        match mode {
            TriviaScan::LineComment { start } => {
                if byte == b'\n' || byte == b'\r' {
                    if cursor.dialect == JsonDialect::Strict {
                        return TriviaStep::Error(err_span(start, cursor.pos, cursor.bom));
                    }
                    mode = TriviaScan::Normal;
                } else {
                    cursor.pos = cursor.pos.saturating_add(1_usize);
                }
            }
            TriviaScan::BlockComment { start } => {
                if byte == b'*'
                    && cursor.bytes.get(cursor.pos.saturating_add(1_usize)) == Some(&b'/')
                {
                    let after = cursor.pos.saturating_add(2_usize);
                    if cursor.dialect == JsonDialect::Strict {
                        return TriviaStep::Error(err_span(start, after, cursor.bom));
                    }
                    cursor.pos = after;
                    mode = TriviaScan::Normal;
                } else {
                    cursor.pos = cursor.pos.saturating_add(1_usize);
                }
            }
            TriviaScan::Normal => {
                if byte <= b' ' {
                    if is_rfc8259_ws(byte) == Flag::Raised
                        || (cursor.dialect == JsonDialect::Jsonc
                            && is_jsonc_extra_ascii_ws(byte) == Flag::Raised)
                    {
                        cursor.pos = cursor.pos.saturating_add(1_usize);
                        continue;
                    }
                    break;
                }
                if byte == b'/' {
                    let next = cursor
                        .bytes
                        .get(cursor.pos.saturating_add(1_usize))
                        .copied();
                    if next == Some(b'/') {
                        let start = cursor.pos;
                        cursor.pos = start.saturating_add(2_usize);
                        mode = TriviaScan::LineComment { start };
                        continue;
                    }
                    if next == Some(b'*') {
                        let start = cursor.pos;
                        cursor.pos = start.saturating_add(2_usize);
                        mode = TriviaScan::BlockComment { start };
                        continue;
                    }
                    break;
                }
                if byte >= 0x80_u8 {
                    if cursor.dialect == JsonDialect::Jsonc
                        && let Some(ch) = cursor
                            .text
                            .get(cursor.pos..)
                            .and_then(|tail| tail.chars().next())
                        && ch.is_whitespace()
                    {
                        cursor.pos = cursor.pos.saturating_add(ch.len_utf8());
                        continue;
                    }
                    break;
                }
                break;
            }
        }
    }
    match mode {
        TriviaScan::Normal => TriviaStep::Ready,
        TriviaScan::LineComment { start } => {
            if cursor.dialect == JsonDialect::Strict {
                TriviaStep::Error(err_span(start, cursor.pos, cursor.bom))
            } else {
                TriviaStep::Ready
            }
        }
        TriviaScan::BlockComment { start } => {
            TriviaStep::Error(err_span(start, cursor.bytes.len(), cursor.bom))
        }
    }
}

/// Parse 4 ASCII hex digits starting at `pos`, returning their 16-bit numeric value.
fn parse_hex4(bytes: &[u8], pos: usize) -> Hex4Outcome {
    let Some(slice) = bytes.get(pos..pos.saturating_add(4_usize)) else {
        return Hex4Outcome::Invalid;
    };
    let mut acc = 0_u32;
    for &digit in slice {
        let nibble = match digit {
            b'0'..=b'9' => u32::from(digit - b'0'),
            b'a'..=b'f' => u32::from(digit - b'a').saturating_add(10_u32),
            b'A'..=b'F' => u32::from(digit - b'A').saturating_add(10_u32),
            _ => return Hex4Outcome::Invalid,
        };
        acc = (acc << 4_u32) | nibble;
    }
    Hex4Outcome::Code(acc)
}

/// Validate one backslash escape sequence starting at `esc_pos` (`bytes[esc_pos] == b'\\'`).
fn validate_escape(
    text: &str,
    bytes: &[u8],
    esc_pos: usize,
    bom: Offset,
) -> Result<usize, ByteSpan> {
    let Some(&kind) = bytes.get(esc_pos.saturating_add(1_usize)) else {
        return Err(err_span(esc_pos, bytes.len(), bom));
    };
    match kind {
        b'"' | b'\\' | b'/' | b'b' | b'f' | b'n' | b'r' | b't' => {
            Ok(esc_pos.saturating_add(2_usize))
        }
        b'u' => {
            let hex_pos = esc_pos.saturating_add(2_usize);
            let Hex4Outcome::Code(code) = parse_hex4(bytes, hex_pos) else {
                return Err(err_char_span(text, esc_pos, bom));
            };
            let after_first = hex_pos.saturating_add(4_usize);
            if (0xD800_u32..=0xDBFF_u32).contains(&code) {
                if bytes.get(after_first) != Some(&b'\\')
                    || bytes.get(after_first.saturating_add(1_usize)) != Some(&b'u')
                {
                    return Err(err_span(esc_pos, after_first, bom));
                }
                let low_hex = after_first.saturating_add(2_usize);
                let Hex4Outcome::Code(low) = parse_hex4(bytes, low_hex) else {
                    return Err(err_span(esc_pos, low_hex.min(bytes.len()), bom));
                };
                if !(0xDC00_u32..=0xDFFF_u32).contains(&low) {
                    return Err(err_span(esc_pos, low_hex.saturating_add(4_usize), bom));
                }
                return Ok(low_hex.saturating_add(4_usize));
            }
            if (0xDC00_u32..=0xDFFF_u32).contains(&code) {
                return Err(err_span(esc_pos, after_first, bom));
            }
            Ok(after_first)
        }
        _ => Err(err_char_span(text, esc_pos, bom)),
    }
}

/// Scan and validate one double-quoted JSON string literal at `cursor.pos`.
pub(super) fn scan_string(cursor: &mut Cursor<'_>) -> Result<ScannedString, ByteSpan> {
    let start = cursor.pos;
    let mut idx = start.saturating_add(1_usize);
    let mut escaped = EscapePresence::Plain;
    while let Some(&byte) = cursor.bytes.get(idx) {
        if byte == b'"' {
            let end = idx.saturating_add(1_usize);
            cursor.pos = end;
            return Ok(ScannedString {
                start: to_u32(start),
                end: to_u32(end),
                escaped,
            });
        }
        if byte == b'\\' {
            escaped = EscapePresence::Escaped;
            idx = validate_escape(cursor.text, cursor.bytes, idx, cursor.bom)?;
            continue;
        }
        if byte < b' ' {
            return Err(err_span(idx, idx.saturating_add(1_usize), cursor.bom));
        }
        idx = idx.saturating_add(1_usize);
    }
    Err(err_span(start, cursor.bytes.len(), cursor.bom))
}

/// Advance past consecutive ASCII decimal digits starting at `pos`.
#[inline]
fn skip_digits(bytes: &[u8], mut pos: usize) -> usize {
    while let Some(&byte) = bytes.get(pos) {
        if !byte.is_ascii_digit() {
            break;
        }
        pos = pos.saturating_add(1_usize);
    }
    pos
}

/// Scan and validate one strict RFC 8259 JSON number literal at `cursor.pos`.
pub(super) fn scan_number(cursor: &mut Cursor<'_>) -> Result<ScannedScalar, ByteSpan> {
    let start = cursor.pos;
    let mut idx = start;
    if cursor.bytes.get(idx) == Some(&b'-') {
        idx = idx.saturating_add(1_usize);
    }
    match cursor.bytes.get(idx) {
        Some(b'0') => {
            idx = idx.saturating_add(1_usize);
            if cursor.bytes.get(idx).is_some_and(u8::is_ascii_digit) {
                return Err(err_span(start, idx.saturating_add(1_usize), cursor.bom));
            }
        }
        Some(b'1'..=b'9') => {
            idx = skip_digits(cursor.bytes, idx.saturating_add(1_usize));
        }
        _ => return Err(err_char_span(cursor.text, start, cursor.bom)),
    }
    if cursor.bytes.get(idx) == Some(&b'.') {
        let frac_start = idx.saturating_add(1_usize);
        let frac_end = skip_digits(cursor.bytes, frac_start);
        if frac_end == frac_start {
            return Err(err_span(
                start,
                frac_start.min(cursor.bytes.len()),
                cursor.bom,
            ));
        }
        idx = frac_end;
    }
    if matches!(cursor.bytes.get(idx), Some(b'e' | b'E')) {
        idx = idx.saturating_add(1_usize);
        if matches!(cursor.bytes.get(idx), Some(b'+' | b'-')) {
            idx = idx.saturating_add(1_usize);
        }
        let exp_start = idx;
        let exp_end = skip_digits(cursor.bytes, exp_start);
        if exp_end == exp_start {
            return Err(err_span(
                start,
                exp_start.min(cursor.bytes.len()),
                cursor.bom,
            ));
        }
        idx = exp_end;
    }
    cursor.pos = idx;
    Ok(ScannedScalar {
        start: to_u32(start),
        end: to_u32(idx),
        kind: FlatKind::Number,
        escaped: EscapePresence::Plain,
    })
}

/// Scan an exact keyword literal (`true`, `false`, or `null`) at `cursor.pos`.
pub(super) fn scan_keyword(
    cursor: &mut Cursor<'_>,
    word: &[u8],
    kind: FlatKind,
) -> Result<ScannedScalar, ByteSpan> {
    let start = cursor.pos;
    let end = start.saturating_add(word.len());
    if cursor.bytes.get(start..end) != Some(word) {
        return Err(err_char_span(cursor.text, start, cursor.bom));
    }
    if let Some(&next) = cursor.bytes.get(end)
        && (next.is_ascii_alphanumeric() || next == b'$' || next == b'_')
    {
        return Err(err_span(start, end.saturating_add(1_usize), cursor.bom));
    }
    cursor.pos = end;
    Ok(ScannedScalar {
        start: to_u32(start),
        end: to_u32(end),
        kind,
        escaped: EscapePresence::Plain,
    })
}
