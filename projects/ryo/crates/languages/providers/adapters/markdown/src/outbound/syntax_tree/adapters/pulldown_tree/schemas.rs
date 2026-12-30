//! Pure span, delimiter, and lexical helper conversions for `pulldown_tree`.

use super::types::{
    AtxParts, FenceOpenParts, HtmlTagMatch, HtmlTagName, MdSource, NormalizedLabel, NumericVal,
    OffsetOverflow, SourcePos,
};
use crate::domain::syntax::types::{self as syntax_types, Kind};
use crate::domain::tokens::types::Token;
use pulldown_cmark::{HeadingLevel, LinkType};
use ryo_language::connection::errors::WalkError;
use ryo_language::{ByteSpan, KindBits, Offset};

/// Half-open BOM-stripped byte range paired with the file's leading BOM offset.
pub(super) struct SourceSpanSchema {
    /// Byte length of the optional leading UTF-8 BOM.
    pub(super) bom: Offset,
    /// Inclusive start byte offset in BOM-stripped source.
    pub(super) start: SourcePos,
    /// Exclusive end byte offset in BOM-stripped source.
    pub(super) end: SourcePos,
}

impl From<SourceSpanSchema> for ByteSpan {
    fn from(schema: SourceSpanSchema) -> Self {
        let clamped_end = if schema.end.0 < schema.start.0 {
            schema.start
        } else {
            schema.end
        };
        Self {
            start: file_offset(schema.bom, schema.start),
            end: file_offset(schema.bom, clamped_end),
        }
    }
}

/// Validate that the complete original source length (including BOM) fits within `Offset`.
#[inline]
pub(super) fn validate_source_len(total_bytes: usize) -> Result<Offset, WalkError> {
    match u32::try_from(total_bytes) {
        Ok(len) => Ok(Offset::from(len)),
        Err(_) => Err(WalkError::Library),
    }
}

/// Convert a BOM-stripped source byte position into a checked BOM-shifted `Offset`.
#[inline]
pub(super) fn checked_offset(bom: Offset, pos: SourcePos) -> Result<Offset, OffsetOverflow> {
    let Ok(local) = u32::try_from(pos.0) else {
        return Err(OffsetOverflow(pos));
    };
    match u32::from(bom).checked_add(local) {
        Some(total) => Ok(Offset::from(total)),
        None => Err(OffsetOverflow(pos)),
    }
}

/// Convert a validated `u32` arena index or byte offset into `usize`.
#[inline]
pub(super) fn u32_to_usize(value: u32) -> usize {
    if let Ok(wide) = usize::try_from(value) {
        return wide;
    }
    assert!(
        usize::try_from(value).is_ok(),
        "Markdown u32 index {value} does not fit in usize"
    );
    std::process::abort()
}

/// Convert a validated `usize` arena or text-buffer index into `u32` without silent saturation.
#[inline]
pub(super) fn checked_u32(value: usize) -> u32 {
    if let Ok(narrow) = u32::try_from(value) {
        return narrow;
    }
    assert!(
        u32::try_from(value).is_ok(),
        "Markdown arena index {value} exceeded u32::MAX despite open_tree source-length check"
    );
    std::process::abort()
}

/// Convert a validated `usize` count (fence length, column count) into `i64`.
#[inline]
pub(super) fn usize_to_i64(value: usize) -> i64 {
    if let Ok(signed) = i64::try_from(value) {
        return signed;
    }
    assert!(
        i64::try_from(value).is_ok(),
        "Markdown count {value} exceeded i64::MAX"
    );
    std::process::abort()
}

/// Convert an ordered-list starting ordinal (`u64`) into `NumericVal`, clamping at `i64::MAX` on overflow.
#[inline]
pub(super) fn u64_to_numeric(value: u64) -> NumericVal {
    match i64::try_from(value) {
        Ok(signed) => NumericVal(signed),
        Err(_) => NumericVal(i64::MAX),
    }
}

