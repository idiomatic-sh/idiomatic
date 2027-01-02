//! Source-line indentation, bracket-depth, and span scanning helpers for comment directives.

use super::super::schema::{DisableIndent, EvalSpanKey, ParsedLinesScope, StandaloneIndent};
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

/// Convert an `Offset` into `Count` or return `WalkError::Library`.
#[inline]
pub(super) fn offset_to_count(off: Offset) -> Result<Count, WalkError> {
    let Ok(val) = usize::try_from(off.0) else {
        return Err(WalkError::Library);
    };
    Ok(Count(val))
}

/// Convert a `Count` into `Offset` or return `WalkError::Library`.
#[inline]
pub(super) fn count_to_offset(val: Count) -> Result<Offset, WalkError> {
    let Ok(raw) = u32::try_from(val.0) else {
        return Err(WalkError::Library);
    };
    Ok(Offset(raw))
}

/// Convert an `Offset` into a saturated `usize`.
#[inline]
fn off_usize(off: Offset) -> Count {
    Count(match usize::try_from(off.0) {
        Ok(val) => val,
        Err(_) => usize::MAX,
    })
}

/// Return the byte length of `bytes` after trimming trailing horizontal whitespace.
#[inline]
fn trim_horiz_ws_len(bytes: SourceBytes<'_>) -> Count {
    if let Ok(text) = str::from_utf8(bytes.0) {
        let mut end = text.len();
        for ch in text.chars().rev() {
            if ch.is_whitespace() && ch != '\r' && ch != '\n' {
                end -= ch.len_utf8();
            } else {
                break;
            }
        }
        return Count(end);
    }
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

/// Classify whether `comment` and its matched directive sit standalone on a physical line.
#[inline]
pub(super) fn directive_standalone<'a>(
    src: SourceBytes<'a>,
    line_start: Count,
    comment: &RawComment,
    caps: &CompiledByteCaptures<'_>,
    span_slot: CaptureGroupSlot,
) -> StandaloneIndent<'a> {
    let Some(mut prefix) = src.0.get(line_start.0..off_usize(comment.span.start).0) else {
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
        let body_start = off_usize(comment.body.start).0;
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

/// Return the leading indentation of `line` iff it starts with non-comment code tokens.
#[inline]
fn code_line_indent<'a>(
    src: SourceBytes<'a>,
    starts: &[Count],
    comments: &[RawComment],
    line: Count,
) -> DisableIndent<'a> {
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
    let raw = match raw.split_last() {
        Some((&b'\n', rest)) => rest,
        _ => raw,
    };
    let raw = match raw.split_last() {
        Some((&b'\r', rest)) => rest,
        _ => raw,
    };
    let ind_len = raw
        .iter()
        .take_while(|&&byte| matches!(byte, b' ' | b'\t' | b'\x0c'))
        .count();
    if ind_len >= raw.len() {
        return DisableIndent::Invalid;
    }
    let first_non_ws = match u32::try_from(lo + ind_len) {
        Ok(val) => Offset(val),
        Err(_) => Offset(u32::MAX),
    };
    if comments
        .binary_search_by_key(&first_non_ws, |comment| comment.span.start)
        .is_ok()
    {
        return DisableIndent::Invalid;
    }
    match raw.get(..ind_len) {
        Some(prefix) => DisableIndent::Valid(SourceBytes(prefix)),
        None => DisableIndent::Invalid,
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
    let mut prev_ind = DisableIndent::Invalid;
    for back in (0..line.0).rev() {
        if let DisableIndent::Valid(found) = code_line_indent(src, starts, comments, Count(back)) {
            prev_ind = DisableIndent::Valid(found);
            break;
        }
    }
    let DisableIndent::Valid(prev) = prev_ind else {
        return DisableIndent::Valid(indent);
    };
    let mut next_ind = DisableIndent::Invalid;
    for fwd in (line.0 + 1)..starts.len() {
        if let DisableIndent::Valid(found) = code_line_indent(src, starts, comments, Count(fwd)) {
            next_ind = DisableIndent::Valid(found);
            break;
        }
    }
    if let DisableIndent::Valid(next) = next_ind
        && prev.0.len() > indent.0.len()
        && next.0.len() > indent.0.len()
    {
        return DisableIndent::Invalid;
    }
    if prev.0 == indent.0 {
        return DisableIndent::Valid(indent);
    }
    if let DisableIndent::Valid(next) = next_ind {
        if prev.0 == next.0 && !next.0.starts_with(indent.0) {
            return DisableIndent::Invalid;
        }
        if prev.0.len() < indent.0.len() && next.0.len() > indent.0.len() {
            return DisableIndent::Valid(prev);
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
        if let DisableIndent::Valid(ind) = code_line_indent(src, starts, comments, Count(fwd))
            && ind.0.len() < indent.0.len()
        {
            let off = match starts.get(fwd) {
                Some(entry) => entry.0,
                None => src.0.len(),
            };
            return match u32::try_from(off) {
                Ok(raw) => Offset(raw),
                Err(_) => end_off,
            };
        }
    }
    end_off
}

/// Extend `target_line` through the closing line of any unclosed parenthesis/bracket expression.
pub(super) fn bracket_line_end(
    src: SourceBytes<'_>,
    starts: &[Count],
    comments: &[RawComment],
    target_line: Count,
) -> Count {
    let Some(&start_lo) = starts.get(target_line.0) else {
        return target_line;
    };
    let mut comment_idx =
        comments.partition_point(|comment| off_usize(comment.span.end).0 <= start_lo.0);
    let mut depth = 0_usize;
    let mut quote = 0_u8;
    let mut escaped = false;
    let mut cur_line = target_line.0;
    let mut idx = start_lo.0;
    while idx < src.0.len() {
        if starts.get(cur_line + 1).is_some_and(|next| next.0 <= idx) {
            if depth == 0 {
                return Count(cur_line);
            }
            quote = 0;
            escaped = false;
            cur_line += 1;
            continue;
        }
        if let Some(comment) = comments.get(comment_idx) {
            let c_end = off_usize(comment.span.end).0;
            if c_end <= idx {
                comment_idx += 1;
                continue;
            }
            if idx >= off_usize(comment.span.start).0 {
                let line_hi = match starts.get(cur_line + 1) {
                    Some(next) => next.0,
                    None => src.0.len(),
                };
                idx = c_end.min(line_hi);
                quote = 0;
                escaped = false;
                continue;
            }
        }
        let Some(&byte) = src.0.get(idx) else {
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
                // Inside quoted string.
            }
        } else if matches!(byte, b'\'' | b'"') {
            quote = byte;
        } else if matches!(byte, b'(' | b'[') {
            depth += 1;
        } else if matches!(byte, b')' | b']') {
            depth = depth.saturating_sub(1);
        } else {
            // Non-bracket code byte.
        }
        idx += 1;
    }
    if depth == 0 {
        Count(cur_line)
    } else {
        target_line
    }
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
        let c_start = off_usize(comment.span.start).0;
        let b_start = off_usize(comment.body.start).0;
        let leader = match src.0.get(c_start..b_start) {
            Some(slice) => slice,
            None => &[],
        };
        let prefix = match src.0.get(b_start..b_start.saturating_add(match_start)) {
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
        return EvalSpanKey {
            start,
            end: Offset(comment.body.start.0.saturating_add(end_delta)),
        };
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
) -> Count {
    match standalone {
        StandaloneIndent::Standalone(_) => {
            let c_end = off_usize(Offset(
                comment
                    .span
                    .end
                    .0
                    .saturating_sub(1)
                    .max(comment.span.start.0),
            ))
            .0;
            Count(starts.partition_point(|next| next.0 <= c_end))
        }
        StandaloneIndent::Trailing | StandaloneIndent::OwnLineEmbedded => line,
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
        Ordering::Greater => match usize::try_from(delta) {
            Ok(mag) => ParsedLinesScope::Range {
                start: Count(line.0 + 1),
                end: Count(line.0.saturating_add(mag)),
            },
            Err(_) => ParsedLinesScope::Skip,
        },
        Ordering::Less => {
            if line.0 == 0 {
                return ParsedLinesScope::Skip;
            }
            match usize::try_from(delta.unsigned_abs()) {
                Ok(mag) => ParsedLinesScope::Range {
                    start: Count(line.0.saturating_sub(mag)),
                    end: Count(line.0 - 1),
                },
                Err(_) => ParsedLinesScope::Skip,
            }
        }
    }
}
