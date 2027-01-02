//! Pure YAML 1.2 byte-class predicates, UTF-8 character widths, column counting, and `YamlIndentLevel` comparators.

use crate::constants::{BOM_BYTES, EOF_BYTE};
use crate::types::{ByteCount, ColNum, YamlByte, YamlByteSlice, YamlFlowContext, YamlIndentLevel};
use ryo_parser::tree::schema::{SOURCE_OFFSET_ZERO, SourceOffset};

/// Closed predicate outcome returned by pure byte-class and indentation checks (zero bare `bool`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum YamlMatch {
    /// Predicate satisfied.
    Matched,
    /// Predicate not satisfied.
    Unmatched,
}

/// Closed byte predicate class for bulk scanner runs without closures or flag parameters.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum YamlByteClass {
    /// Any non-break, non-EOF byte (comments and block-scalar content lines).
    NonBreak,
    /// Any non-blank, non-break, non-EOF byte (directive words).
    NonBlankOrBreak,
    /// Valid anchor/alias identifier byte.
    AnchorChar,
    /// Valid verbatim URI byte inside `!<...>`.
    UriChar,
    /// Valid tag handle alphanumeric (`[0-9A-Za-z_-]`).
    Alpha,
    /// Valid non-verbatim tag suffix byte.
    TagChar,
    /// Unquoted non-blank single-quoted scalar body byte.
    SingleQuoteRun,
    /// Unquoted non-blank double-quoted scalar body byte.
    DoubleQuoteRun,
}

/// UTF-8 byte width of the character starting with `lead_byte`.
#[inline]
pub(crate) const fn utf8_char_width(lead_byte: YamlByte) -> ByteCount {
    match lead_byte.0.leading_ones() {
        2_u32 => ByteCount(2_usize),
        3_u32 => ByteCount(3_usize),
        4_u32 => ByteCount(4_usize),
        _ => ByteCount(1_usize),
    }
}

/// Evaluate whether `byte` belongs to `class`.
#[inline]
pub(crate) const fn matches_byte_class(byte: YamlByte, class: YamlByteClass) -> YamlMatch {
    match class {
        YamlByteClass::NonBreak => match is_breakz(byte) {
            YamlMatch::Matched => YamlMatch::Unmatched,
            YamlMatch::Unmatched => YamlMatch::Matched,
        },
        YamlByteClass::NonBlankOrBreak => match is_blank_or_breakz(byte) {
            YamlMatch::Matched => YamlMatch::Unmatched,
            YamlMatch::Unmatched => YamlMatch::Matched,
        },
        YamlByteClass::AnchorChar => is_anchor_char(byte),
        YamlByteClass::UriChar => is_uri_char(byte),
        YamlByteClass::Alpha => is_alpha(byte),
        YamlByteClass::TagChar => is_tag_char(byte),
        YamlByteClass::SingleQuoteRun => {
            if matches!(is_blank_or_breakz(byte), YamlMatch::Matched) || byte.0 == b'\'' {
                YamlMatch::Unmatched
            } else {
                YamlMatch::Matched
            }
        }
        YamlByteClass::DoubleQuoteRun => {
            if matches!(is_blank_or_breakz(byte), YamlMatch::Matched)
                || matches!(byte.0, b'"' | b'\\')
            {
                YamlMatch::Unmatched
            } else {
                YamlMatch::Matched
            }
        }
    }
}

/// Whether `byte` is YAML blank (`' '` or `'\t'`).
#[inline]
pub(crate) const fn is_blank(byte: YamlByte) -> YamlMatch {
    if matches!(byte.0, b' ' | b'\t') {
        YamlMatch::Matched
    } else {
        YamlMatch::Unmatched
    }
}

/// Whether `byte` is YAML line break (`'\n'` or `'\r'`).
#[inline]
pub(crate) const fn is_break(byte: YamlByte) -> YamlMatch {
    if matches!(byte.0, b'\n' | b'\r') {
        YamlMatch::Matched
    } else {
        YamlMatch::Unmatched
    }
}