/// Convert a BOM-stripped source byte position into a file-relative `Offset` after `validate_source_len`.
#[inline]
pub(super) fn file_offset(bom: Offset, pos: SourcePos) -> Offset {
    if let Ok(offset) = checked_offset(bom, pos) {
        return offset;
    }
    assert!(
        checked_offset(bom, pos).is_ok(),
        "Markdown offset {} plus BOM {} exceeded u32::MAX despite open_tree length check",
        pos.0,
        u32::from(bom)
    );
    std::process::abort()
}

/// Convert a half-open `[start, end)` byte range in BOM-stripped source to a `ByteSpan`.
#[inline]
pub(super) fn file_span(bom: Offset, start: SourcePos, end: SourcePos) -> ByteSpan {
    ByteSpan::from(SourceSpanSchema { bom, start, end })
}

/// Convert `pulldown_cmark::HeadingLevel` to its integer level `1..=6`.
#[inline]
pub(super) const fn heading_level_num(level: HeadingLevel) -> NumericVal {
    match level {
        HeadingLevel::H1 => NumericVal(1_i64),
        HeadingLevel::H2 => NumericVal(2_i64),
        HeadingLevel::H3 => NumericVal(3_i64),
        HeadingLevel::H4 => NumericVal(4_i64),
        HeadingLevel::H5 => NumericVal(5_i64),
        HeadingLevel::H6 => NumericVal(6_i64),
    }
}

/// Map `pulldown_cmark::LinkType` to its corresponding pure `Token` kind.
#[inline]
pub(super) const fn link_type_token(link_type: LinkType) -> Token {
    match link_type {
        LinkType::Inline | LinkType::WikiLink { .. } => Token::InlineLink,
        LinkType::Reference | LinkType::ReferenceUnknown => Token::ReferenceLink,
        LinkType::Collapsed | LinkType::CollapsedUnknown => Token::CollapsedLink,
        LinkType::Shortcut | LinkType::ShortcutUnknown => Token::ShortcutLink,
        LinkType::Autolink => Token::Autolink,
        LinkType::Email => Token::EmailAutolink,
    }
}

/// Convert `Token` directly to `KindBits`.
#[inline]
pub(super) fn token_bits(tok: Token) -> KindBits {
    syntax_types::kind_bits(Kind::Token(tok))
}

/// Trim trailing `\r` and `\n` bytes from the exclusive end of a block span.
#[inline]
pub(super) fn trim_trailing_newlines(source: MdSource<'_>, start: usize, end: usize) -> usize {
    let bytes = source.0.as_bytes();
    let mut cur = end.min(bytes.len());
    while cur > start && matches!(bytes.get(cur.saturating_sub(1_usize)), Some(b'\n' | b'\r')) {
        cur -= 1_usize;
    }
    cur
}

/// Trim trailing blank lines and trailing line endings from a block container span.
pub(super) fn trim_trailing_blank_lines(source: MdSource<'_>, start: usize, end: usize) -> usize {
    let bytes = source.0.as_bytes();
    let mut cur = trim_trailing_newlines(source, start, end);
    let mut probe = cur;
    while probe > start {
        let prev = probe.saturating_sub(1_usize);
        let Some(&byte) = bytes.get(prev) else {
            break;
        };
        if matches!(byte, b' ' | b'\t' | b'\r') {
            probe = prev;
        } else if byte == b'\n' {
            probe = prev;
            if probe > start && bytes.get(probe.saturating_sub(1_usize)) == Some(&b'\r') {
                probe = probe.saturating_sub(1_usize);
            }
            cur = probe;
        } else {
            break;
        }
    }
    cur
}

