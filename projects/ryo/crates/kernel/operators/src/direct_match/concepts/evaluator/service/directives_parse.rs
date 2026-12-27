//! Comment-directive grammar parsing (`same`, `next`, `prev`, `lines`, `file`, `file_any`, `disable`, `disable_span`, `disable_flat`, `enable`).

use super::super::types::{
    AuditedDirective, DirectiveCode, DirectiveMarks, DirectiveScope, DirectiveTarget,
    DisableIndent, EvalSpanKey, MarkedRange, OpenDisable, RangeSpanScope, StandaloneIndent,
};
use super::directives_scan::{self, ParsedLinesScope};
use crate::direct_match::concepts::vm_ir::search::{
    ByteCaptureMatch, CompiledByteCaptures, CompiledByteRegex, MatchedByteGroup,
};
use crate::direct_match::schema::SourceBytes;
use crate::direct_match::schema::internal::{CaptureGroupSlot, DirectiveGroups};
use rustc_hash::{FxHashMap, FxHashSet};
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_stream::schema::RawComment;
use ryo_language::{ByteSpan, Flag, Offset};
use ryo_table::table::types::Count;

/// Static ZST adapter selecting overlap vs. containment range semantics for block disables.
trait BlockDisableScope {
    /// Range suppression semantics recorded on the emitted `MarkedRange`.
    const SCOPE: RangeSpanScope;
}

/// Suppress any hit overlapping the disable block span.
struct OverlapDisable;

impl BlockDisableScope for OverlapDisable {
    const SCOPE: RangeSpanScope = RangeSpanScope::Overlap;
}

/// Suppress only hits fully contained inside the disable block span.
struct ContainDisable;

impl BlockDisableScope for ContainDisable {
    const SCOPE: RangeSpanScope = RangeSpanScope::Contain;
}

/// Extracted rule code list and blanket flag from one matched directive.
struct ParsedCodes<'a> {
    /// Individual rule codes listed in the directive.
    codes: Vec<DirectiveCode<'a>>,
    /// Raised when no explicit code list was matched.
    blanket: Flag,
}

/// Outcome of classifying one matched comment directive into a suppression scope.
enum DirectiveAction {
    /// Emit an audited directive with the resolved scope.
    Emit(DirectiveScope),
    /// Directive was invalid, ignored, or handled an `enable` close without emitting a scope.
    Skip,
}

/// Borrowed file context shared while classifying matched directives in `parse_directives`.
struct DirectiveParseEnv<'src, 'ctx> {
    /// Capture group indices for the active directive grammar.
    groups: DirectiveGroups,
    /// Raw file source bytes.
    src: SourceBytes<'src>,
    /// Physical line-start byte offsets.
    starts: &'ctx [Count],
    /// Sorted comments for the file.
    comments: &'ctx [RawComment],
    /// Exclusive end byte offset of the file.
    end_off: Offset,
}

/// Position and standalone classification of one matched directive comment.
struct MatchedComment<'src, 'ctx> {
    /// Comment token span and body span.
    comment: &'ctx RawComment,
    /// Zero-based physical line of the comment start.
    line: Count,
    /// Standalone indentation classification on the physical line.
    standalone: StandaloneIndent<'src>,
}