/// Whether `byte` is a line break or EOF sentinel.
#[inline]
pub(crate) const fn is_breakz(byte: YamlByte) -> YamlMatch {
    if matches!(byte.0, b'\n' | b'\r' | EOF_BYTE) {
        YamlMatch::Matched
    } else {
        YamlMatch::Unmatched
    }
}

/// Whether `byte` is blank, line break, or EOF sentinel.
#[inline]
pub(crate) const fn is_blank_or_breakz(byte: YamlByte) -> YamlMatch {
    if matches!(byte.0, b' ' | b'\t' | b'\n' | b'\r' | EOF_BYTE) {
        YamlMatch::Matched
    } else {
        YamlMatch::Unmatched
    }
}

/// Whether `byte` is a YAML flow indicator (`[`, `]`, `{`, `}`, `,`).
#[inline]
pub(crate) const fn is_flow(byte: YamlByte) -> YamlMatch {
    if matches!(byte.0, b',' | b'[' | b']' | b'{' | b'}') {
        YamlMatch::Matched
    } else {
        YamlMatch::Unmatched
    }
}

/// Whether `byte` is an ASCII tag-handle alphanumeric (`[0-9A-Za-z_-]`).
#[inline]
pub(crate) const fn is_alpha(byte: YamlByte) -> YamlMatch {
    if byte.0.is_ascii_alphanumeric() || matches!(byte.0, b'_' | b'-') {
        YamlMatch::Matched
    } else {
        YamlMatch::Unmatched
    }
}

/// Whether `byte` terminates a plain scalar given lookahead `next` and flow context.
#[inline]
pub(crate) const fn ends_plain_scalar(
    byte: YamlByte,
    next: YamlByte,
    flow: YamlFlowContext,
) -> YamlMatch {
    match byte.0 {
        b':' if matches!(is_blank_or_breakz(next), YamlMatch::Matched)
            || (matches!(flow, YamlFlowContext::Flow)
                && matches!(is_flow(next), YamlMatch::Matched)) =>
        {
            YamlMatch::Matched
        }
        _ if matches!(flow, YamlFlowContext::Flow)
            && matches!(is_flow(byte), YamlMatch::Matched) =>
        {
            YamlMatch::Matched
        }
        _ => YamlMatch::Unmatched,
    }
}

/// Whether `byte` is permitted inside an anchor or alias name.
#[inline]
pub(crate) const fn is_anchor_char(byte: YamlByte) -> YamlMatch {
    if matches!(is_blank_or_breakz(byte), YamlMatch::Unmatched)
        && matches!(is_flow(byte), YamlMatch::Unmatched)
    {
        YamlMatch::Matched
    } else {
        YamlMatch::Unmatched
    }
}

/// Whether `byte` is permitted inside a verbatim tag URI `!<...>`.
#[inline]
pub(crate) const fn is_uri_char(byte: YamlByte) -> YamlMatch {
    if matches!(is_alpha(byte), YamlMatch::Matched)
        || matches!(
            byte.0,
            b'#' | b';'
                | b'/'
                | b'?'
                | b':'
                | b'@'
                | b'&'
                | b'='
                | b'+'
                | b'$'
                | b','
                | b'_'
                | b'.'
                | b'!'
                | b'~'
                | b'*'
                | b'\''
                | b'('
                | b')'
                | b'['
                | b']'
                | b'%'
        )
    {
        YamlMatch::Matched
    } else {
        YamlMatch::Unmatched
    }
}

/// Whether `byte` is permitted in a non-verbatim YAML tag suffix.
#[inline]
pub(crate) const fn is_tag_char(byte: YamlByte) -> YamlMatch {
    if matches!(is_uri_char(byte), YamlMatch::Matched)
        && matches!(is_flow(byte), YamlMatch::Unmatched)
        && byte.0 != b'!'
    {
        YamlMatch::Matched
    } else {
        YamlMatch::Unmatched
    }
}