/// Normalize a `CommonMark` link or footnote label (Unicode lowercase + collapsed internal whitespace).
pub(super) fn normalize_label(raw: &str) -> NormalizedLabel {
    let mut out = String::with_capacity(raw.len());
    let mut prev_space = false;
    for ch in raw.trim().chars() {
        if ch.is_whitespace() {
            if !prev_space {
                out.push(' ');
                prev_space = true;
            }
        } else {
            out.extend(ch.to_lowercase());
            prev_space = false;
        }
    }
    NormalizedLabel(out)
}

/// Extract the leading opening HTML element tag name from raw HTML text, if any.
pub(super) fn opening_html_tag_name(raw: &str) -> HtmlTagMatch<'_> {
    let trimmed = raw.trim_start();
    let Some(after_lt) = trimmed.strip_prefix('<') else {
        return HtmlTagMatch::None;
    };
    let bytes = after_lt.as_bytes();
    let Some(&first) = bytes.first() else {
        return HtmlTagMatch::None;
    };
    if !first.is_ascii_alphabetic() {
        return HtmlTagMatch::None;
    }
    let mut end = 1_usize;
    while bytes
        .get(end)
        .is_some_and(|&byte| byte.is_ascii_alphanumeric() || byte == b'-')
    {
        end += 1_usize;
    }
    if bytes
        .get(end)
        .is_some_and(|&ch| !matches!(ch, b' ' | b'\t' | b'\r' | b'\n' | b'/' | b'>'))
    {
        return HtmlTagMatch::None;
    }
    if let Some(tag) = after_lt.get(..end) {
        HtmlTagMatch::Element(HtmlTagName(tag))
    } else {
        HtmlTagMatch::None
    }
}

/// Count actual written cells in a raw GFM table row line (ignoring `\|` escapes and code spans).
pub(super) fn count_table_row_cells(raw_line: &str) -> NumericVal {
    let trimmed = raw_line.trim();
    if trimmed.is_empty() {
        return NumericVal(0_i64);
    }
    let inner = trimmed.strip_prefix('|').unwrap_or(trimmed);
    let inner = if inner.ends_with('|') && !inner.ends_with("\\|") {
        inner.strip_suffix('|').unwrap_or(inner)
    } else {
        inner
    };
    let bytes = inner.as_bytes();
    let mut pipes = 0_i64;
    let mut in_code = false;
    let mut idx = 0_usize;
    while let Some(&byte) = bytes.get(idx) {
        if byte == b'\\' {
            idx = idx.saturating_add(2_usize);
            continue;
        }
        if byte == b'`' {
            in_code = !in_code;
        } else if byte == b'|' && !in_code {
            pipes = pipes.saturating_add(1_i64);
        } else {
            // Non-delimiter byte inside table row cell.
        }
        idx = idx.saturating_add(1_usize);
    }
    NumericVal(pipes.saturating_add(1_i64))
}

/// Parse structural byte positions of an ATX heading line within `[line_start, line_end)`.
pub(super) fn split_atx_heading(
    source: MdSource<'_>,
    line_start: usize,
    line_end: usize,
) -> AtxParts {
    let bytes = source.0.as_bytes();
    let end = trim_trailing_newlines(source, line_start, line_end);
    let mut pos = line_start;
    while pos < end && bytes.get(pos) == Some(&b' ') {
        pos += 1_usize;
    }
    let open_start = pos;
    while pos < end && bytes.get(pos) == Some(&b'#') {
        pos += 1_usize;
    }
    let open_end = pos;

    let mut tail = end;
    while tail > open_end && matches!(bytes.get(tail.saturating_sub(1_usize)), Some(b' ' | b'\t')) {
        tail -= 1_usize;
    }
    let mut hash_scan = tail;
    while hash_scan > open_end && bytes.get(hash_scan.saturating_sub(1_usize)) == Some(&b'#') {
        hash_scan -= 1_usize;
    }
    let has_closing = hash_scan < tail
        && (hash_scan == open_end
            || matches!(
                bytes.get(hash_scan.saturating_sub(1_usize)),
                Some(b' ' | b'\t')
            ));

    let (raw_content_end, close_start, close_end) = if has_closing {
        (hash_scan, hash_scan, tail)
    } else {
        (tail, end, end)
    };

    let mut content_start = open_end;
    while content_start < raw_content_end && matches!(bytes.get(content_start), Some(b' ' | b'\t'))
    {
        content_start += 1_usize;
    }
    let mut content_end = raw_content_end;
    while content_end > content_start
        && matches!(
            bytes.get(content_end.saturating_sub(1_usize)),
            Some(b' ' | b'\t')
        )
    {
        content_end -= 1_usize;
    }

    AtxParts {
        open_start: SourcePos(open_start),
        open_end: SourcePos(open_end),
        content_start: SourcePos(content_start),
        content_end: SourcePos(content_end),
        close_start: SourcePos(close_start),
        close_end: SourcePos(close_end),
    }
}

