//! Comment-directive grammar parsing (`same`, `next`, `prev`, `lines`, `file`, `file_any`, `disable`, `disable_span`, `disable_flat`, `enable`).

use super::super::types::{
    AuditedDirective, DirectiveCode, DirectiveMarks, DirectiveScope, DirectiveTarget,
    DisableIndent, EvalSpanKey, MarkedRange, OpenDisable, RangeMatchMode, StandaloneIndent,
};
use crate::direct_match::schema::{CaptureGroupSlot, DirectiveGroups, SourceBytes};
use regex::bytes::{Captures, Regex};
use rustc_hash::FxHashMap;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_stream::schema::RawComment;
use ryo_language::{ByteSpan, Flag, Offset};
use ryo_table::table::types::Count;
use std::str;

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
        Count(end)
    } else {
        let mut end = bytes.0.len();
        while end > 0 && matches!(bytes.0[end - 1], b' ' | b'\t' | b'\x0c') {
            end -= 1;
        }
        Count(end)
    }
}

#[inline]
fn directive_standalone<'a>(
    src: SourceBytes<'a>,
    line_start: Count,
    c: &RawComment,
    caps: &Captures<'_>,
    span_slot: CaptureGroupSlot,
) -> StandaloneIndent<'a> {
    let cs = usize::try_from(c.span.start.0).unwrap_or(usize::MAX);
    let Some(mut prefix) = src.0.get(line_start.0..cs) else {
        return StandaloneIndent::Trailing;
    };
    if line_start.0 == 0 && prefix.starts_with(b"\xEF\xBB\xBF") {
        prefix = &prefix[3..];
    }
    if !prefix.iter().all(|&b| matches!(b, b' ' | b'\t' | b'\x0c')) {
        return StandaloneIndent::Trailing;
    }
    if let CaptureGroupSlot::Group(slot) = span_slot
        && let Some(m) = caps.get(slot.0)
    {
        let bs = usize::try_from(c.body.start.0).unwrap_or(usize::MAX);
        let before = src.0.get(bs..bs.saturating_add(m.start())).unwrap_or(&[]);
        if trim_horiz_ws_len(SourceBytes(before)).0 != 0 {
            return StandaloneIndent::OwnLineEmbedded;
        }
    }
    StandaloneIndent::Standalone(SourceBytes(prefix))
}

#[inline]
fn line_raw_slice<'a>(src: SourceBytes<'a>, starts: &[Count], line: Count) -> SourceBytes<'a> {
    let lo = starts.get(line.0).map_or(src.0.len(), |c| c.0);
    let hi = starts.get(line.0 + 1).map_or(src.0.len(), |c| c.0);
    let mut slice = src.0.get(lo..hi).unwrap_or(&[]);
    while let Some(&last) = slice.last() {
        if last == b'\n' || last == b'\r' {
            slice = &slice[..slice.len() - 1];
        } else {
            break;
        }
    }
    SourceBytes(slice)
}

#[inline]
fn leading_indent<'a>(line_bytes: SourceBytes<'a>) -> SourceBytes<'a> {
    let n = line_bytes
        .0
        .iter()
        .take_while(|&&b| matches!(b, b' ' | b'\t' | b'\x0c'))
        .count();
    SourceBytes(&line_bytes.0[..n])
}

#[inline]
fn is_code_line(
    starts: &[Count],
    line: Count,
    line_bytes: SourceBytes<'_>,
    comments: &[RawComment],
) -> Flag {
    let ind = leading_indent(line_bytes);
    let rest = &line_bytes.0[ind.0.len()..];
    if rest.is_empty() {
        return Flag::Lowered;
    }
    let line_start = starts.get(line.0).map_or(0, |c| c.0);
    let first_non_ws = Offset(u32::try_from(line_start + ind.0.len()).unwrap_or(u32::MAX));
    if comments
        .binary_search_by_key(&first_non_ws, |c| c.span.start)
        .is_ok()
    {
        Flag::Lowered
    } else {
        Flag::Raised
    }
}

