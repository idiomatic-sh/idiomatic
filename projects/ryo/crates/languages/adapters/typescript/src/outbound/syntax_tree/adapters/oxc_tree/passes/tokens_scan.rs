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
    PUNCT_NE, PUNCT_NULLISH, PUNCT_NULLISH_ASSIGN, PUNCT_OPTIONAL_CHAIN, PUNCT_OR,
    PUNCT_OR_ASSIGN, PUNCT_POW, PUNCT_POW_ASSIGN, PUNCT_SHL, PUNCT_SHL_ASSIGN, PUNCT_SHR,
    PUNCT_SHR_ASSIGN, PUNCT_SPREAD, PUNCT_STRICT_EQ, PUNCT_STRICT_NE, PUNCT_SUB_ASSIGN, PUNCT_USHR,
    PUNCT_USHR_ASSIGN,
};
use super::super::types::{AngleMode, BytePos, GapChar, GapToken, SourceText};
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

/// Whether `ch` can continue an ECMAScript identifier.
const fn is_ident_cont(ch: GapChar) -> Flag {
    if ch.0.is_ascii_alphanumeric() || matches!(ch.0, '_' | '$' | '\\') || !ch.0.is_ascii() {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Length of an angle-bracket punctuator (`<` / `>`) under `angle_mode`.
fn angle_punctuator_len(slice: ByteSlice<'_>, angle_mode: AngleMode) -> Count {
    let bytes = <&[u8]>::from(slice);
    if angle_mode == AngleMode::Single {
        return Count(1);
    }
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

/// Length of a punctuator starting at `bytes[0]`, or `0` when not a punctuator.
fn punctuator_len(slice: ByteSlice<'_>, angle_mode: AngleMode) -> Count {
    let bytes = <&[u8]>::from(slice);
    let Some(&b0) = bytes.first() else {
        return Count(0);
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
        b'<' | b'>' => return angle_punctuator_len(slice, angle_mode),
        b'+' | b'-' | b'*' | b'/' | b'%' | b'&' | b'|' | b'^' => {
            return arith_punctuator_len(slice);
        }
        _ => 0,
    };
    Count(width)
}

/// Scan an ASCII-leading whitespace gap token starting at `cursor`.
fn scan_ascii_ws_gap(rest: SourceText<'_>, cursor: BytePos) -> GapToken {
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
        let extra = rest
            .0
            .get(idx..)
            .unwrap_or(EMPTY)
            .find(|ch| is_gap_ws(GapChar(ch)) == Flag::Lowered)
            .unwrap_or(rest.0.len() - idx);
        idx += extra;
    }
    let end = cursor.0 + u32::try_from(idx).unwrap_or(0);
    GapToken {
        span: Span::new(cursor.0, end),
        kind: Kind::Extra(Extra::Whitespace),
    }
}

/// Scan a quoted string literal starting at `cursor`.
fn scan_quoted_gap(slice: ByteSlice<'_>, cursor: BytePos) -> GapToken {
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
    let end = cursor.0 + u32::try_from(idx).unwrap_or(0);
    GapToken {
        span: Span::new(cursor.0, end),
        kind: Kind::Token(Token::String),
    }
}

/// Scan a template literal chunk starting at `cursor`.
fn scan_template_gap(slice: ByteSlice<'_>, cursor: BytePos) -> GapToken {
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
    let end = cursor.0 + u32::try_from(idx).unwrap_or(0);
    GapToken {
        span: Span::new(cursor.0, end),
        kind: Kind::Token(Token::Template),
    }
}

/// Scan a numeric literal starting at `cursor`.
fn scan_numeric_gap(slice: ByteSlice<'_>, cursor: BytePos) -> GapToken {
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
    let end = cursor.0 + u32::try_from(idx).unwrap_or(0);
    GapToken {
        span: Span::new(cursor.0, end),
        kind: Kind::Token(Token::Numeric),
    }
}

/// Scan the next single lexical token or whitespace run inside `source[cursor..limit]`.
pub(super) fn next_gap_token(
    source: SourceText<'_>,
    cursor: BytePos,
    limit: BytePos,
    angle_mode: AngleMode,
) -> GapToken {
    let lo = usize::try_from(cursor.0).unwrap_or(source.0.len());
    let hi = usize::try_from(limit.0)
        .unwrap_or(source.0.len())
        .min(source.0.len());
    let rest = source.0.get(lo..hi).unwrap_or(EMPTY);
    let bytes = rest.as_bytes();
    let Some(&b0) = bytes.first() else {
        return GapToken {
            span: Span::new(cursor.0, limit.0),
            kind: Kind::Extra(Extra::Whitespace),
        };
    };
    if b0.is_ascii_whitespace() || b0 == 0x0b {
        return scan_ascii_ws_gap(SourceText(rest), cursor);
    }
    if !b0.is_ascii()
        && let Some(ch) = rest.chars().next()
        && is_gap_ws(GapChar(ch)) == Flag::Raised
    {
        let len = rest
            .find(|ch_cur| is_gap_ws(GapChar(ch_cur)) == Flag::Lowered)
            .unwrap_or(rest.len());
        let end = cursor.0 + u32::try_from(len).unwrap_or(0);
        return GapToken {
            span: Span::new(cursor.0, end),
            kind: Kind::Extra(Extra::Whitespace),
        };
    }
    if b0 == b'"' || b0 == b'\'' {
        return scan_quoted_gap(ByteSlice::from(bytes), cursor);
    }
    if b0 == b'`' {
        return scan_template_gap(ByteSlice::from(bytes), cursor);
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
        let tail = rest.get(1..).unwrap_or(EMPTY);
        let tail_len = tail
            .find(|ch| {
                is_ident_cont(GapChar(ch)) == Flag::Lowered || is_gap_ws(GapChar(ch)) == Flag::Raised
            })
            .unwrap_or(tail.len());
        let end = cursor.0 + u32::try_from(1 + tail_len).unwrap_or(1);
        return GapToken {
            span: Span::new(cursor.0, end),
            kind: Kind::Token(Token::PrivateIdentifier),
        };
    }
    if b0.is_ascii_alphabetic() || matches!(b0, b'_' | b'$' | b'\\') || !b0.is_ascii() {
        let len = rest
            .find(|ch| {
                is_ident_cont(GapChar(ch)) == Flag::Lowered || is_gap_ws(GapChar(ch)) == Flag::Raised
            })
            .unwrap_or(rest.len());
        let word = rest.get(..len).unwrap_or(EMPTY);
        let end = cursor.0 + u32::try_from(len).unwrap_or(0);
        return GapToken {
            span: Span::new(cursor.0, end),
            kind: classify_word(SourceText(word)),
        };
    }
    if b0.is_ascii_digit() || (b0 == b'.' && bytes.get(1).is_some_and(u8::is_ascii_digit)) {
        return scan_numeric_gap(ByteSlice::from(bytes), cursor);
    }
    let punct_len = punctuator_len(ByteSlice::from(bytes), angle_mode).0;
    if punct_len > 0 {
        let end = cursor.0 + u32::try_from(punct_len).unwrap_or(1);
        return GapToken {
            span: Span::new(cursor.0, end),
            kind: Kind::Token(Token::Punctuator),
        };
    }
    let ch_len = rest.chars().next().map_or(1, char::len_utf8);
    let end = cursor.0 + u32::try_from(ch_len).unwrap_or(1);
    GapToken {
        span: Span::new(cursor.0, end),
        kind: Kind::Extra(Extra::Error),
    }
}
