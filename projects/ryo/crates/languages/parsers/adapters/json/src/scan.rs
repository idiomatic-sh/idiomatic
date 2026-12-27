//! Zero-copy lexical scanner for RFC 8259 and JSONC strings, numbers, keywords, and trivia.

use crate::types::{JsonEscapeState, JsonNodeKind};
use ryo_parser::{ParseError, SourceOffset, SourceSpan, checked_offset};

/// Invalid-nibble sentinel inside [`HEX_NIBBLE_LUT`].
const BAD_HEX: u8 = 0xFF_u8;

/// Lookup table mapping every byte (`0..=255`) to its ASCII hex nibble (`0..=15`) or [`BAD_HEX`].
#[rustfmt::skip]
const HEX_NIBBLE_LUT: [u8; 256] = [
    BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX,
    BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX,
    BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX,
    BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX,
    BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX,
    BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX,
    0_u8,    1_u8,    2_u8,    3_u8,    4_u8,    5_u8,    6_u8,    7_u8,
    8_u8,    9_u8,    BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX,
    BAD_HEX, 10_u8,   11_u8,   12_u8,   13_u8,   14_u8,   15_u8,   BAD_HEX,
    BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX,
    BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX,
    BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX,
    BAD_HEX, 10_u8,   11_u8,   12_u8,   13_u8,   14_u8,   15_u8,   BAD_HEX,
    BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX,
    BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX,
    BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX,
    BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX,
    BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX,
    BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX,
    BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX,
    BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX,
    BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX,
    BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX,
    BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX,
    BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX,
    BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX,
    BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX,
    BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX,
    BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX,
    BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX,
    BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX,
    BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX,
];

/// Current byte inspection result at a [`JsonCursor`] position without bare `Option`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum JsonByte {
    /// Cursor has reached the end of the UTF-8 source buffer.
    Eof,
    /// Next raw UTF-8 byte available at the cursor position.
    Byte(u8),
}

/// Outcome of scanning one JSON string literal token.
#[derive(Clone, Copy, Debug)]
pub(crate) struct JsonScannedString {
    /// Half-open UTF-8 byte span covering opening and closing quotes.
    pub(crate) span: SourceSpan,
    /// Whether any backslash escape sequence was encountered.
    pub(crate) escaped: JsonEscapeState,
}

/// Outcome of scanning one JSON scalar value token.
#[derive(Clone, Copy, Debug)]
pub(crate) struct JsonScannedScalar {
    /// Half-open UTF-8 byte span covering the scalar token.
    pub(crate) span: SourceSpan,
    /// Concrete scalar AST production kind.
    pub(crate) kind: JsonNodeKind,
}

/// Outcome of parsing four ASCII hexadecimal digits.
enum JsonHex4Outcome {
    /// Valid 16-bit UTF-16 code unit.
    Code(u32),
    /// Missing or non-hexadecimal byte.
    Invalid,
}

/// Active scanning state for single-loop JSONC whitespace and comment trivia skipping.
enum JsonTriviaScan {
    /// Outside any comment.
    Normal,
    /// Inside a `// ...` single-line comment.
    LineComment,
    /// Inside a `/* ... */` block comment starting at `start`.
    BlockComment {
        /// Opening byte offset of the `/*` marker.
        start: usize,
    },
}

/// Mutable byte cursor over validated UTF-8 JSON/JSONC source text.
pub(crate) struct JsonCursor<'a> {
    /// Validated UTF-8 source text.
    pub(crate) text: &'a str,
    /// Raw UTF-8 bytes of `text`.
    pub(crate) bytes: &'a [u8],
    /// Current byte index into `bytes`.
    pub(crate) pos: usize,
}

/// Build a checked [`ParseError::Syntax`] covering `[start, end)`.
#[inline]
pub(crate) fn err_span(start: usize, end: usize, message: &'static str) -> ParseError {
    let Ok(start_off) = checked_offset(start) else {
        return ParseError::SourceTooLarge { byte_len: start };
    };
    let Ok(end_off) = checked_offset(end) else {
        return ParseError::SourceTooLarge { byte_len: end };
    };
    ParseError::Syntax {
        start: u32::from(start_off),
        end: u32::from(end_off),
        message,
    }
}