fn classify_disable_indent<'a>(
    src: SourceBytes<'a>,
    starts: &[Count],
    comments: &[RawComment],
    line: Count,
    indent: SourceBytes<'a>,
) -> DisableIndent<'a> {
    if indent.0.is_empty() {
        return DisableIndent::Valid(indent);
    }
    let mut prev_ind: Option<SourceBytes<'a>> = None;
    let mut back = line.0;
    while back > 0 {
        back -= 1;
        let lb = line_raw_slice(src, starts, Count(back));
        if is_code_line(starts, Count(back), lb, comments) == Flag::Raised {
            prev_ind = Some(leading_indent(lb));
            break;
        }
    }
    let mut next_ind: Option<SourceBytes<'a>> = None;
    for fwd in (line.0 + 1)..starts.len() {
        let lb = line_raw_slice(src, starts, Count(fwd));
        if is_code_line(starts, Count(fwd), lb, comments) == Flag::Raised {
            next_ind = Some(leading_indent(lb));
            break;
        }
    }
    if let Some(prev) = prev_ind {
        if prev.0.len() > indent.0.len() && next_ind.is_some_and(|n| n.0.len() > indent.0.len()) {
            return DisableIndent::Invalid;
        }
        if prev.0 == indent.0 {
            return DisableIndent::Valid(indent);
        }
        if let Some(next) = next_ind {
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

fn implicit_disable_end(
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
        let lb = line_raw_slice(src, starts, Count(fwd));
        if is_code_line(starts, Count(fwd), lb, comments) == Flag::Lowered {
            continue;
        }
        let ind = leading_indent(lb).0;
        if ind.len() < indent.0.len() {
            let off = starts.get(fwd).map_or(src.0.len(), |c| c.0);
            return Offset(u32::try_from(off).unwrap_or(end_off.0));
        }
    }
    end_off
}

fn scan_code_brackets(
    src: SourceBytes<'_>,
    comments: &[RawComment],
    lo: Count,
    hi: Count,
    depth: &mut Count,
) {
    let mut c_idx = comments
        .partition_point(|c| usize::try_from(c.span.end.0).unwrap_or(usize::MAX) <= lo.0);
    let (mut i, mut quote, mut escaped) = (lo.0, 0_u8, false);
    while i < hi.0 {
        while comments
            .get(c_idx)
            .is_some_and(|c| usize::try_from(c.span.end.0).unwrap_or(usize::MAX) <= i)
        {
            c_idx += 1;
        }
        if let Some(c) = comments.get(c_idx) {
            let cs = usize::try_from(c.span.start.0).unwrap_or(usize::MAX);
            let ce = usize::try_from(c.span.end.0).unwrap_or(usize::MAX);
            if i >= cs && i < ce {
                i = ce.min(hi.0);
                quote = 0;
                escaped = false;
                continue;
            }
        }
        let b = src.0[i];
        if quote != 0 {
            if escaped {
                escaped = false;
            } else if b == b'\\' {
                escaped = true;
            } else if b == quote {
                quote = 0;
            }
        } else if matches!(b, b'\'' | b'"') {
            quote = b;
        } else if matches!(b, b'(' | b'[') {
            depth.0 += 1;
        } else if matches!(b, b')' | b']') {
            depth.0 = depth.0.saturating_sub(1);
        }
        i += 1;
    }
}

fn bracket_line_end(
    src: SourceBytes<'_>,
    starts: &[Count],
    comments: &[RawComment],
    target_line: Count,
) -> Count {
    let Some(&lo) = starts.get(target_line.0) else {
        return target_line;
    };
    let mut depth = Count(0);
    let hi = match starts.get(target_line.0 + 1) {
        Some(&next) => next,
        None => Count(src.0.len()),
    };
    scan_code_brackets(src, comments, lo, hi, &mut depth);
    if depth.0 == 0 {
        return target_line;
    }
    for l in (target_line.0 + 1)..starts.len() {
        let l_hi = match starts.get(l + 1) {
            Some(&next) => next,
            None => Count(src.0.len()),
        };
        scan_code_brackets(src, comments, starts[l], l_hi, &mut depth);
        if depth.0 == 0 {
            return Count(l);
        }
    }
    target_line
}

fn directive_span(
    src: SourceBytes<'_>,
    c: &RawComment,
    caps: &Captures<'_>,
    span_slot: CaptureGroupSlot,
) -> EvalSpanKey {
    if let CaptureGroupSlot::Group(slot) = span_slot
        && let Some(m) = caps.get(slot.0)
    {
        let start_delta = u32::try_from(m.start()).unwrap_or(0);
        let end_delta = u32::try_from(m.end()).unwrap_or(0);
        let cs = usize::try_from(c.span.start.0).unwrap_or(0);
        let bs = usize::try_from(c.body.start.0).unwrap_or(cs);
        let leader = src.0.get(cs..bs).unwrap_or(&[]);
        let prefix = src.0.get(bs..bs.saturating_add(m.start())).unwrap_or(&[]);
        let trimmed = trim_horiz_ws_len(SourceBytes(prefix)).0;
        let start = if trimmed == 0 {
            c.span.start
        } else if !leader.is_empty() && prefix[..trimmed].ends_with(leader) {
            let lead_delta = u32::try_from(trimmed - leader.len()).unwrap_or(start_delta);
            Offset(c.body.start.0.saturating_add(lead_delta))
        } else {
            Offset(c.body.start.0.saturating_add(start_delta))
        };
        let end = Offset(c.body.start.0.saturating_add(end_delta));
        return EvalSpanKey { start, end };
    }
    EvalSpanKey {
        start: c.span.start,
        end: c.span.end,
    }
}

fn next_target_line(
    c: &RawComment,
    starts: &[Count],
    line: Count,
    standalone: StandaloneIndent<'_>,
) -> Result<Count, WalkError> {
    match standalone {
        StandaloneIndent::Standalone(_) => {
            let mut el = line.0;
            let ce = usize::try_from(c.span.end.0.saturating_sub(1).max(c.span.start.0))
                .map_err(|_| WalkError::Library)?;
            while starts.get(el + 1).is_some_and(|next| next.0 <= ce) {
                el += 1;
            }
            Ok(Count(el + 1))
        }
        StandaloneIndent::Trailing | StandaloneIndent::OwnLineEmbedded => Ok(line),
    }
}

enum ParsedLinesScope {
    Skip,
    Range { start: Count, end: Count },
}

fn resolve_lines_scope(line: Count, raw: SourceBytes<'_>) -> ParsedLinesScope {
    let Ok(text) = str::from_utf8(raw.0) else {
        return ParsedLinesScope::Skip;
    };
    let Ok(delta) = text.trim().parse::<i64>() else {
        return ParsedLinesScope::Skip;
    };
    if delta == 0 {
        ParsedLinesScope::Range {
            start: line,
            end: line,
        }
    } else if delta > 0 {
        let Ok(mag) = usize::try_from(delta) else {
            return ParsedLinesScope::Skip;
        };
        ParsedLinesScope::Range {
            start: Count(line.0 + 1),
            end: Count(line.0.saturating_add(mag)),
        }
    } else {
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

fn close_enable<'a>(
    codes: &[DirectiveCode<'a>],
    c: &RawComment,
    standalone: StandaloneIndent<'_>,
    open_stack: &mut Vec<OpenDisable<'a>>,
    out: &mut [AuditedDirective<'a>],
) {
    let key: Vec<DirectiveTarget<'a>> = codes.iter().map(|d| d.name).collect();
    let is_standalone = matches!(standalone, StandaloneIndent::Standalone(_));
    if let Some(pos) = open_stack.iter().rposition(|o| {
        o.key == key
            && c.span.start <= o.implicit_end
            && (o.flat == Flag::Raised || is_standalone)
    }) {
        let opened = open_stack.remove(pos);
        if let DirectiveScope::Range(range) = &mut out[opened.audit_index.0].scope {
            range.span.end = c.span.start.min(opened.implicit_end);
        }
        return;
    }
    if key.is_empty() {
        let mut idx = open_stack.len();
        while idx > 0 {
            idx -= 1;
            if open_stack[idx].flat == Flag::Raised {
                let opened = open_stack.remove(idx);
                if let DirectiveScope::Range(range) = &mut out[opened.audit_index.0].scope {
                    range.span.end = c.span.start;
                }
            }
        }
    }
}

struct ParsedCodes<'a> {
    codes: Vec<DirectiveCode<'a>>,
    blanket: Flag,
}

fn extract_codes<'a>(caps: &Captures<'a>, ent: &Regex, g: DirectiveGroups) -> ParsedCodes<'a> {
    let mut codes: Vec<DirectiveCode<'a>> = Vec::new();
    let blanket = if let CaptureGroupSlot::Group(li) = g.list
        && let Some(list) = caps.get(li.0)
        && !list.as_bytes().is_empty()
        && let CaptureGroupSlot::Group(ni) = g.name
    {
        for ec in ent.captures_iter(list.as_bytes()) {
            if let Some(n) = ec.get(ni.0) {
                let name = DirectiveTarget(n.as_bytes());
                let dup = if codes.iter().any(|prev| prev.name == name) {
                    Flag::Raised
                } else {
                    Flag::Lowered
                };
                let auditable = match g.audit {
                    CaptureGroupSlot::Absent => Flag::Raised,
                    CaptureGroupSlot::Group(ai) => {
                        if ec.get(ai.0).is_some() {
                            Flag::Raised
                        } else {
                            Flag::Lowered
                        }
                    }
                };
                codes.push(DirectiveCode {
                    name,
                    used: Flag::Lowered,
                    duplicate: dup,
                    auditable,
                });
            }
        }
        Flag::Lowered
    } else {
        Flag::Raised
    };
    ParsedCodes { codes, blanket }
}

fn try_embedded_file_any<'a>(
    dir: &Regex,
    ent: &Regex,
    g: DirectiveGroups,
    src: SourceBytes<'a>,
    c: &RawComment,
    first_span: EvalSpanKey,
    out: &mut Vec<AuditedDirective<'a>>,
) -> Result<(), WalkError> {
    let CaptureGroupSlot::Group(fa_slot) = g.file_any else {
        return Ok(());
    };
    let cs = usize::try_from(c.span.start.0).map_err(|_| WalkError::Library)?;
    let bs = usize::try_from(c.body.start.0).map_err(|_| WalkError::Library)?;
    let be = usize::try_from(c.body.end.0).map_err(|_| WalkError::Library)?;
    let leader = src.0.get(cs..bs).unwrap_or(&[]);
    if leader.is_empty() {
        return Ok(());
    }
    let after = usize::try_from(first_span.end.0).map_err(|_| WalkError::Library)?;
    let Some(tail) = src.0.get(after..be) else {
        return Ok(());
    };
    let Some(rel) = memchr::memmem::find(tail, leader) else {
        return Ok(());
    };
    let sub_bs = after + rel + leader.len();
    let Some(sub_body) = src.0.get(sub_bs..be) else {
        return Ok(());
    };
    let Some(caps) = dir.captures(sub_body) else {
        return Ok(());
    };
    if caps.get(fa_slot.0).is_none() {
        return Ok(());
    }
    let sub_comment = RawComment {
        span: ByteSpan {
            start: Offset(u32::try_from(after + rel).map_err(|_| WalkError::Library)?),
            end: c.span.end,
        },
        body: ByteSpan {
            start: Offset(u32::try_from(sub_bs).map_err(|_| WalkError::Library)?),
            end: c.body.end,
        },
    };
    let span = directive_span(src, &sub_comment, &caps, g.span);
    let parsed = extract_codes(&caps, ent, g);
    out.push(AuditedDirective {
        span,
        scope: DirectiveScope::File,
        blanket: parsed.blanket,
        blanket_used: Flag::Lowered,
        codes: parsed.codes,
    });
    Ok(())
}

