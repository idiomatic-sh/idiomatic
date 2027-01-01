//! Source-line indentation, bracket-depth, and span scanning helpers for comment directives.

use super::super::schema::{
    AdjacentIndent, DirectiveCommentCursor, DisableIndent, EvalSpanKey, ParsedLinesScope,
    RawOffsetU32, RawOffsetUsize, StandaloneIndent,
};
use super::super::types::BracketScanner;
use crate::direct_match::concepts::program_ir::schema::CaptureGroupSlot;
use crate::direct_match::concepts::vm_ir::schema::SourceBytes;
use crate::direct_match::concepts::vm_search::schema::{CompiledByteCaptures, MatchedByteGroup};
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_stream::schema::RawComment;
use ryo_language::{Flag, Offset};
use ryo_relations::table::types::Count;
use std::cmp::Ordering;
use std::str;

/// UTF-8 byte order mark prefix stripped from the first physical line.
const UTF8_BOM: &[u8] = &[0xEF_u8, 0xBB_u8, 0xBF_u8];
/// Line-feed suffix stripped from physical line slices.
const LF_SUFFIX: &[u8] = &[b'\n'];
/// Carriage-return suffix stripped from physical line slices.
const CR_SUFFIX: &[u8] = &[b'\r'];

/// Extract one optional byte capture group from `caps`.
#[inline]
pub(super) fn capture_group<'a>(
    caps: &CompiledByteCaptures<'a>,
    group: Count,
) -> MatchedByteGroup<'a> {
    match caps.0.get(group.0) {
        Some(matched) => MatchedByteGroup::Matched {
            start: matched.start(),
            end: matched.end(),
            bytes: matched.as_bytes(),
        },
        None => MatchedByteGroup::Absent,
    }
}

/// Return `Flag::Raised` iff capture group `group` participated in `caps`.
#[inline]
pub(super) fn capture_has_group(caps: &CompiledByteCaptures<'_>, group: Count) -> Flag {
    if caps.0.get(group.0).is_some() {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Convert a `u32` byte offset into `usize` or return `WalkError::Library`.
#[inline]
pub(super) fn u32_to_usize(val: RawOffsetU32) -> Result<RawOffsetUsize, WalkError> {
    let Ok(converted) = usize::try_from(val.0) else {
        return Err(WalkError::Library);
    };
    Ok(RawOffsetUsize(converted))
}

/// Convert a `usize` byte offset into `u32` or return `WalkError::Library`.
#[inline]
pub(super) fn usize_to_u32(val: RawOffsetUsize) -> Result<RawOffsetU32, WalkError> {
    let Ok(converted) = u32::try_from(val.0) else {
        return Err(WalkError::Library);
    };
    Ok(RawOffsetU32(converted))
}

/// Convert a `u32` byte offset into `usize`, returning `usize::MAX` if wider than `usize`.
#[inline]
fn offset_to_usize_sat(off: Offset) -> RawOffsetUsize {
    match usize::try_from(off.0) {
        Ok(val) => RawOffsetUsize(val),
        Err(_) => RawOffsetUsize(usize::MAX),
    }
}

/// Convert a `usize` byte offset into `Offset`, clamping to `fallback` if wider than `u32`.
#[inline]
fn usize_to_offset_or(val: RawOffsetUsize, fallback: Offset) -> Offset {
    match u32::try_from(val.0) {
        Ok(raw) => Offset(raw),
        Err(_) => fallback,
    }
}

/// Return the byte length of `bytes` after trimming trailing horizontal whitespace.
#[inline]
pub(super) fn trim_horiz_ws_len(bytes: SourceBytes<'_>) -> Count {
    if let Ok(text) = str::from_utf8(bytes.0) {
        let mut end = text.len();
        for ch in text.chars().rev() {
            if ch.is_whitespace() && ch != '\r' && ch != '\n' {
                end -= ch.len_utf8();
            } else {
                break;
            }
        }
        Count(end)
    } else {
        let mut end = bytes.0.len();
        while end > 0
            && bytes
                .0
                .get(end - 1)
                .is_some_and(|byte| matches!(byte, b' ' | b'\t' | b'\x0c'))
        {
            end -= 1;
        }
        Count(end)
    }
}

/// Classify whether `comment` and its matched directive sit standalone on a physical line.
#[inline]
pub(super) fn directive_standalone<'a>(
    src: SourceBytes<'a>,
    line_start: Count,
    comment: &RawComment,
    caps: &CompiledByteCaptures<'_>,
    span_slot: CaptureGroupSlot,
) -> StandaloneIndent<'a> {
    let comment_start = offset_to_usize_sat(comment.span.start).0;
    let Some(mut prefix) = src.0.get(line_start.0..comment_start) else {
        return StandaloneIndent::Trailing;
    };
    if line_start.0 == 0
        && let Some(stripped) = prefix.strip_prefix(UTF8_BOM)
    {
        prefix = stripped;
    }
    if !prefix
        .iter()
        .all(|&byte| matches!(byte, b' ' | b'\t' | b'\x0c'))
    {
        return StandaloneIndent::Trailing;
    }
    if let CaptureGroupSlot::Group(slot) = span_slot
        && let MatchedByteGroup::Matched { start, .. } = capture_group(caps, slot)
    {
        let body_start = offset_to_usize_sat(comment.body.start).0;
        let before = match src.0.get(body_start..body_start.saturating_add(start)) {
            Some(slice) => slice,
            None => &[],
        };
        if trim_horiz_ws_len(SourceBytes(before)).0 != 0 {
            return StandaloneIndent::OwnLineEmbedded;
        }
    }
    StandaloneIndent::Standalone(SourceBytes(prefix))
}