/// Count UTF-8 characters in `bytes` using an ASCII fast path without `.chars().count()`.
#[inline]
pub(crate) fn char_count(bytes: YamlByteSlice<'_>) -> ByteCount {
    if bytes.0.is_ascii() {
        ByteCount(bytes.0.len())
    } else {
        ByteCount(
            bytes
                .0
                .iter()
                .filter(|&&byte| (byte & 0xC0_u8) != 0x80_u8)
                .count(),
        )
    }
}

/// Compare column `col` against `indent` (`col < indent`).
#[inline]
pub(crate) const fn col_lt_indent(col: ColNum, indent: YamlIndentLevel) -> YamlMatch {
    match indent {
        YamlIndentLevel::Root => YamlMatch::Unmatched,
        YamlIndentLevel::Col(level) => {
            if col.0 < level.0 {
                YamlMatch::Matched
            } else {
                YamlMatch::Unmatched
            }
        }
    }
}

/// Compare `indent` against column `col` (`indent < col`).
#[inline]
pub(crate) const fn indent_lt_col(indent: YamlIndentLevel, col: ColNum) -> YamlMatch {
    match indent {
        YamlIndentLevel::Root => YamlMatch::Matched,
        YamlIndentLevel::Col(level) => {
            if level.0 < col.0 {
                YamlMatch::Matched
            } else {
                YamlMatch::Unmatched
            }
        }
    }
}

/// Compare `indent` against column `col` (`indent <= col`).
#[inline]
pub(crate) const fn indent_le_col(indent: YamlIndentLevel, col: ColNum) -> YamlMatch {
    match indent {
        YamlIndentLevel::Root => YamlMatch::Matched,
        YamlIndentLevel::Col(level) => {
            if level.0 <= col.0 {
                YamlMatch::Matched
            } else {
                YamlMatch::Unmatched
            }
        }
    }
}

/// Compare two [`YamlIndentLevel`] values (`lhs > rhs`).
#[inline]
pub(crate) const fn indent_gt(lhs: YamlIndentLevel, rhs: YamlIndentLevel) -> YamlMatch {
    match (lhs, rhs) {
        (YamlIndentLevel::Root, _) => YamlMatch::Unmatched,
        (YamlIndentLevel::Col(_), YamlIndentLevel::Root) => YamlMatch::Matched,
        (YamlIndentLevel::Col(lhs_col), YamlIndentLevel::Col(rhs_col)) => {
            if lhs_col.0 > rhs_col.0 {
                YamlMatch::Matched
            } else {
                YamlMatch::Unmatched
            }
        }
    }
}

/// Return `indent + 1` as a concrete column (`Root -> 0`, `Col(c) -> c + 1`).
#[inline]
pub(crate) const fn indent_plus_one(indent: YamlIndentLevel) -> ColNum {
    match indent {
        YamlIndentLevel::Root => ColNum(0_usize),
        YamlIndentLevel::Col(level) => ColNum(level.0.saturating_add(1_usize)),
    }
}

/// Whether `start` lies at column 0 (beginning of source, right after a line break, or after a leading BOM).
#[inline]
pub(crate) fn offset_starts_at_col0(src: YamlByteSlice<'_>, start: SourceOffset) -> YamlMatch {
    if start == SOURCE_OFFSET_ZERO {
        return YamlMatch::Matched;
    }
    let Ok(pos) = usize::try_from(u32::from(start)) else {
        return YamlMatch::Unmatched;
    };
    let prev_idx = pos.saturating_sub(1_usize);
    if matches!(src.0.get(prev_idx), Some(b'\n' | b'\r')) {
        return YamlMatch::Matched;
    }
    if let Some(prefix) = src.0.get(..pos)
        && prefix.ends_with(BOM_BYTES)
    {
        return YamlMatch::Matched;
    }
    YamlMatch::Unmatched
}
