//! Lexical gap scanner and keyword classifier for direct Oxc node token merging.

use super::super::constants::{
    EMPTY, KW_BREAK, KW_CASE, KW_CATCH, KW_CLASS, KW_CONST, KW_CONTINUE, KW_DEBUGGER, KW_DEFAULT,
    KW_DELETE, KW_DO, KW_ELSE, KW_ENUM, KW_EXPORT, KW_EXTENDS, KW_FINALLY, KW_FOR, KW_FUNCTION,
    KW_IF, KW_IMPLEMENTS, KW_IMPORT, KW_IN, KW_INSTANCEOF, KW_INTERFACE, KW_LET, KW_NEW,
    KW_PACKAGE, KW_PRIVATE, KW_PROTECTED, KW_PUBLIC, KW_RETURN, KW_STATIC, KW_SUPER, KW_SWITCH,
    KW_THIS, KW_THROW, KW_TRY, KW_TYPEOF, KW_VAR, KW_VOID, KW_WHILE, KW_WITH, KW_YIELD,
    LITERAL_FALSE, LITERAL_NULL, LITERAL_TRUE, PUNCT_ADD_ASSIGN, PUNCT_AND, PUNCT_AND_ASSIGN,
    PUNCT_ARROW, PUNCT_BIT_AND_ASSIGN, PUNCT_BIT_OR_ASSIGN, PUNCT_BIT_XOR_ASSIGN, PUNCT_DEC,
    PUNCT_DIV_ASSIGN, PUNCT_EQ, PUNCT_GE, PUNCT_INC, PUNCT_LE, PUNCT_MOD_ASSIGN, PUNCT_MUL_ASSIGN,
    PUNCT_NE, PUNCT_NULLISH, PUNCT_NULLISH_ASSIGN, PUNCT_OPTIONAL_CHAIN, PUNCT_OR, PUNCT_OR_ASSIGN,
    PUNCT_POW, PUNCT_POW_ASSIGN, PUNCT_SHL, PUNCT_SHL_ASSIGN, PUNCT_SHR, PUNCT_SHR_ASSIGN,
    PUNCT_SPREAD, PUNCT_STRICT_EQ, PUNCT_STRICT_NE, PUNCT_SUB_ASSIGN, PUNCT_USHR,
    PUNCT_USHR_ASSIGN,
};
use super::super::types::{GapChar, GapToken, OxcBytePos, SourceText};
use crate::domain::extras::types::Extra;
use crate::domain::syntax::types::Kind;
use crate::domain::tokens::types::Token;
use oxc_span::Span;
use ryo_language::author::types::ByteSlice;
use ryo_language::{Count, Flag};

/// Classify an ECMAScript/TypeScript word token.
pub(super) fn classify_word(word: SourceText<'_>) -> Kind {
    match word.0 {
        LITERAL_TRUE | LITERAL_FALSE => Kind::Token(Token::Boolean),
        LITERAL_NULL => Kind::Token(Token::Null),
        KW_BREAK | KW_CASE | KW_CATCH | KW_CLASS | KW_CONST | KW_CONTINUE | KW_DEBUGGER
        | KW_DEFAULT | KW_DELETE | KW_DO | KW_ELSE | KW_ENUM | KW_EXPORT | KW_EXTENDS
        | KW_FINALLY | KW_FOR | KW_FUNCTION | KW_IF | KW_IMPORT | KW_IN | KW_INSTANCEOF
        | KW_NEW | KW_RETURN | KW_SUPER | KW_SWITCH | KW_THIS | KW_THROW | KW_TRY | KW_TYPEOF
        | KW_VAR | KW_VOID | KW_WHILE | KW_WITH | KW_IMPLEMENTS | KW_INTERFACE | KW_LET
        | KW_PACKAGE | KW_PRIVATE | KW_PROTECTED | KW_PUBLIC | KW_STATIC | KW_YIELD => {
            Kind::Token(Token::Keyword)
        }
        _ => Kind::Token(Token::Identifier),
    }
}