/// Slice the raw bytes of physical `line` without trailing CR/LF characters.
#[inline]
fn line_raw_slice<'a>(src: SourceBytes<'a>, starts: &[Count], line: Count) -> SourceBytes<'a> {
    let lo = match starts.get(line.0) {
        Some(entry) => entry.0,
        None => src.0.len(),
    };
    let hi = match starts.get(line.0 + 1) {
        Some(entry) => entry.0,
        None => src.0.len(),
    };
    let raw = match src.0.get(lo..hi) {
        Some(slice) => slice,
        None => &[],
    };
    let without_lf = match raw.strip_suffix(LF_SUFFIX) {
        Some(rest) => rest,
        None => raw,
    };
    let without_cr = match without_lf.strip_suffix(CR_SUFFIX) {
        Some(rest) => rest,
        None => without_lf,
    };
    SourceBytes(without_cr)
}

/// Return the leading horizontal indentation prefix of `line_bytes`.
#[inline]
fn leading_indent(line_bytes: SourceBytes<'_>) -> SourceBytes<'_> {
    let len = line_bytes
        .0
        .iter()
        .take_while(|&&byte| matches!(byte, b' ' | b'\t' | b'\x0c'))
        .count();
    let slice = match line_bytes.0.get(..len) {
        Some(prefix) => prefix,
        None => &[],
    };
    SourceBytes(slice)
}

/// Return whether physical `line` starts with non-comment code tokens.
#[inline]
fn is_code_line(
    starts: &[Count],
    line: Count,
    line_bytes: SourceBytes<'_>,
    comments: &[RawComment],
) -> Flag {
    let ind = leading_indent(line_bytes);
    let rest = match line_bytes.0.get(ind.0.len()..) {
        Some(tail) => tail,
        None => &[],
    };
    if rest.is_empty() {
        return Flag::Lowered;
    }
    let line_start = match starts.get(line.0) {
        Some(entry) => entry.0,
        None => 0_usize,
    };
    let first_non_ws =
        usize_to_offset_or(RawOffsetUsize(line_start + ind.0.len()), Offset(u32::MAX));
    if comments
        .binary_search_by_key(&first_non_ws, |comment| comment.span.start)
        .is_ok()
    {
        Flag::Lowered
    } else {
        Flag::Raised
    }
}

/// Validate a block-disable directive's indentation against neighboring code lines.
pub(super) fn classify_disable_indent<'a>(
    src: SourceBytes<'a>,
    starts: &[Count],
    comments: &[RawComment],
    line: Count,
    indent: SourceBytes<'a>,
) -> DisableIndent<'a> {
    if indent.0.is_empty() {
        return DisableIndent::Valid(indent);
    }
    let mut prev_ind = AdjacentIndent::Absent;
    for back in (0..line.0).rev() {
        let line_bytes = line_raw_slice(src, starts, Count(back));
        if is_code_line(starts, Count(back), line_bytes, comments) == Flag::Raised {
            prev_ind = AdjacentIndent::Indent(leading_indent(line_bytes));
            break;
        }
    }
    let mut next_ind = AdjacentIndent::Absent;
    for fwd in (line.0 + 1)..starts.len() {
        let line_bytes = line_raw_slice(src, starts, Count(fwd));
        if is_code_line(starts, Count(fwd), line_bytes, comments) == Flag::Raised {
            next_ind = AdjacentIndent::Indent(leading_indent(line_bytes));
            break;
        }
    }
    if let AdjacentIndent::Indent(prev) = prev_ind {
        let next_deeper = matches!(
            next_ind,
            AdjacentIndent::Indent(next) if next.0.len() > indent.0.len()
        );
        if prev.0.len() > indent.0.len() && next_deeper {
            return DisableIndent::Invalid;
        }
        if prev.0 == indent.0 {
            return DisableIndent::Valid(indent);
        }
        if let AdjacentIndent::Indent(next) = next_ind {
            if prev.0 == next.0 && !next.0.starts_with(indent.0) {
                return DisableIndent::Invalid;
            }
            if prev.0.len() < indent.0.len() && next.0.len() > indent.0.len() {
                return DisableIndent::Valid(prev);
            }
        }
    }
    DisableIndent::Valid(indent)
}

