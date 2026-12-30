//! Pure YAML 1.2 Core Schema plain-scalar classification, directive word scanning, escape length, and EOF tail checks.

use crate::constants::{
    CORE_FALSE_LOWER, CORE_FALSE_TITLE, CORE_FALSE_UPPER, CORE_INF_LOWER, CORE_INF_TITLE,
    CORE_INF_UPPER, CORE_NAN_LOWER, CORE_NAN_TITLE, CORE_NAN_UPPER, CORE_NEG_INF_LOWER,
    CORE_NEG_INF_TITLE, CORE_NEG_INF_UPPER, CORE_NULL_LOWER, CORE_NULL_TILDE, CORE_NULL_TITLE,
    CORE_NULL_UPPER, CORE_POS_INF_LOWER, CORE_POS_INF_TITLE, CORE_POS_INF_UPPER, CORE_TRUE_LOWER,
    CORE_TRUE_TITLE, CORE_TRUE_UPPER,
};
use crate::scanner_chars::YamlMatch;
use crate::syntax::YamlNodeKind;
use crate::types::{ByteCount, YamlByteSlice, YamlScanPos, YamlSource};
use ryo_parser::{ParseError, SourceOffset};

/// UTF-8 byte span of one scanned directive word.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct YamlWordSpan {
    /// Inclusive UTF-8 start byte offset.
    pub(crate) start: SourceOffset,
    /// Exclusive UTF-8 end byte offset.
    pub(crate) end: SourceOffset,
}

/// Outcome of scanning the next whitespace-delimited directive word.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum YamlWordHit {
    /// Found word spanning `[start, end)`.
    Found(YamlWordSpan),
    /// Reached end of directive line.
    End,
}

/// Whether a quoted scalar emitted at least one `YamlNodeKind::EscapeSequence` child.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum YamlEscapeScan {
    /// No escape sequences appeared in the scalar body.
    Absent,
    /// At least one escape sequence child was emitted.
    Present,
}

/// Scan the next ASCII non-whitespace word inside `bytes[cursor..end]` with checked `SourceOffset` spans.
pub(crate) fn next_word_span(
    bytes: YamlByteSlice<'_>,
    cursor: YamlScanPos,
    end: YamlScanPos,
) -> Result<YamlWordHit, ParseError> {
    let mut pos = cursor.0;
    while pos < end.0 && bytes.0.get(pos).is_some_and(u8::is_ascii_whitespace) {
        pos = pos.saturating_add(1_usize);
    }
    if pos >= end.0 {
        return Ok(YamlWordHit::End);
    }
    let word_start = pos;
    while pos < end.0
        && bytes
            .0
            .get(pos)
            .is_some_and(|byte| !byte.is_ascii_whitespace())
    {
        pos = pos.saturating_add(1_usize);
    }
    let start = ryo_parser::checked_offset(word_start)?;
    let stop = ryo_parser::checked_offset(pos)?;
    Ok(YamlWordHit::Found(YamlWordSpan { start, end: stop }))
}

/// Classify a single-line YAML 1.2 plain scalar slice per YAML 1.2 Core Schema.
#[inline]
pub(crate) fn classify_plain_scalar(bytes: YamlByteSlice<'_>) -> YamlNodeKind {
    match bytes.0 {
        CORE_NULL_TILDE | CORE_NULL_LOWER | CORE_NULL_TITLE | CORE_NULL_UPPER => {
            return YamlNodeKind::NullScalar;
        }
        CORE_TRUE_LOWER | CORE_TRUE_TITLE | CORE_TRUE_UPPER | CORE_FALSE_LOWER
        | CORE_FALSE_TITLE | CORE_FALSE_UPPER => {
            return YamlNodeKind::BooleanScalar;
        }
        CORE_INF_LOWER | CORE_INF_TITLE | CORE_INF_UPPER | CORE_POS_INF_LOWER
        | CORE_POS_INF_TITLE | CORE_POS_INF_UPPER | CORE_NEG_INF_LOWER | CORE_NEG_INF_TITLE
        | CORE_NEG_INF_UPPER | CORE_NAN_LOWER | CORE_NAN_TITLE | CORE_NAN_UPPER => {
            return YamlNodeKind::FloatScalar;
        }
        _ => {}
    }
    let Some(&first) = bytes.0.first() else {
        return YamlNodeKind::StringScalar;
    };
    if first == b'0' && bytes.0.len() >= 3_usize {
        if bytes.0.get(1_usize) == Some(&b'x') {
            let Some(tail) = bytes.0.get(2_usize..) else {
                return YamlNodeKind::StringScalar;
            };
            return match is_all_hex(YamlByteSlice(tail)) {
                YamlMatch::Matched => YamlNodeKind::IntegerScalar,
                YamlMatch::Unmatched => YamlNodeKind::StringScalar,
            };
        }
        if bytes.0.get(1_usize) == Some(&b'o') {
            let Some(tail) = bytes.0.get(2_usize..) else {
                return YamlNodeKind::StringScalar;
            };
            return match is_all_octal(YamlByteSlice(tail)) {
                YamlMatch::Matched => YamlNodeKind::IntegerScalar,
                YamlMatch::Unmatched => YamlNodeKind::StringScalar,
            };
        }
    }
    if matches!(first, b'+' | b'-' | b'.' | b'0'..=b'9') {
        return classify_numeric(bytes);
    }
    YamlNodeKind::StringScalar
}