pub(super) fn parse_directives<'a>(
    dir: &Regex,
    ent: &Regex,
    g: DirectiveGroups,
    src: SourceBytes<'a>,
    starts: &[Count],
    comments: &[RawComment],
) -> Result<Vec<AuditedDirective<'a>>, WalkError> {
    let mut out: Vec<AuditedDirective<'a>> = Vec::new();
    let mut open_stack: Vec<OpenDisable<'a>> = Vec::new();
    let end_off = Offset(u32::try_from(src.0.len()).map_err(|_| WalkError::Library)?);
    let mut line = 0_usize;
    for c in comments {
        let bs = usize::try_from(c.body.start.0).map_err(|_| WalkError::Library)?;
        let be = usize::try_from(c.body.end.0).map_err(|_| WalkError::Library)?;
        let Some(caps) = dir.captures(src.0.get(bs..be).ok_or(WalkError::Library)?) else {
            continue;
        };
        let cs = usize::try_from(c.span.start.0).map_err(|_| WalkError::Library)?;
        while starts.get(line + 1).is_some_and(|next| next.0 <= cs) {
            line += 1;
        }
        let line_start = starts.get(line).copied().unwrap_or(Count(0));
        let standalone = directive_standalone(src, line_start, c, &caps, g.span);
        let has_group = |slot: CaptureGroupSlot| match slot {
            CaptureGroupSlot::Group(x) => caps.get(x.0).is_some(),
            CaptureGroupSlot::Absent => false,
        };
        let span = directive_span(src, c, &caps, g.span);
        let ParsedCodes { codes, blanket } = extract_codes(&caps, ent, g);
        let is_same = has_group(g.same);
        let scope = if has_group(g.file) {
            let StandaloneIndent::Standalone(ind) = standalone else { continue };
            if !ind.0.is_empty() { continue; }
            DirectiveScope::File
        } else if has_group(g.file_any) {
            if matches!(standalone, StandaloneIndent::Trailing) { continue; }
            DirectiveScope::File
        } else if is_same {
            let end_line = bracket_line_end(src, starts, comments, Count(line));
            DirectiveScope::Lines { start: Count(line), end: end_line }
        } else if has_group(g.next) {
            let target_line = next_target_line(c, starts, Count(line), standalone)?;
            let end_line = bracket_line_end(src, starts, comments, target_line);
            DirectiveScope::Lines { start: target_line, end: end_line }
        } else if has_group(g.prev) {
            let Some(prev_line) = line.checked_sub(1) else { continue };
            DirectiveScope::Lines { start: Count(prev_line), end: Count(prev_line) }
        } else if let CaptureGroupSlot::Group(ls) = g.lines
            && let Some(m) = caps.get(ls.0)
        {
            match resolve_lines_scope(Count(line), SourceBytes(m.as_bytes())) {
                ParsedLinesScope::Range { start, end } => DirectiveScope::Lines { start, end },
                ParsedLinesScope::Skip => continue,
            }
        } else if has_group(g.disable_flat) {
            open_stack.push(OpenDisable {
                key: codes.iter().map(|d| d.name).collect(),
                implicit_end: end_off,
                audit_index: Count(out.len()),
                flat: Flag::Raised,
            });
            DirectiveScope::Range(MarkedRange {
                span: EvalSpanKey { start: c.span.end, end: end_off },
                mode: RangeMatchMode::Overlap,
            })
        } else if has_group(g.disable) || has_group(g.disable_span) {
            let StandaloneIndent::Standalone(ind) = standalone else { continue };
            let DisableIndent::Valid(eff_ind) =
                classify_disable_indent(src, starts, comments, Count(line), ind)
            else { continue };
            let imp_end = implicit_disable_end(src, starts, comments, Count(line), eff_ind, end_off);
            let mode = if has_group(g.disable_span) {
                RangeMatchMode::Contain
            } else {
                RangeMatchMode::Overlap
            };
            open_stack.push(OpenDisable {
                key: codes.iter().map(|d| d.name).collect(),
                implicit_end: imp_end,
                audit_index: Count(out.len()),
                flat: Flag::Lowered,
            });
            DirectiveScope::Range(MarkedRange {
                span: EvalSpanKey { start: c.span.start, end: imp_end },
                mode,
            })
        } else {
            if has_group(g.enable) {
                close_enable(&codes, c, standalone, &mut open_stack, &mut out);
            }
            continue;
        };
        out.push(AuditedDirective { span, scope, blanket, blanket_used: Flag::Lowered, codes });
        if is_same && !matches!(standalone, StandaloneIndent::Trailing) {
            try_embedded_file_any(dir, ent, g, src, c, span, &mut out)?;
        }
    }
    Ok(out)
}