/// Find the implicit dedent end offset for an indentation-scoped block disable directive.
pub(super) fn implicit_disable_end(
    src: SourceBytes<'_>,
    starts: &[Count],
    comments: &[RawComment],
    line: Count,
    indent: SourceBytes<'_>,
    end_off: Offset,
) -> Offset {
    if indent.0.is_empty() {
        return end_off;
    }
    for fwd in (line.0 + 1)..starts.len() {
        let line_bytes = line_raw_slice(src, starts, Count(fwd));
        if is_code_line(starts, Count(fwd), line_bytes, comments) == Flag::Lowered {
            continue;
        }
        let ind = leading_indent(line_bytes).0;
        if ind.len() < indent.0.len() {
            let off = match starts.get(fwd) {
                Some(entry) => entry.0,
                None => src.0.len(),
            };
            return usize_to_offset_or(RawOffsetUsize(off), end_off);
        }
    }
    end_off
}

impl BracketScanner<'_> {
    /// Update parenthesis/bracket nesting depth across `[lo..hi)` while skipping comments and strings.
    fn scan_range(&mut self, lo: Count, hi: Count) {
        let (mut idx, mut quote, mut escaped) = (lo.0, 0_u8, false);
        while idx < hi.0 {
            if let Some(comment) = self.comments.get(self.comment_idx.0) {
                let comment_end = offset_to_usize_sat(comment.span.end).0;
                if comment_end <= idx {
                    self.comment_idx.0 += 1;
                    continue;
                }
                let comment_start = offset_to_usize_sat(comment.span.start).0;
                if idx >= comment_start {
                    idx = comment_end.min(hi.0);
                    quote = 0;
                    escaped = false;
                    continue;
                }
            }
            let Some(&byte) = self.src.0.get(idx) else {
                break;
            };
            if quote != 0 {
                if escaped {
                    escaped = false;
                } else if byte == b'\\' {
                    escaped = true;
                } else if byte == quote {
                    quote = 0;
                } else {
                    // Continue scanning inside the quoted literal.
                }
            } else if matches!(byte, b'\'' | b'"') {
                quote = byte;
            } else if matches!(byte, b'(' | b'[') {
                self.depth.0 += 1;
            } else if matches!(byte, b')' | b']') {
                self.depth.0 = self.depth.0.saturating_sub(1);
            } else {
                // Non-bracket code byte leaves nesting depth unchanged.
            }
            idx += 1;
        }
    }
}

/// Extend `target_line` through the closing line of any unclosed parenthesis/bracket expression.
pub(super) fn bracket_line_end(
    src: SourceBytes<'_>,
    starts: &[Count],
    comments: &[RawComment],
    target_line: Count,
) -> Count {
    let Some(&lo) = starts.get(target_line.0) else {
        return target_line;
    };
    let comment_idx =
        comments.partition_point(|comment| offset_to_usize_sat(comment.span.end).0 <= lo.0);
    let mut scanner = BracketScanner {
        src,
        comments,
        comment_idx: DirectiveCommentCursor(comment_idx),
        depth: Count(0),
    };
    let hi = match starts.get(target_line.0 + 1) {
        Some(&next) => next,
        None => Count(src.0.len()),
    };
    scanner.scan_range(lo, hi);
    if scanner.depth.0 == 0 {
        return target_line;
    }
    for line_idx in (target_line.0 + 1)..starts.len() {
        let Some(&line_lo) = starts.get(line_idx) else {
            break;
        };
        let line_hi = match starts.get(line_idx + 1) {
            Some(&next) => next,
            None => Count(src.0.len()),
        };
        scanner.scan_range(line_lo, line_hi);
        if scanner.depth.0 == 0 {
            return Count(line_idx);
        }
    }
    target_line
}