/// Whether `ch` is ECMAScript whitespace.
const fn is_gap_ws(ch: GapChar) -> Flag {
    if ch.0.is_whitespace() || matches!(ch.0, '\u{feff}' | '\u{200b}') {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Byte offset of an opening `\u{...}` escape inside `scan_ident_len`.
#[derive(Clone, Copy)]
#[repr(transparent)]
struct EscapeOffset(usize);

/// Count of hex digits scanned inside `\u{...}`.
#[derive(Clone, Copy)]
#[repr(transparent)]
struct HexDigitCount(usize);

/// Byte length returned by `scan_ident_len`.
#[derive(Clone, Copy)]
#[repr(transparent)]
struct IdentByteLen(usize);

/// Single-pass scanner state for identifier `\u{...}` escapes.
#[derive(Clone, Copy)]
enum IdentScanState {
    /// Scanning ordinary identifier characters or starting an escape.
    Normal,
    /// Scanning hex digits inside `\u{...}` starting at `escape_start`.
    BracedUnicode {
        /// Byte index of the opening `\`.
        escape_start: EscapeOffset,
        /// Number of ASCII hex digits consumed after `{`.
        hex_count: HexDigitCount,
    },
}

/// Convert an `IdentByteLen` width to `OxcBytePos` without lossy `.unwrap_or`.
#[inline]
fn ident_len_to_pos(val: IdentByteLen, fallback: OxcBytePos) -> OxcBytePos {
    match u32::try_from(val.0) {
        Ok(v) => OxcBytePos(v),
        Err(_) => fallback,
    }
}

/// Convert a `OxcBytePos` offset to `EscapeOffset` clamped at `fallback` without lossy `.unwrap_or`.
#[inline]
fn pos_to_escape_offset(val: OxcBytePos, fallback: EscapeOffset) -> EscapeOffset {
    match usize::try_from(val.0) {
        Ok(v) => EscapeOffset(v),
        Err(_) => fallback,
    }
}

/// Scan the byte length of an ECMAScript identifier, including `\uHHHH` and `\u{...}` escapes.
fn scan_ident_len(rest: SourceText<'_>) -> IdentByteLen {
    let bytes = rest.0.as_bytes();
    let mut idx = 0_usize;
    let mut state = IdentScanState::Normal;
    while let Some(&byte) = bytes.get(idx) {
        if let IdentScanState::BracedUnicode {
            escape_start,
            hex_count,
        } = state
        {
            if byte.is_ascii_hexdigit() {
                state = IdentScanState::BracedUnicode {
                    escape_start,
                    hex_count: HexDigitCount(hex_count.0 + 1),
                };
                idx += 1;
                continue;
            }
            if byte == b'}' && hex_count.0 > 0 {
                state = IdentScanState::Normal;
                idx += 1;
                continue;
            }
            return IdentByteLen(escape_start.0);
        }
        if byte == b'\\' {
            if bytes.get(idx + 1) == Some(&b'u') {
                if bytes.get(idx + 2) == Some(&b'{') {
                    state = IdentScanState::BracedUnicode {
                        escape_start: EscapeOffset(idx),
                        hex_count: HexDigitCount(0),
                    };
                    idx += 3;
                    continue;
                }
                if let Some(&[h0, h1, h2, h3]) = bytes.get(idx + 2..idx + 6)
                    && h0.is_ascii_hexdigit()
                    && h1.is_ascii_hexdigit()
                    && h2.is_ascii_hexdigit()
                    && h3.is_ascii_hexdigit()
                {
                    idx += 6;
                    continue;
                }
            }
            break;
        }
        if byte.is_ascii() {
            if byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'$') {
                idx += 1;
            } else {
                break;
            }
        } else if let Some(ch) = rest.0.get(idx..).and_then(|tail| tail.chars().next()) {
            if is_gap_ws(GapChar(ch)) == Flag::Raised {
                break;
            }
            idx += ch.len_utf8();
        } else {
            break;
        }
    }
    if let IdentScanState::BracedUnicode { escape_start, .. } = state {
        IdentByteLen(escape_start.0)
    } else {
        IdentByteLen(idx)
    }
}

/// Width of an expression-context angle-bracket punctuator (`<` / `>`).
fn multi_angle_width(slice: ByteSlice<'_>) -> Count {
    let bytes = <&[u8]>::from(slice);
    let width = match bytes.first() {
        Some(b'<') => {
            if bytes.starts_with(PUNCT_SHL_ASSIGN) {
                3
            } else if bytes.starts_with(PUNCT_LE) || bytes.starts_with(PUNCT_SHL) {
                2
            } else {
                1
            }
        }
        Some(b'>') => {
            if bytes.starts_with(PUNCT_USHR_ASSIGN) {
                4
            } else if bytes.starts_with(PUNCT_USHR) || bytes.starts_with(PUNCT_SHR_ASSIGN) {
                3
            } else if bytes.starts_with(PUNCT_GE) || bytes.starts_with(PUNCT_SHR) {
                2
            } else {
                1
            }
        }
        _ => 0,
    };
    Count(width)
}

/// Length of an arithmetic or bitwise punctuator starting at `bytes[0]`.
fn arith_punctuator_len(slice: ByteSlice<'_>) -> Count {
    let bytes = <&[u8]>::from(slice);
    let width = match bytes.first() {
        Some(b'+') => {
            if bytes.starts_with(PUNCT_INC) || bytes.starts_with(PUNCT_ADD_ASSIGN) {
                2
            } else {
                1
            }
        }
        Some(b'-') => {
            if bytes.starts_with(PUNCT_DEC) || bytes.starts_with(PUNCT_SUB_ASSIGN) {
                2
            } else {
                1
            }
        }
        Some(b'*') => {
            if bytes.starts_with(PUNCT_POW_ASSIGN) {
                3
            } else if bytes.starts_with(PUNCT_POW) || bytes.starts_with(PUNCT_MUL_ASSIGN) {
                2
            } else {
                1
            }
        }
        Some(b'/') => usize::from(bytes.starts_with(PUNCT_DIV_ASSIGN)) + 1,
        Some(b'%') => usize::from(bytes.starts_with(PUNCT_MOD_ASSIGN)) + 1,
        Some(b'^') => usize::from(bytes.starts_with(PUNCT_BIT_XOR_ASSIGN)) + 1,
        Some(b'&') => {
            if bytes.starts_with(PUNCT_AND_ASSIGN) {
                3
            } else if bytes.starts_with(PUNCT_AND) || bytes.starts_with(PUNCT_BIT_AND_ASSIGN) {
                2
            } else {
                1
            }
        }
        Some(b'|') => {
            if bytes.starts_with(PUNCT_OR_ASSIGN) {
                3
            } else if bytes.starts_with(PUNCT_OR) || bytes.starts_with(PUNCT_BIT_OR_ASSIGN) {
                2
            } else {
                1
            }
        }
        _ => 0,
    };
    Count(width)
}

/// Classification of a non-angle punctuator starting at `bytes[0]`.
enum PunctuatorProbe {
    /// Punctuator of exact byte width `width`.
    Width(Count),
    /// Angle-bracket punctuator (`<` or `>`) resolved by the caller's syntactic context.
    AngleBracket,
    /// Leading byte is not a punctuator.
    None,
}

/// Length of a non-angle punctuator starting at `bytes[0]`, or `AngleBracket` / `None`.
fn non_angle_punctuator_probe(slice: ByteSlice<'_>) -> PunctuatorProbe {
    let bytes = <&[u8]>::from(slice);
    let Some(&b0) = bytes.first() else {
        return PunctuatorProbe::None;
    };
    let width = match b0 {
        b'(' | b')' | b'[' | b']' | b'{' | b'}' | b',' | b';' | b':' | b'~' | b'@' => 1,
        b'.' => {
            if bytes.starts_with(PUNCT_SPREAD) {
                3
            } else {
                1
            }
        }
        b'?' => {
            if bytes.starts_with(PUNCT_NULLISH_ASSIGN) {
                3
            } else if bytes.starts_with(PUNCT_NULLISH)
                || (bytes.starts_with(PUNCT_OPTIONAL_CHAIN)
                    && !bytes.get(2).is_some_and(u8::is_ascii_digit))
            {
                2
            } else {
                1
            }
        }
        b'=' => {
            if bytes.starts_with(PUNCT_STRICT_EQ) {
                3
            } else if bytes.starts_with(PUNCT_EQ) || bytes.starts_with(PUNCT_ARROW) {
                2
            } else {
                1
            }
        }
        b'!' => {
            if bytes.starts_with(PUNCT_STRICT_NE) {
                3
            } else if bytes.starts_with(PUNCT_NE) {
                2
            } else {
                1
            }
        }
        b'<' | b'>' => return PunctuatorProbe::AngleBracket,
        b'+' | b'-' | b'*' | b'/' | b'%' | b'&' | b'|' | b'^' => {
            return PunctuatorProbe::Width(arith_punctuator_len(slice));
        }
        _ => return PunctuatorProbe::None,
    };
    PunctuatorProbe::Width(Count(width))
}

/// Scan an ASCII-leading whitespace gap token starting at `cursor`.
fn scan_ascii_ws_gap(rest: SourceText<'_>, cursor: OxcBytePos) -> GapToken {
    let bytes = rest.0.as_bytes();
    let mut idx = 1_usize;
    while let Some(&byte) = bytes.get(idx) {
        if byte.is_ascii_whitespace() || byte == 0x0b {
            idx += 1;
        } else {
            break;
        }
    }
    if bytes.get(idx).is_some_and(|&byte| !byte.is_ascii()) {
        let tail = match rest.0.get(idx..) {
            Some(slice) => slice,
            None => EMPTY,
        };
        let extra = tail
            .find(|ch| is_gap_ws(GapChar(ch)) == Flag::Lowered)
            .unwrap_or(rest.0.len() - idx);
        idx += extra;
    }
    let end = cursor.0 + ident_len_to_pos(IdentByteLen(idx), OxcBytePos(0_u32)).0;
    GapToken {
        span: Span::new(cursor.0, end),
        kind: Kind::Extra(Extra::Whitespace),
    }
}

/// Scan a quoted string literal starting at `cursor`.
fn scan_quoted_gap(slice: ByteSlice<'_>, cursor: OxcBytePos) -> GapToken {
    let bytes = <&[u8]>::from(slice);
    let quote = bytes.first().copied().unwrap_or(b'"');
    let mut idx = 1_usize;
    while let Some(&byte) = bytes.get(idx) {
        if byte == b'\\' {
            idx = (idx + 2).min(bytes.len());
        } else if byte == quote {
            idx += 1;
            break;
        } else {
            idx += 1;
        }
    }
    let end = cursor.0 + ident_len_to_pos(IdentByteLen(idx), OxcBytePos(0_u32)).0;
    GapToken {
        span: Span::new(cursor.0, end),
        kind: Kind::Token(Token::String),
    }
}

/// Scan a template literal chunk starting at `cursor`.
fn scan_template_gap(slice: ByteSlice<'_>, cursor: OxcBytePos) -> GapToken {
    let bytes = <&[u8]>::from(slice);
    let mut idx = 1_usize;
    while let Some(&byte) = bytes.get(idx) {
        if byte == b'\\' {
            idx = (idx + 2).min(bytes.len());
        } else if byte == b'`' {
            idx += 1;
            break;
        } else if byte == b'$' && bytes.get(idx + 1) == Some(&b'{') {
            idx += 2;
            break;
        } else {
            idx += 1;
        }
    }
    let end = cursor.0 + ident_len_to_pos(IdentByteLen(idx), OxcBytePos(0_u32)).0;
    GapToken {
        span: Span::new(cursor.0, end),
        kind: Kind::Token(Token::Template),
    }
}

/// Scan a numeric literal starting at `cursor`.
fn scan_numeric_gap(slice: ByteSlice<'_>, cursor: OxcBytePos) -> GapToken {
    let bytes = <&[u8]>::from(slice);
    let mut idx = 1_usize;
    while let Some(&byte) = bytes.get(idx) {
        if byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'.' {
            if matches!(byte, b'e' | b'E') && matches!(bytes.get(idx + 1), Some(b'+' | b'-')) {
                idx += 2;
            } else {
                idx += 1;
            }
        } else {
            break;
        }
    }
    let end = cursor.0 + ident_len_to_pos(IdentByteLen(idx), OxcBytePos(0_u32)).0;
    GapToken {
        span: Span::new(cursor.0, end),
        kind: Kind::Token(Token::Numeric),
    }
}

/// Outcome of scanning a gap token before syntactic angle-bracket width resolution.
pub(super) enum GapProbe {
    /// Fully resolved gap token.
    Token(GapToken),
    /// Leading `<` or `>` punctuator deferred to single-angle or multi-angle entry point.
    AngleBracket,
}

/// Scan the next non-angle lexical token or whitespace run inside `source[cursor..limit]`.
pub(super) fn probe_gap_token(
    source: SourceText<'_>,
    cursor: OxcBytePos,
    limit: OxcBytePos,
) -> GapProbe {
    let lo = pos_to_escape_offset(cursor, EscapeOffset(source.0.len())).0;
    let hi = pos_to_escape_offset(limit, EscapeOffset(source.0.len()))
        .0
        .min(source.0.len());
    let rest = match source.0.get(lo..hi) {
        Some(slice) => slice,
        None => EMPTY,
    };
    let bytes = rest.as_bytes();
    let Some(&b0) = bytes.first() else {
        return GapProbe::Token(GapToken {
            span: Span::new(cursor.0, limit.0),
            kind: Kind::Extra(Extra::Whitespace),
        });
    };
    if b0.is_ascii_whitespace() || b0 == 0x0b {
        return GapProbe::Token(scan_ascii_ws_gap(SourceText(rest), cursor));
    }
    if !b0.is_ascii()
        && let Some(ch) = rest.chars().next()
        && is_gap_ws(GapChar(ch)) == Flag::Raised
    {
        let len = rest
            .find(|ch_cur| is_gap_ws(GapChar(ch_cur)) == Flag::Lowered)
            .unwrap_or(rest.len());
        let end = cursor.0 + ident_len_to_pos(IdentByteLen(len), OxcBytePos(0_u32)).0;
        return GapProbe::Token(GapToken {
            span: Span::new(cursor.0, end),
            kind: Kind::Extra(Extra::Whitespace),
        });
    }
    if b0 == b'"' || b0 == b'\'' {
        return GapProbe::Token(scan_quoted_gap(ByteSlice::from(bytes), cursor));
    }
    if b0 == b'`' {
        return GapProbe::Token(scan_template_gap(ByteSlice::from(bytes), cursor));
    }
    if b0 == b'#'
        && bytes.get(1).is_some_and(|&byte| {
            byte.is_ascii_alphabetic()
                || byte == b'_'
                || byte == b'$'
                || byte == b'\\'
                || !byte.is_ascii()
        })
    {
        let tail = match rest.get(1..) {
            Some(slice) => slice,
            None => EMPTY,
        };
        let tail_len = scan_ident_len(SourceText(tail)).0;
        if tail_len > 0 {
            let end = cursor.0 + ident_len_to_pos(IdentByteLen(1 + tail_len), OxcBytePos(1_u32)).0;
            return GapProbe::Token(GapToken {
                span: Span::new(cursor.0, end),
                kind: Kind::Token(Token::PrivateIdentifier),
            });
        }
    }
    if b0.is_ascii_alphabetic() || matches!(b0, b'_' | b'$' | b'\\') || !b0.is_ascii() {
        let len = scan_ident_len(SourceText(rest)).0;
        if len > 0 {
            let word = match rest.get(..len) {
                Some(slice) => slice,
                None => EMPTY,
            };
            let end = cursor.0 + ident_len_to_pos(IdentByteLen(len), OxcBytePos(0_u32)).0;
            return GapProbe::Token(GapToken {
                span: Span::new(cursor.0, end),
                kind: classify_word(SourceText(word)),
            });
        }
    }
    if b0.is_ascii_digit() || (b0 == b'.' && bytes.get(1).is_some_and(u8::is_ascii_digit)) {
        return GapProbe::Token(scan_numeric_gap(ByteSlice::from(bytes), cursor));
    }
    match non_angle_punctuator_probe(ByteSlice::from(bytes)) {
        PunctuatorProbe::Width(width) if width.0 > 0 => {
            let end = cursor.0 + ident_len_to_pos(IdentByteLen(width.0), OxcBytePos(1_u32)).0;
            return GapProbe::Token(GapToken {
                span: Span::new(cursor.0, end),
                kind: Kind::Token(Token::Punctuator),
            });
        }
        PunctuatorProbe::AngleBracket => return GapProbe::AngleBracket,
        PunctuatorProbe::Width(_) | PunctuatorProbe::None => {}
    }
    let ch_len = rest.chars().next().map_or(1, char::len_utf8);
    let end = cursor.0 + ident_len_to_pos(IdentByteLen(ch_len), OxcBytePos(1_u32)).0;
    GapProbe::Token(GapToken {
        span: Span::new(cursor.0, end),
        kind: Kind::Extra(Extra::Error),
    })
}

/// Scan the next gap token treating `<` and `>` as single-byte punctuators (type params / JSX).
pub(super) fn next_gap_token_single_angle(
    source: SourceText<'_>,
    cursor: OxcBytePos,
    limit: OxcBytePos,
) -> GapToken {
    match probe_gap_token(source, cursor, limit) {
        GapProbe::Token(token) => token,
        GapProbe::AngleBracket => GapToken {
            span: Span::new(cursor.0, cursor.0 + 1),
            kind: Kind::Token(Token::Punctuator),
        },
    }
}

/// Scan the next gap token allowing multi-byte shift and comparison operators (`<<`, `>>>=`, etc.).
pub(super) fn next_gap_token_multi_angle(
    source: SourceText<'_>,
    cursor: OxcBytePos,
    limit: OxcBytePos,
) -> GapToken {
    match probe_gap_token(source, cursor, limit) {
        GapProbe::Token(token) => token,
        GapProbe::AngleBracket => {
            let lo = pos_to_escape_offset(cursor, EscapeOffset(source.0.len())).0;
            let hi = pos_to_escape_offset(limit, EscapeOffset(source.0.len()))
                .0
                .min(source.0.len());
            let rest = match source.0.get(lo..hi) {
                Some(slice) => slice,
                None => EMPTY,
            };
            let width = multi_angle_width(ByteSlice::from(rest.as_bytes())).0;
            let end = cursor.0 + ident_len_to_pos(IdentByteLen(width), OxcBytePos(1_u32)).0;
            GapToken {
                span: Span::new(cursor.0, end),
                kind: Kind::Token(Token::Punctuator),
            }
        }
    }
}