pub(super) fn index_directives<'a>(
    dir: &Regex,
    ent: &Regex,
    g: DirectiveGroups,
    src: SourceBytes<'a>,
    starts: &[Count],
    comments: &[RawComment],
) -> Result<FxHashMap<DirectiveTarget<'a>, DirectiveMarks>, WalkError> {
    let parsed = parse_directives(dir, ent, g, src, starts, comments)?;
    let end_off = Offset(u32::try_from(src.0.len()).map_err(|_| WalkError::Library)?);
    let mut marks: FxHashMap<DirectiveTarget<'a>, DirectiveMarks> = FxHashMap::default();
    let mut targets: Vec<DirectiveTarget<'a>> = Vec::new();
    for item in parsed {
        targets.clear();
        if item.blanket == Flag::Raised {
            targets.push(DirectiveTarget(&[]));
        } else {
            targets.extend(item.codes.iter().map(|c| c.name));
        }
        for &t in &targets {
            let entry = marks.entry(t).or_default();
            match item.scope {
                DirectiveScope::File => {
                    entry.ranges.push(MarkedRange {
                        span: EvalSpanKey { start: Offset(0), end: end_off },
                        mode: RangeMatchMode::Overlap,
                    });
                }
                DirectiveScope::Lines { start, end } => {
                    for l in start.0..=end.0 {
                        entry.lines.extend([Count(l)]);
                    }
                }
                DirectiveScope::Range(range) => entry.ranges.push(range),
            }
        }
    }
    Ok(marks)
}