/// Compute the diagnostic span of a directive match within `comment`.
pub(super) fn directive_span(
    src: SourceBytes<'_>,
    comment: &RawComment,
    caps: &CompiledByteCaptures<'_>,
    span_slot: CaptureGroupSlot,
) -> EvalSpanKey {
    if let CaptureGroupSlot::Group(slot) = span_slot
        && let MatchedByteGroup::Matched {
            start: match_start,
            end: match_end,
            ..
        } = capture_group(caps, slot)
    {
        let start_delta = match u32::try_from(match_start) {
            Ok(val) => val,
            Err(_) => 0_u32,
        };
        let end_delta = match u32::try_from(match_end) {
            Ok(val) => val,
            Err(_) => 0_u32,
        };
        let comment_start = match usize::try_from(comment.span.start.0) {
            Ok(val) => val,
            Err(_) => 0_usize,
        };
        let body_start = match usize::try_from(comment.body.start.0) {
            Ok(val) => val,
            Err(_) => comment_start,
        };
        let leader = match src.0.get(comment_start..body_start) {
            Some(slice) => slice,
            None => &[],
        };
        let prefix = match src
            .0
            .get(body_start..body_start.saturating_add(match_start))
        {
            Some(slice) => slice,
            None => &[],
        };
        let trimmed = trim_horiz_ws_len(SourceBytes(prefix)).0;
        let start = if trimmed == 0 {
            comment.span.start
        } else if !leader.is_empty()
            && prefix
                .get(..trimmed)
                .is_some_and(|head| head.ends_with(leader))
        {
            let lead_delta = match u32::try_from(trimmed - leader.len()) {
                Ok(val) => val,
                Err(_) => start_delta,
            };
            Offset(comment.body.start.0.saturating_add(lead_delta))
        } else {
            Offset(comment.body.start.0.saturating_add(start_delta))
        };
        let end = Offset(comment.body.start.0.saturating_add(end_delta));
        return EvalSpanKey { start, end };
    }
    EvalSpanKey {
        start: comment.span.start,
        end: comment.span.end,
    }
}

/// Resolve the target line suppressed by a `next` directive on `comment`.
pub(super) fn next_target_line(
    comment: &RawComment,
    starts: &[Count],
    line: Count,
    standalone: StandaloneIndent<'_>,
) -> Result<Count, WalkError> {
    match standalone {
        StandaloneIndent::Standalone(_) => {
            let mut end_line = line.0;
            let comment_end = u32_to_usize(RawOffsetU32(
                comment
                    .span
                    .end
                    .0
                    .saturating_sub(1)
                    .max(comment.span.start.0),
            ))?
            .0;
            while starts
                .get(end_line + 1)
                .is_some_and(|next| next.0 <= comment_end)
            {
                end_line += 1;
            }
            Ok(Count(end_line + 1))
        }
        StandaloneIndent::Trailing | StandaloneIndent::OwnLineEmbedded => Ok(line),
    }
}

/// Parse a signed relative line offset argument for a `lines` directive.
pub(super) fn resolve_lines_scope(line: Count, raw: SourceBytes<'_>) -> ParsedLinesScope {
    let Ok(text) = str::from_utf8(raw.0) else {
        return ParsedLinesScope::Skip;
    };
    let Ok(delta) = text.trim().parse::<i64>() else {
        return ParsedLinesScope::Skip;
    };
    match delta.cmp(&0) {
        Ordering::Equal => ParsedLinesScope::Range {
            start: line,
            end: line,
        },
        Ordering::Greater => {
            let Ok(mag) = usize::try_from(delta) else {
                return ParsedLinesScope::Skip;
            };
            ParsedLinesScope::Range {
                start: Count(line.0 + 1),
                end: Count(line.0.saturating_add(mag)),
            }
        }
        Ordering::Less => {
            if line.0 == 0 {
                return ParsedLinesScope::Skip;
            }
            let Ok(mag) = usize::try_from(delta.unsigned_abs()) else {
                return ParsedLinesScope::Skip;
            };
            ParsedLinesScope::Range {
                start: Count(line.0.saturating_sub(mag)),
                end: Count(line.0 - 1),
            }
        }
    }
}