/// Build a single-character UTF-8-aligned [`ParseError::Syntax`] starting at `start` in `text`.
pub(crate) fn err_char_span(text: &str, start: usize, message: &'static str) -> ParseError {
    let end = match text.get(start..) {
        Some(tail) => match tail.chars().next() {
            Some(ch) => start.saturating_add(ch.len_utf8()),
            None => text.len(),
        },
        None => text.len(),
    };
    err_span(start, end, message)
}

/// Parse 4 ASCII hex digits starting at `pos` without loops using [`HEX_NIBBLE_LUT`].
#[inline]
fn parse_hex4(bytes: &[u8], pos: usize) -> JsonHex4Outcome {
    let Some(&[b0, b1, b2, b3]) = bytes.get(pos..pos.saturating_add(4_usize)) else {
        return JsonHex4Outcome::Invalid;
    };
    let Some(&n0) = HEX_NIBBLE_LUT.get(usize::from(b0)) else {
        return JsonHex4Outcome::Invalid;
    };
    let Some(&n1) = HEX_NIBBLE_LUT.get(usize::from(b1)) else {
        return JsonHex4Outcome::Invalid;
    };
    let Some(&n2) = HEX_NIBBLE_LUT.get(usize::from(b2)) else {
        return JsonHex4Outcome::Invalid;
    };
    let Some(&n3) = HEX_NIBBLE_LUT.get(usize::from(b3)) else {
        return JsonHex4Outcome::Invalid;
    };
    if (n0 | n1 | n2 | n3) == BAD_HEX {
        return JsonHex4Outcome::Invalid;
    }
    let code = (u32::from(n0) << 12_u32)
        | (u32::from(n1) << 8_u32)
        | (u32::from(n2) << 4_u32)
        | u32::from(n3);
    JsonHex4Outcome::Code(code)
}