/// Check that `slice` is non-empty and consists solely of ASCII hexadecimal digits.
#[inline]
fn is_all_hex(slice: YamlByteSlice<'_>) -> YamlMatch {
    if !slice.0.is_empty() && slice.0.iter().all(u8::is_ascii_hexdigit) {
        YamlMatch::Matched
    } else {
        YamlMatch::Unmatched
    }
}

/// Check that `slice` is non-empty and consists solely of ASCII octal digits (`0`..=`7`).
#[inline]
fn is_all_octal(slice: YamlByteSlice<'_>) -> YamlMatch {
    if !slice.0.is_empty() && slice.0.iter().all(|&byte| matches!(byte, b'0'..=b'7')) {
        YamlMatch::Matched
    } else {
        YamlMatch::Unmatched
    }
}

/// State of the YAML 1.2 Core Schema numeric DFA.
#[derive(Clone, Copy, PartialEq, Eq)]
enum YamlNumState {
    /// Saw optional sign `+`/`-`.
    Sign,
    /// Saw `.` without leading integer digits.
    LeadingDot,
    /// Saw one or more integer digits.
    IntDigits,
    /// Saw `.` after integer digits or digits after `.`.
    FracDigits,
    /// Saw `e` or `E`.
    ExpStart,
    /// Saw exponent sign `+`/`-`.
    ExpSign,
    /// Saw one or more exponent digits.
    ExpDigits,
}

/// Classify a potential decimal integer or floating-point plain scalar.
fn classify_numeric(bytes: YamlByteSlice<'_>) -> YamlNodeKind {
    let mut iter = bytes.0.iter().copied();
    let Some(first) = iter.next() else {
        return YamlNodeKind::StringScalar;
    };
    let mut state = match first {
        b'+' | b'-' => YamlNumState::Sign,
        b'.' => YamlNumState::LeadingDot,
        b'0'..=b'9' => YamlNumState::IntDigits,
        _ => return YamlNodeKind::StringScalar,
    };
    for byte in iter {
        state = match (state, byte) {
            (YamlNumState::Sign, b'.') => YamlNumState::LeadingDot,
            (YamlNumState::Sign | YamlNumState::IntDigits, b'0'..=b'9') => YamlNumState::IntDigits,
            (YamlNumState::LeadingDot | YamlNumState::FracDigits, b'0'..=b'9')
            | (YamlNumState::IntDigits, b'.') => YamlNumState::FracDigits,
            (YamlNumState::IntDigits | YamlNumState::FracDigits, b'e' | b'E') => {
                YamlNumState::ExpStart
            }
            (YamlNumState::ExpStart, b'+' | b'-') => YamlNumState::ExpSign,
            (
                YamlNumState::ExpStart | YamlNumState::ExpSign | YamlNumState::ExpDigits,
                b'0'..=b'9',
            ) => YamlNumState::ExpDigits,
            _ => return YamlNodeKind::StringScalar,
        };
    }
    match state {
        YamlNumState::IntDigits => YamlNodeKind::IntegerScalar,
        YamlNumState::FracDigits | YamlNumState::ExpDigits => YamlNodeKind::FloatScalar,
        YamlNumState::Sign
        | YamlNumState::LeadingDot
        | YamlNumState::ExpStart
        | YamlNumState::ExpSign => YamlNodeKind::StringScalar,
    }
}

/// Compute the byte length of one YAML 1.2 double-quoted escape starting at `body[rel] == b'\\'`.
#[inline]
pub(crate) fn double_quote_escape_len(body: YamlByteSlice<'_>, rel: YamlScanPos) -> ByteCount {
    let Some(&kind) = body.0.get(rel.0.saturating_add(1_usize)) else {
        return ByteCount(1_usize);
    };
    let max_rem = body.0.len().saturating_sub(rel.0);
    match kind {
        b'x' => ByteCount(4_usize.min(max_rem)),
        b'u' => ByteCount(6_usize.min(max_rem)),
        b'U' => ByteCount(10_usize.min(max_rem)),
        b'\r' => {
            if body.0.get(rel.0.saturating_add(2_usize)) == Some(&b'\n') {
                ByteCount(3_usize.min(max_rem))
            } else {
                ByteCount(2_usize.min(max_rem))
            }
        }
        _ => ByteCount(2_usize.min(max_rem)),
    }
}

/// Check whether `source[offset..]` contains only ASCII line breaks or spaces up to EOF.
#[inline]
pub(crate) fn tail_is_eof_whitespace(source: YamlSource<'_>, offset: SourceOffset) -> YamlMatch {
    let Ok(start) = ryo_parser::offset_to_usize(offset) else {
        return YamlMatch::Unmatched;
    };
    let Some(tail) = source.0.as_bytes().get(start..) else {
        return YamlMatch::Unmatched;
    };
    if !tail.is_empty()
        && tail
            .iter()
            .all(|&byte| matches!(byte, b'\n' | b'\r' | b' '))
    {
        YamlMatch::Matched
    } else {
        YamlMatch::Unmatched
    }
}