/// Close the matching open block-disable range when an `enable` directive is encountered.
fn close_enable<'a>(
    codes: &[DirectiveCode<'a>],
    comment: &RawComment,
    standalone: StandaloneIndent<'_>,
    open_stack: &mut Vec<OpenDisable<'a>>,
    out: &mut [AuditedDirective<'a>],
) {
    let key: Vec<DirectiveTarget<'a>> = codes.iter().map(|dir| dir.name).collect();
    let is_standalone = matches!(standalone, StandaloneIndent::Standalone(_));
    if let Some(pos) = open_stack.iter().rposition(|open| {
        open.key == key
            && comment.span.start <= open.implicit_end
            && (open.flat == Flag::Raised || is_standalone)
    }) {
        let opened = open_stack.remove(pos);
        if let Some(entry) = out.get_mut(opened.audit_index.0)
            && let DirectiveScope::Range(range) = &mut entry.scope
        {
            range.span.end = comment.span.start.min(opened.implicit_end);
        }
        return;
    }
    if key.is_empty() {
        open_stack.retain(|open| {
            if open.flat == Flag::Raised {
                if let Some(entry) = out.get_mut(open.audit_index.0)
                    && let DirectiveScope::Range(range) = &mut entry.scope
                {
                    range.span.end = comment.span.start;
                }
                false
            } else {
                true
            }
        });
    }
}

/// Extract individual rule codes and duplicate/audit flags from a directive capture match.
fn extract_codes<'a>(
    caps: &CompiledByteCaptures<'a>,
    entry_re: &CompiledByteRegex,
    groups: DirectiveGroups,
) -> ParsedCodes<'a> {
    let mut codes: Vec<DirectiveCode<'a>> = Vec::new();
    let blanket = if let CaptureGroupSlot::Group(list_slot) = groups.list
        && let MatchedByteGroup::Matched { bytes: list, .. } = caps.group(list_slot.0)
        && !list.is_empty()
        && let CaptureGroupSlot::Group(name_slot) = groups.name
    {
        let mut seen: FxHashSet<DirectiveTarget<'a>> = FxHashSet::default();
        for entry_cap in entry_re.captures_iter(list) {
            if let MatchedByteGroup::Matched {
                bytes: name_raw, ..
            } = entry_cap.group(name_slot.0)
            {
                let name = DirectiveTarget(name_raw);
                let dup = if seen.insert(name) {
                    Flag::Lowered
                } else {
                    Flag::Raised
                };
                let auditable = match groups.audit {
                    CaptureGroupSlot::Absent => Flag::Raised,
                    CaptureGroupSlot::Group(audit_slot) => entry_cap.has_group(audit_slot.0),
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

/// Check for a second `file_any` directive embedded after a `same`-line directive in one comment.
fn try_embedded_file_any<'a>(
    dir_re: &CompiledByteRegex,
    entry_re: &CompiledByteRegex,
    groups: DirectiveGroups,
    src: SourceBytes<'a>,
    comment: &RawComment,
    first_span: EvalSpanKey,
    out: &mut Vec<AuditedDirective<'a>>,
) -> Result<(), WalkError> {
    let CaptureGroupSlot::Group(fa_slot) = groups.file_any else {
        return Ok(());
    };
    let comment_start = directives_scan::u32_to_usize(comment.span.start.0)?;
    let body_start = directives_scan::u32_to_usize(comment.body.start.0)?;
    let body_end = directives_scan::u32_to_usize(comment.body.end.0)?;
    let leader = src.0.get(comment_start..body_start).unwrap_or(&[]);
    if leader.is_empty() {
        return Ok(());
    }
    let after = directives_scan::u32_to_usize(first_span.end.0)?;
    let Some(tail) = src.0.get(after..body_end) else {
        return Ok(());
    };
    let Some(rel) = memchr::memmem::find(tail, leader) else {
        return Ok(());
    };
    let sub_body_start = after + rel + leader.len();
    let Some(sub_body) = src.0.get(sub_body_start..body_end) else {
        return Ok(());
    };
    let ByteCaptureMatch::Matched(caps) = dir_re.captures(sub_body) else {
        return Ok(());
    };
    if caps.has_group(fa_slot.0) == Flag::Lowered {
        return Ok(());
    }
    let sub_comment = RawComment {
        span: ByteSpan {
            start: Offset(directives_scan::usize_to_u32(after + rel)?),
            end: comment.span.end,
        },
        body: ByteSpan {
            start: Offset(directives_scan::usize_to_u32(sub_body_start)?),
            end: comment.body.end,
        },
    };
    let span = directives_scan::directive_span(src, &sub_comment, &caps, groups.span);
    let parsed = extract_codes(&caps, entry_re, groups);
    out.push(AuditedDirective {
        span,
        scope: DirectiveScope::File,
        blanket: parsed.blanket,
        blanket_used: Flag::Lowered,
        codes: parsed.codes,
    });
    Ok(())
}

/// Open an indentation-scoped `disable` or `disable_span` block and return its range scope.
fn open_block_disable<'src, S>(
    env: &DirectiveParseEnv<'src, '_>,
    matched: &MatchedComment<'src, '_>,
    codes: &[DirectiveCode<'src>],
    open_stack: &mut Vec<OpenDisable<'src>>,
    audit_index: Count,
) -> DirectiveAction
where
    S: BlockDisableScope,
{
    let StandaloneIndent::Standalone(ind) = matched.standalone else {
        return DirectiveAction::Skip;
    };
    let DisableIndent::Valid(eff_ind) = directives_scan::classify_disable_indent(
        env.src,
        env.starts,
        env.comments,
        matched.line,
        ind,
    ) else {
        return DirectiveAction::Skip;
    };
    let imp_end = directives_scan::implicit_disable_end(
        env.src,
        env.starts,
        env.comments,
        matched.line,
        eff_ind,
        env.end_off,
    );
    open_stack.push(OpenDisable {
        key: codes.iter().map(|code| code.name).collect(),
        implicit_end: imp_end,
        audit_index,
        flat: Flag::Lowered,
    });
    DirectiveAction::Emit(DirectiveScope::Range(MarkedRange {
        span: EvalSpanKey {
            start: matched.comment.span.start,
            end: imp_end,
        },
        scope: S::SCOPE,
    }))
}

/// Classify a matched directive's scope and update `open_stack` for block disable/enable pairs.
fn classify_directive_scope<'src>(
    env: &DirectiveParseEnv<'src, '_>,
    caps: &CompiledByteCaptures<'_>,
    matched: &MatchedComment<'src, '_>,
    codes: &[DirectiveCode<'src>],
    open_stack: &mut Vec<OpenDisable<'src>>,
    out: &mut [AuditedDirective<'src>],
) -> Result<DirectiveAction, WalkError> {
    let has_group = |slot: CaptureGroupSlot| match slot {
        CaptureGroupSlot::Group(idx) => caps.has_group(idx.0) == Flag::Raised,
        CaptureGroupSlot::Absent => false,
    };
    let groups = env.groups;
    let scope = if has_group(groups.file) {
        let StandaloneIndent::Standalone(ind) = matched.standalone else {
            return Ok(DirectiveAction::Skip);
        };
        if !ind.0.is_empty() {
            return Ok(DirectiveAction::Skip);
        }
        DirectiveScope::File
    } else if has_group(groups.file_any) {
        if matches!(matched.standalone, StandaloneIndent::Trailing) {
            return Ok(DirectiveAction::Skip);
        }
        DirectiveScope::File
    } else if has_group(groups.same) {
        let end_line =
            directives_scan::bracket_line_end(env.src, env.starts, env.comments, matched.line);
        DirectiveScope::Lines {
            start: matched.line,
            end: end_line,
        }
    } else if has_group(groups.next) {
        let target_line = directives_scan::next_target_line(
            matched.comment,
            env.starts,
            matched.line,
            matched.standalone,
        )?;
        let end_line =
            directives_scan::bracket_line_end(env.src, env.starts, env.comments, target_line);
        DirectiveScope::Lines {
            start: target_line,
            end: end_line,
        }
    } else if has_group(groups.prev) {
        let Some(prev_line) = matched.line.0.checked_sub(1) else {
            return Ok(DirectiveAction::Skip);
        };
        DirectiveScope::Lines {
            start: Count(prev_line),
            end: Count(prev_line),
        }
    } else if let CaptureGroupSlot::Group(lines_slot) = groups.lines
        && let MatchedByteGroup::Matched {
            bytes: line_raw, ..
        } = caps.group(lines_slot.0)
    {
        match directives_scan::resolve_lines_scope(matched.line, SourceBytes(line_raw)) {
            ParsedLinesScope::Range { start, end } => DirectiveScope::Lines { start, end },
            ParsedLinesScope::Skip => return Ok(DirectiveAction::Skip),
        }
    } else if has_group(groups.disable_flat) {
        open_stack.push(OpenDisable {
            key: codes.iter().map(|code| code.name).collect(),
            implicit_end: env.end_off,
            audit_index: Count(out.len()),
            flat: Flag::Raised,
        });
        DirectiveScope::Range(MarkedRange {
            span: EvalSpanKey {
                start: matched.comment.span.end,
                end: env.end_off,
            },
            scope: RangeSpanScope::Overlap,
        })
    } else if has_group(groups.disable_span) {
        return Ok(open_block_disable::<ContainDisable>(
            env,
            matched,
            codes,
            open_stack,
            Count(out.len()),
        ));
    } else if has_group(groups.disable) {
        return Ok(open_block_disable::<OverlapDisable>(
            env,
            matched,
            codes,
            open_stack,
            Count(out.len()),
        ));
    } else {
        if has_group(groups.enable) {
            close_enable(codes, matched.comment, matched.standalone, open_stack, out);
        }
        return Ok(DirectiveAction::Skip);
    };
    Ok(DirectiveAction::Emit(scope))
}

/// Advance monotonic physical line cursor `line` to cover `comment_start`.
#[inline]
fn advance_line_cursor(starts: &[Count], line: &mut usize, comment_start: usize) {
    while starts
        .get(*line + 1)
        .is_some_and(|next| next.0 <= comment_start)
    {
        *line += 1;
    }
}

/// Insert inclusive zero-based physical line indices `[start..=end]` into `lines`.
#[inline]
fn insert_line_range(lines: &mut FxHashSet<Count>, start: Count, end: Count) {
    for line_num in start.0..=end.0 {
        lines.extend([Count(line_num)]);
    }
}

/// Record one directive's scope onto every target in `targets`.
fn record_directive_targets<'a>(
    marks: &mut FxHashMap<DirectiveTarget<'a>, DirectiveMarks>,
    targets: &[DirectiveTarget<'a>],
    scope: DirectiveScope,
    end_off: Offset,
) {
    for &target in targets {
        let entry = marks.entry(target).or_insert_with(DirectiveMarks::empty);
        match scope {
            DirectiveScope::File => {
                entry.ranges.push(MarkedRange {
                    span: EvalSpanKey {
                        start: Offset(0),
                        end: end_off,
                    },
                    scope: RangeSpanScope::Overlap,
                });
            }
            DirectiveScope::Lines { start, end } => insert_line_range(&mut entry.lines, start, end),
            DirectiveScope::Range(range) => entry.ranges.push(range),
        }
    }
}

/// Parse all comment directives in `comments` into structured `AuditedDirective` records.
pub(super) fn parse_directives<'a>(
    dir_re: &CompiledByteRegex,
    entry_re: &CompiledByteRegex,
    groups: DirectiveGroups,
    src: SourceBytes<'a>,
    starts: &[Count],
    comments: &[RawComment],
) -> Result<Vec<AuditedDirective<'a>>, WalkError> {
    let mut out: Vec<AuditedDirective<'a>> = Vec::new();
    let mut open_stack: Vec<OpenDisable<'a>> = Vec::new();
    let end_off = Offset(directives_scan::usize_to_u32(src.0.len())?);
    let env = DirectiveParseEnv {
        groups,
        src,
        starts,
        comments,
        end_off,
    };
    let mut line = 0_usize;
    for comment in comments {
        let body_start = directives_scan::u32_to_usize(comment.body.start.0)?;
        let body_end = directives_scan::u32_to_usize(comment.body.end.0)?;
        let ByteCaptureMatch::Matched(caps) =
            dir_re.captures(src.0.get(body_start..body_end).ok_or(WalkError::Library)?)
        else {
            continue;
        };
        let comment_start = directives_scan::u32_to_usize(comment.span.start.0)?;
        advance_line_cursor(starts, &mut line, comment_start);
        let line_start = starts.get(line).copied().unwrap_or(Count(0));
        let standalone =
            directives_scan::directive_standalone(src, line_start, comment, &caps, groups.span);
        let span = directives_scan::directive_span(src, comment, &caps, groups.span);
        let ParsedCodes { codes, blanket } = extract_codes(&caps, entry_re, groups);
        let is_same = match groups.same {
            CaptureGroupSlot::Group(idx) => caps.has_group(idx.0) == Flag::Raised,
            CaptureGroupSlot::Absent => false,
        };
        let matched = MatchedComment {
            comment,
            line: Count(line),
            standalone,
        };
        let DirectiveAction::Emit(scope) =
            classify_directive_scope(&env, &caps, &matched, &codes, &mut open_stack, &mut out)?
        else {
            continue;
        };
        out.push(AuditedDirective {
            span,
            scope,
            blanket,
            blanket_used: Flag::Lowered,
            codes,
        });
        if is_same && !matches!(standalone, StandaloneIndent::Trailing) {
            try_embedded_file_any(dir_re, entry_re, groups, src, comment, span, &mut out)?;
        }
    }
    Ok(out)
}

/// Parse comment directives and index them by rule target for fast non-auditing suppression.
pub(super) fn index_directives<'a>(
    dir_re: &CompiledByteRegex,
    entry_re: &CompiledByteRegex,
    groups: DirectiveGroups,
    src: SourceBytes<'a>,
    starts: &[Count],
    comments: &[RawComment],
) -> Result<FxHashMap<DirectiveTarget<'a>, DirectiveMarks>, WalkError> {
    let parsed = parse_directives(dir_re, entry_re, groups, src, starts, comments)?;
    let end_off = Offset(directives_scan::usize_to_u32(src.0.len())?);
    let mut marks: FxHashMap<DirectiveTarget<'a>, DirectiveMarks> = FxHashMap::default();
    let mut targets: Vec<DirectiveTarget<'a>> = Vec::new();
    for item in parsed {
        targets.clear();
        if item.blanket == Flag::Raised {
            targets.push(DirectiveTarget(&[]));
        } else {
            targets.extend(item.codes.iter().map(|code| code.name));
        }
        record_directive_targets(&mut marks, &targets, item.scope, end_off);
    }
    Ok(marks)
}
