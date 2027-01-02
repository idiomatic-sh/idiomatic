//! Zero-copy lexical scanner for RFC 8259 and JSONC strings, numbers, keywords, and trivia.

use crate::constants::{
    BAD_HEX, ERR_INVALID_ESCAPE, ERR_INVALID_LITERAL, ERR_INVALID_LOW_SURROGATE,
    ERR_INVALID_NUMBER, ERR_INVALID_UNICODE_ESCAPE, ERR_LEADING_ZERO, ERR_MISSING_EXP_DIGITS,
    ERR_MISSING_FRAC_DIGITS, ERR_TRAILING_IDENT_CHAR, ERR_UNESCAPED_CONTROL_CHAR,
    ERR_UNPAIRED_HIGH_SURROGATE, ERR_UNPAIRED_LOW_SURROGATE, ERR_UNTERMINATED_BLOCK_COMMENT,
    ERR_UNTERMINATED_ESCAPE, ERR_UNTERMINATED_STRING, HEX_NIBBLE_LUT,
};
use crate::types::{
    ErrorMessage, EscapeState, JsonBytePos, JsonBytes, JsonHexCodeUnit, JsonKeyword, JsonRawByte,
    JsonSource, NodeKind,
};
use ryo_parser::tree::errors::ParseError;
use ryo_parser::tree::schema::SourceOffset;
use ryo_parser::tree::types::SourceSpan;

/// Current byte inspection result at a [`JsonCursor`] position without bare `Option`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum JsonByte {
    /// Cursor has reached the end of the UTF-8 source buffer.
    Eof,
    /// Next raw UTF-8 byte available at the cursor position.
    Byte(JsonRawByte),
}

/// Outcome of scanning one JSON string literal token.
#[derive(Clone, Copy, Debug)]
pub(crate) struct JsonScannedString {
    /// Half-open UTF-8 byte span covering opening and closing quotes.
    pub(crate) span: SourceSpan,
    /// Whether any backslash escape sequence was encountered.
    pub(crate) escaped: EscapeState,
}

/// Outcome of scanning one JSON scalar value token.
#[derive(Clone, Copy, Debug)]
pub(crate) struct JsonScannedScalar {
    /// Half-open UTF-8 byte span covering the scalar token.
    pub(crate) span: SourceSpan,
    /// Concrete scalar AST production kind.
    pub(crate) kind: NodeKind,
}

/// Outcome of parsing four ASCII hexadecimal digits.
enum JsonHex4Outcome {
    /// Valid 16-bit UTF-16 code unit.
    Code(JsonHexCodeUnit),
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
        start: JsonBytePos,
    },
}

/// Mutable byte cursor over validated UTF-8 JSON/JSONC source text.
pub(crate) struct JsonCursor<'a> {
    /// Validated UTF-8 source text.
    pub(crate) text: JsonSource<'a>,
    /// Raw UTF-8 bytes of `text`.
    pub(crate) bytes: JsonBytes<'a>,
    /// Current byte index into `bytes`.
    pub(crate) pos: JsonBytePos,
}

/// Build a checked [`ParseError::Syntax`] covering `[start, end)`.
#[inline]
pub(crate) fn err_span(start: JsonBytePos, end: JsonBytePos, message: ErrorMessage) -> ParseError {
    let Ok(start_off) = SourceOffset::try_from(start.0) else {
        return ParseError::SourceTooLarge { byte_len: start.0 };
    };
    let Ok(end_off) = SourceOffset::try_from(end.0) else {
        return ParseError::SourceTooLarge { byte_len: end.0 };
    };
    ParseError::Syntax {
        start: u32::from(start_off),
        end: u32::from(end_off),
        message: message.0,
    }
}

/// Build a single-character UTF-8-aligned [`ParseError::Syntax`] starting at `start` in `text`.
pub(crate) fn err_char_span(
    text: JsonSource<'_>,
    start: JsonBytePos,
    message: ErrorMessage,
) -> ParseError {
    let end = match text.0.get(start.0..) {
        Some(tail) => match tail.chars().next() {
            Some(ch) => start.0.saturating_add(ch.len_utf8()),
            None => text.0.len(),
        },
        None => text.0.len(),
    };
    err_span(start, JsonBytePos(end), message)
}