/// Find the `[start, end)` of the underline line in a Setext heading span.
pub(super) fn find_setext_underline(
    source: MdSource<'_>,
    start: usize,
    end: usize,
) -> (SourcePos, SourcePos) {
    let bytes = source.0.as_bytes();
    let trimmed_end = trim_trailing_newlines(source, start, end);
    let mut line_start = trimmed_end;
    while line_start > start && bytes.get(line_start.saturating_sub(1_usize)) != Some(&b'\n') {
        line_start -= 1_usize;
    }
    let mut u_start = line_start;
    while u_start < trimmed_end && matches!(bytes.get(u_start), Some(b' ' | b'\t')) {
        u_start += 1_usize;
    }
    let mut u_end = trimmed_end;
    while u_end > u_start && matches!(bytes.get(u_end.saturating_sub(1_usize)), Some(b' ' | b'\t'))
    {
        u_end -= 1_usize;
    }
    (SourcePos(u_start), SourcePos(u_end))
}

/// Split the opening line of a fenced code block starting at `start`.
pub(super) fn split_fence_open(source: MdSource<'_>, start: usize, end: usize) -> FenceOpenParts {
    let bytes = source.0.as_bytes();
    let clamped_end = end.min(bytes.len());
    let mut line_end = start.min(clamped_end);
    while line_end < clamped_end && bytes.get(line_end) != Some(&b'\n') {
        line_end += 1_usize;
    }
    let after_open_line = if line_end < clamped_end && bytes.get(line_end) == Some(&b'\n') {
        line_end.saturating_add(1_usize)
    } else {
        line_end
    };
    let line_content_end =
        if line_end > start && bytes.get(line_end.saturating_sub(1_usize)) == Some(&b'\r') {
            line_end.saturating_sub(1_usize)
        } else {
            line_end
        };
    let mut pos = start.min(line_content_end);
    while pos < line_content_end && matches!(bytes.get(pos), Some(b' ' | b'\t')) {
        pos += 1_usize;
    }
    let fence_start = pos;
    if let Some(&fence_byte) = bytes.get(pos) {
        while pos < line_content_end && bytes.get(pos) == Some(&fence_byte) {
            pos += 1_usize;
        }
    }
    let fence_end = pos;

    let mut info_start = fence_end;
    while info_start < line_content_end && matches!(bytes.get(info_start), Some(b' ' | b'\t')) {
        info_start += 1_usize;
    }
    let mut info_end = line_content_end;
    while info_end > info_start
        && matches!(
            bytes.get(info_end.saturating_sub(1_usize)),
            Some(b' ' | b'\t')
        )
    {
        info_end -= 1_usize;
    }

    FenceOpenParts {
        fence_start: SourcePos(fence_start),
        fence_end: SourcePos(fence_end),
        info_start: SourcePos(info_start),
        info_end: SourcePos(info_end),
        after_open_line: SourcePos(after_open_line),
    }
}

#[cfg(test)]
#[path = "schemas_test.rs"]
mod tests;