/// Validate one backslash escape sequence starting at `esc_pos` (`bytes[esc_pos] == b'\\'`).
fn validate_escape(text: &str, bytes: &[u8], esc_pos: usize) -> Result<usize, ParseError> {
    let Some(&kind) = bytes.get(esc_pos.saturating_add(1_usize)) else {
        return Err(err_span(
            esc_pos,
            bytes.len(),
            "unterminated escape sequence",
        ));
    };
    match kind {
        b'"' | b'\\' | b'/' | b'b' | b'f' | b'n' | b'r' | b't' => {
            Ok(esc_pos.saturating_add(2_usize))
        }
        b'u' => {
            let hex_pos = esc_pos.saturating_add(2_usize);
            let JsonHex4Outcome::Code(code) = parse_hex4(bytes, hex_pos) else {
                return Err(err_char_span(text, esc_pos, "invalid unicode escape"));
            };
            let after_first = hex_pos.saturating_add(4_usize);
            if (0xD800_u32..=0xDBFF_u32).contains(&code) {
                if bytes.get(after_first) != Some(&b'\\')
                    || bytes.get(after_first.saturating_add(1_usize)) != Some(&b'u')
                {
                    return Err(err_span(
                        esc_pos,
                        after_first,
                        "unpaired high unicode surrogate",
                    ));
                }
                let low_hex = after_first.saturating_add(2_usize);
                let JsonHex4Outcome::Code(low) = parse_hex4(bytes, low_hex) else {
                    return Err(err_span(
                        esc_pos,
                        low_hex.min(bytes.len()),
                        "invalid low unicode surrogate",
                    ));
                };
                if !(0xDC00_u32..=0xDFFF_u32).contains(&low) {
                    return Err(err_span(
                        esc_pos,
                        low_hex.saturating_add(4_usize),
                        "invalid low unicode surrogate",
                    ));
                }
                return Ok(low_hex.saturating_add(4_usize));
            }
            if (0xDC00_u32..=0xDFFF_u32).contains(&code) {
                return Err(err_span(
                    esc_pos,
                    after_first,
                    "unpaired low unicode surrogate",
                ));
            }
            Ok(after_first)
        }
        _ => Err(err_char_span(text, esc_pos, "invalid escape sequence")),
    }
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

impl<'a> JsonCursor<'a> {
    /// Construct a fresh cursor positioned at byte offset `0` of `text`.
    #[inline]
    pub(crate) const fn new(text: &'a str) -> Self {
        Self {
            text,
            bytes: text.as_bytes(),
            pos: 0_usize,
        }
    }

    /// Inspect the next byte at `self.pos`.
    #[inline]
    pub(crate) fn peek(&self) -> JsonByte {
        match self.bytes.get(self.pos) {
            Some(&byte) => JsonByte::Byte(byte),
            None => JsonByte::Eof,
        }
    }

    /// Advance past strict RFC 8259 §2 whitespace (`SP`, `HTAB`, `LF`, `CR`).
    #[inline]
    pub(crate) fn skip_strict_whitespace(&mut self) {
        while let Some(&byte) = self.bytes.get(self.pos) {
            if matches!(byte, b' ' | b'\t' | b'\n' | b'\r') {
                self.pos = self.pos.saturating_add(1_usize);
            } else {
                break;
            }
        }
    }

    /// Advance past JSONC whitespace (ASCII + Unicode) and `//` / `/* ... */` comments in one flat loop.
    pub(crate) fn skip_jsonc_trivia(&mut self) -> Result<(), ParseError> {
        let mut mode = JsonTriviaScan::Normal;
        while let Some(&byte) = self.bytes.get(self.pos) {
            match mode {
                JsonTriviaScan::LineComment => {
                    if byte == b'\n' || byte == b'\r' {
                        mode = JsonTriviaScan::Normal;
                    } else {
                        self.pos = self.pos.saturating_add(1_usize);
                    }
                }
                JsonTriviaScan::BlockComment { .. } => {
                    if byte == b'*'
                        && self.bytes.get(self.pos.saturating_add(1_usize)) == Some(&b'/')
                    {
                        self.pos = self.pos.saturating_add(2_usize);
                        mode = JsonTriviaScan::Normal;
                    } else {
                        self.pos = self.pos.saturating_add(1_usize);
                    }
                }
                JsonTriviaScan::Normal => {
                    if byte <= b' ' {
                        if matches!(byte, b' ' | b'\t' | b'\n' | b'\r' | 0x0B_u8 | 0x0C_u8) {
                            self.pos = self.pos.saturating_add(1_usize);
                            continue;
                        }
                        break;
                    }
                    if byte == b'/' {
                        let next = self.bytes.get(self.pos.saturating_add(1_usize)).copied();
                        if next == Some(b'/') {
                            self.pos = self.pos.saturating_add(2_usize);
                            mode = JsonTriviaScan::LineComment;
                            continue;
                        }
                        if next == Some(b'*') {
                            let start = self.pos;
                            self.pos = start.saturating_add(2_usize);
                            mode = JsonTriviaScan::BlockComment { start };
                            continue;
                        }
                        break;
                    }
                    if byte >= 0x80_u8 {
                        if let Some(ch) = self
                            .text
                            .get(self.pos..)
                            .and_then(|tail| tail.chars().next())
                            && ch.is_whitespace()
                        {
                            self.pos = self.pos.saturating_add(ch.len_utf8());
                            continue;
                        }
                        break;
                    }
                    break;
                }
            }
        }
        match mode {
            JsonTriviaScan::Normal | JsonTriviaScan::LineComment => Ok(()),
            JsonTriviaScan::BlockComment { start } => Err(err_span(
                start,
                self.bytes.len(),
                "unterminated block comment",
            )),
        }
    }

    /// Scan and validate one double-quoted JSON string literal at `self.pos`.
    pub(crate) fn scan_string(&mut self) -> Result<JsonScannedString, ParseError> {
        let start = self.pos;
        let mut idx = start.saturating_add(1_usize);
        let mut escaped = JsonEscapeState::Plain;
        while let Some(&byte) = self.bytes.get(idx) {
            if byte == b'"' {
                let end = idx.saturating_add(1_usize);
                self.pos = end;
                let start_off: SourceOffset = checked_offset(start)?;
                let end_off: SourceOffset = checked_offset(end)?;
                return Ok(JsonScannedString {
                    span: SourceSpan::new(start_off, end_off),
                    escaped,
                });
            }
            if byte == b'\\' {
                escaped = JsonEscapeState::Escaped;
                idx = validate_escape(self.text, self.bytes, idx)?;
                continue;
            }
            if byte < b' ' {
                return Err(err_span(
                    idx,
                    idx.saturating_add(1_usize),
                    "unescaped control character in string",
                ));
            }
            idx = idx.saturating_add(1_usize);
        }
        Err(err_span(
            start,
            self.bytes.len(),
            "unterminated string literal",
        ))
    }

    /// Scan and validate one strict RFC 8259 JSON number literal at `self.pos`.
    pub(crate) fn scan_number(&mut self) -> Result<JsonScannedScalar, ParseError> {
        let start = self.pos;
        let mut idx = start;
        if self.bytes.get(idx) == Some(&b'-') {
            idx = idx.saturating_add(1_usize);
        }
        match self.bytes.get(idx) {
            Some(b'0') => {
                idx = idx.saturating_add(1_usize);
                if self.bytes.get(idx).is_some_and(u8::is_ascii_digit) {
                    return Err(err_span(
                        start,
                        idx.saturating_add(1_usize),
                        "leading zero in number literal",
                    ));
                }
            }
            Some(b'1'..=b'9') => {
                idx = skip_digits(self.bytes, idx.saturating_add(1_usize));
            }
            _ => return Err(err_char_span(self.text, start, "invalid number literal")),
        }
        if self.bytes.get(idx) == Some(&b'.') {
            let frac_start = idx.saturating_add(1_usize);
            let frac_end = skip_digits(self.bytes, frac_start);
            if frac_end == frac_start {
                return Err(err_span(
                    start,
                    frac_start.min(self.bytes.len()),
                    "missing fractional digits in number",
                ));
            }
            idx = frac_end;
        }
        if matches!(self.bytes.get(idx), Some(b'e' | b'E')) {
            idx = idx.saturating_add(1_usize);
            if matches!(self.bytes.get(idx), Some(b'+' | b'-')) {
                idx = idx.saturating_add(1_usize);
            }
            let exp_start = idx;
            let exp_end = skip_digits(self.bytes, exp_start);
            if exp_end == exp_start {
                return Err(err_span(
                    start,
                    exp_start.min(self.bytes.len()),
                    "missing exponent digits in number",
                ));
            }
            idx = exp_end;
        }
        self.pos = idx;
        let start_off = checked_offset(start)?;
        let end_off = checked_offset(idx)?;
        Ok(JsonScannedScalar {
            span: SourceSpan::new(start_off, end_off),
            kind: JsonNodeKind::Number,
        })
    }

    /// Scan an exact keyword literal (`true`, `false`, or `null`) at `self.pos`.
    pub(crate) fn scan_keyword(
        &mut self,
        word: &[u8],
        kind: JsonNodeKind,
    ) -> Result<JsonScannedScalar, ParseError> {
        let start = self.pos;
        let end = start.saturating_add(word.len());
        if self.bytes.get(start..end) != Some(word) {
            return Err(err_char_span(self.text, start, "invalid literal token"));
        }
        if let Some(&next) = self.bytes.get(end)
            && (next.is_ascii_alphanumeric() || next == b'$' || next == b'_')
        {
            return Err(err_span(
                start,
                end.saturating_add(1_usize),
                "unexpected trailing identifier character",
            ));
        }
        self.pos = end;
        let start_off = checked_offset(start)?;
        let end_off = checked_offset(end)?;
        Ok(JsonScannedScalar {
            span: SourceSpan::new(start_off, end_off),
            kind,
        })
    }
}