/// Parse 4 ASCII hex digits starting at `pos` without loops using [`HEX_NIBBLE_LUT`].
#[inline]
fn parse_hex4(bytes: JsonBytes<'_>, pos: JsonBytePos) -> JsonHex4Outcome {
    let Some(&[b0, b1, b2, b3]) = bytes.0.get(pos.0..pos.0.saturating_add(4_usize)) else {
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
    JsonHex4Outcome::Code(JsonHexCodeUnit(code))
}

/// Validate one backslash escape sequence starting at `esc_pos` (`bytes[esc_pos] == b'\\'`).
fn validate_escape(
    text: JsonSource<'_>,
    bytes: JsonBytes<'_>,
    esc_pos: JsonBytePos,
) -> Result<JsonBytePos, ParseError> {
    let Some(&kind) = bytes.0.get(esc_pos.0.saturating_add(1_usize)) else {
        return Err(err_span(
            esc_pos,
            JsonBytePos(bytes.0.len()),
            ErrorMessage(ERR_UNTERMINATED_ESCAPE),
        ));
    };
    match kind {
        b'"' | b'\\' | b'/' | b'b' | b'f' | b'n' | b'r' | b't' => {
            Ok(JsonBytePos(esc_pos.0.saturating_add(2_usize)))
        }
        b'u' => {
            let hex_pos = JsonBytePos(esc_pos.0.saturating_add(2_usize));
            let JsonHex4Outcome::Code(code) = parse_hex4(bytes, hex_pos) else {
                return Err(err_char_span(
                    text,
                    esc_pos,
                    ErrorMessage(ERR_INVALID_UNICODE_ESCAPE),
                ));
            };
            let after_first = JsonBytePos(hex_pos.0.saturating_add(4_usize));
            if (0xD800_u32..=0xDBFF_u32).contains(&code.0) {
                if bytes.0.get(after_first.0) != Some(&b'\\')
                    || bytes.0.get(after_first.0.saturating_add(1_usize)) != Some(&b'u')
                {
                    return Err(err_span(
                        esc_pos,
                        after_first,
                        ErrorMessage(ERR_UNPAIRED_HIGH_SURROGATE),
                    ));
                }
                let low_hex = JsonBytePos(after_first.0.saturating_add(2_usize));
                let JsonHex4Outcome::Code(low) = parse_hex4(bytes, low_hex) else {
                    return Err(err_span(
                        esc_pos,
                        JsonBytePos(low_hex.0.min(bytes.0.len())),
                        ErrorMessage(ERR_INVALID_LOW_SURROGATE),
                    ));
                };
                if !(0xDC00_u32..=0xDFFF_u32).contains(&low.0) {
                    return Err(err_span(
                        esc_pos,
                        JsonBytePos(low_hex.0.saturating_add(4_usize)),
                        ErrorMessage(ERR_INVALID_LOW_SURROGATE),
                    ));
                }
                return Ok(JsonBytePos(low_hex.0.saturating_add(4_usize)));
            }
            if (0xDC00_u32..=0xDFFF_u32).contains(&code.0) {
                return Err(err_span(
                    esc_pos,
                    after_first,
                    ErrorMessage(ERR_UNPAIRED_LOW_SURROGATE),
                ));
            }
            Ok(after_first)
        }
        _ => Err(err_char_span(
            text,
            esc_pos,
            ErrorMessage(ERR_INVALID_ESCAPE),
        )),
    }
}

/// Advance past consecutive ASCII decimal digits starting at `pos`.
#[inline]
fn skip_digits(bytes: JsonBytes<'_>, pos: JsonBytePos) -> JsonBytePos {
    let mut idx = pos.0;
    while let Some(&byte) = bytes.0.get(idx) {
        if !byte.is_ascii_digit() {
            break;
        }
        idx = idx.saturating_add(1_usize);
    }
    JsonBytePos(idx)
}

impl<'a> JsonCursor<'a> {
    /// Construct a fresh cursor positioned at byte offset `0` of `text`.
    #[inline]
    pub(crate) const fn new(text: JsonSource<'a>) -> Self {
        Self {
            text,
            bytes: JsonBytes(text.0.as_bytes()),
            pos: JsonBytePos(0_usize),
        }
    }

    /// Inspect the next byte at `self.pos`.
    #[inline]
    pub(crate) fn peek(&self) -> JsonByte {
        match self.bytes.0.get(self.pos.0) {
            Some(&byte) => JsonByte::Byte(JsonRawByte(byte)),
            None => JsonByte::Eof,
        }
    }

    /// Advance past strict RFC 8259 §2 whitespace (`SP`, `HTAB`, `LF`, `CR`).
    #[inline]
    pub(crate) fn skip_strict_whitespace(&mut self) {
        while let Some(&byte) = self.bytes.0.get(self.pos.0) {
            if matches!(byte, b' ' | b'\t' | b'\n' | b'\r') {
                self.pos = JsonBytePos(self.pos.0.saturating_add(1_usize));
            } else {
                break;
            }
        }
    }

    /// Advance past JSONC whitespace (ASCII + Unicode) and `//` / `/* ... */` comments in one flat loop.
    pub(crate) fn skip_jsonc_trivia(&mut self) -> Result<(), ParseError> {
        let mut mode = JsonTriviaScan::Normal;
        while let Some(&byte) = self.bytes.0.get(self.pos.0) {
            match mode {
                JsonTriviaScan::LineComment => {
                    if byte == b'\n' || byte == b'\r' {
                        mode = JsonTriviaScan::Normal;
                    } else {
                        self.pos = JsonBytePos(self.pos.0.saturating_add(1_usize));
                    }
                }
                JsonTriviaScan::BlockComment { .. } => {
                    if byte == b'*'
                        && self.bytes.0.get(self.pos.0.saturating_add(1_usize)) == Some(&b'/')
                    {
                        self.pos = JsonBytePos(self.pos.0.saturating_add(2_usize));
                        mode = JsonTriviaScan::Normal;
                    } else {
                        self.pos = JsonBytePos(self.pos.0.saturating_add(1_usize));
                    }
                }
                JsonTriviaScan::Normal => {
                    if byte <= b' ' {
                        if matches!(byte, b' ' | b'\t' | b'\n' | b'\r' | 0x0B_u8 | 0x0C_u8) {
                            self.pos = JsonBytePos(self.pos.0.saturating_add(1_usize));
                            continue;
                        }
                        break;
                    }
                    if byte == b'/' {
                        let next = self
                            .bytes
                            .0
                            .get(self.pos.0.saturating_add(1_usize))
                            .copied();
                        if next == Some(b'/') {
                            self.pos = JsonBytePos(self.pos.0.saturating_add(2_usize));
                            mode = JsonTriviaScan::LineComment;
                            continue;
                        }
                        if next == Some(b'*') {
                            let start = self.pos;
                            self.pos = JsonBytePos(start.0.saturating_add(2_usize));
                            mode = JsonTriviaScan::BlockComment { start };
                            continue;
                        }
                        break;
                    }
                    if byte >= 0x80_u8 {
                        if let Some(ch) = self
                            .text
                            .0
                            .get(self.pos.0..)
                            .and_then(|tail| tail.chars().next())
                            && ch.is_whitespace()
                        {
                            self.pos = JsonBytePos(self.pos.0.saturating_add(ch.len_utf8()));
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
                JsonBytePos(self.bytes.0.len()),
                ErrorMessage(ERR_UNTERMINATED_BLOCK_COMMENT),
            )),
        }
    }

    /// Scan and validate one double-quoted JSON string literal at `self.pos`.
    pub(crate) fn scan_string(&mut self) -> Result<JsonScannedString, ParseError> {
        let start = self.pos;
        let mut idx = JsonBytePos(start.0.saturating_add(1_usize));
        let mut escaped = EscapeState::Plain;
        while let Some(&byte) = self.bytes.0.get(idx.0) {
            if byte == b'"' {
                let end = JsonBytePos(idx.0.saturating_add(1_usize));
                self.pos = end;
                let start_off: SourceOffset = SourceOffset::try_from(start.0)?;
                let end_off: SourceOffset = SourceOffset::try_from(end.0)?;
                return Ok(JsonScannedString {
                    span: SourceSpan { start: start_off, end: end_off },
                    escaped,
                });
            }
            if byte == b'\\' {
                escaped = EscapeState::Escaped;
                idx = validate_escape(self.text, self.bytes, idx)?;
                continue;
            }
            if byte < b' ' {
                return Err(err_span(
                    idx,
                    JsonBytePos(idx.0.saturating_add(1_usize)),
                    ErrorMessage(ERR_UNESCAPED_CONTROL_CHAR),
                ));
            }
            idx = JsonBytePos(idx.0.saturating_add(1_usize));
        }
        Err(err_span(
            start,
            JsonBytePos(self.bytes.0.len()),
            ErrorMessage(ERR_UNTERMINATED_STRING),
        ))
    }

    /// Scan and validate one strict RFC 8259 JSON number literal at `self.pos`.
    pub(crate) fn scan_number(&mut self) -> Result<JsonScannedScalar, ParseError> {
        let start = self.pos;
        let mut idx = start;
        if self.bytes.0.get(idx.0) == Some(&b'-') {
            idx = JsonBytePos(idx.0.saturating_add(1_usize));
        }
        match self.bytes.0.get(idx.0) {
            Some(b'0') => {
                idx = JsonBytePos(idx.0.saturating_add(1_usize));
                if self.bytes.0.get(idx.0).is_some_and(u8::is_ascii_digit) {
                    return Err(err_span(
                        start,
                        JsonBytePos(idx.0.saturating_add(1_usize)),
                        ErrorMessage(ERR_LEADING_ZERO),
                    ));
                }
            }
            Some(b'1'..=b'9') => {
                idx = skip_digits(self.bytes, JsonBytePos(idx.0.saturating_add(1_usize)));
            }
            _ => {
                return Err(err_char_span(
                    self.text,
                    start,
                    ErrorMessage(ERR_INVALID_NUMBER),
                ));
            }
        }
        if self.bytes.0.get(idx.0) == Some(&b'.') {
            let frac_start = JsonBytePos(idx.0.saturating_add(1_usize));
            let frac_end = skip_digits(self.bytes, frac_start);
            if frac_end == frac_start {
                return Err(err_span(
                    start,
                    JsonBytePos(frac_start.0.min(self.bytes.0.len())),
                    ErrorMessage(ERR_MISSING_FRAC_DIGITS),
                ));
            }
            idx = frac_end;
        }
        if matches!(self.bytes.0.get(idx.0), Some(b'e' | b'E')) {
            idx = JsonBytePos(idx.0.saturating_add(1_usize));
            if matches!(self.bytes.0.get(idx.0), Some(b'+' | b'-')) {
                idx = JsonBytePos(idx.0.saturating_add(1_usize));
            }
            let exp_start = idx;
            let exp_end = skip_digits(self.bytes, exp_start);
            if exp_end == exp_start {
                return Err(err_span(
                    start,
                    JsonBytePos(exp_start.0.min(self.bytes.0.len())),
                    ErrorMessage(ERR_MISSING_EXP_DIGITS),
                ));
            }
            idx = exp_end;
        }
        self.pos = idx;
        let start_off = SourceOffset::try_from(start.0)?;
        let end_off = SourceOffset::try_from(idx.0)?;
        Ok(JsonScannedScalar {
            span: SourceSpan { start: start_off, end: end_off },
            kind: NodeKind::Number,
        })
    }

    /// Scan an exact keyword literal (`true`, `false`, or `null`) at `self.pos`.
    pub(crate) fn scan_keyword(
        &mut self,
        word: JsonKeyword,
        kind: NodeKind,
    ) -> Result<JsonScannedScalar, ParseError> {
        let start = self.pos;
        let end = JsonBytePos(start.0.saturating_add(word.0.len()));
        if self.bytes.0.get(start.0..end.0) != Some(word.0) {
            return Err(err_char_span(
                self.text,
                start,
                ErrorMessage(ERR_INVALID_LITERAL),
            ));
        }
        if let Some(&next) = self.bytes.0.get(end.0)
            && (next.is_ascii_alphanumeric() || next == b'$' || next == b'_')
        {
            return Err(err_span(
                start,
                JsonBytePos(end.0.saturating_add(1_usize)),
                ErrorMessage(ERR_TRAILING_IDENT_CHAR),
            ));
        }
        self.pos = end;
        let start_off = SourceOffset::try_from(start.0)?;
        let end_off = SourceOffset::try_from(end.0)?;
        Ok(JsonScannedScalar {
            span: SourceSpan { start: start_off, end: end_off },
            kind,
        })
    }
}
