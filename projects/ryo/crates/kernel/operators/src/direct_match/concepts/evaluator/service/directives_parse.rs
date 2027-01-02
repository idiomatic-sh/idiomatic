//! Comment-directive grammar parsing (`same`, `next`, `prev`, `lines`, `file`, `file_any`, `disable`, `disable_span`, `disable_flat`, `enable`).

use super::super::schema::{
    DirectiveMarks, DisableIndent, EvalSpanKey, MarkedRange, ParsedLinesScope, RangeSpanScope,
    RuleDirectiveTarget, StandaloneIndent,
};
use super::super::types::{
    AuditedDirective, DirectiveAction, DirectiveCode, DirectiveMarkTable, DirectiveParser,
    DirectiveScope, OpenDisable, ParsedCodes,
};
use super::directives_scan;
use crate::direct_match::concepts::program_ir::schema::{CaptureGroupSlot, DirectiveGroups};
use crate::direct_match::concepts::vm_ir::schema::SourceBytes;
use crate::direct_match::concepts::vm_search::schema::{
    CompiledByteCaptures, CompiledByteRegex, MatchedByteGroup,
};
use rustc_hash::{FxBuildHasher, FxHashMap, FxHashSet};
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_stream::schema::RawComment;
use ryo_language::{ByteSpan, Flag, Offset};
use ryo_relations::table::types::Count;

/// High-water retain capacity for per-file directive parser scratch buffers.
const PARSER_SCRATCH_RETAIN_CAP: usize = 64;

impl<'src, 'ctx> DirectiveParser<'src, 'ctx> {
    /// Extract individual rule codes and duplicate/audit flags from a directive capture match.
    fn extract_codes(&mut self, caps: &CompiledByteCaptures<'src>) -> ParsedCodes<'src> {
        self.scratch_codes.clear();
        if self.scratch_codes.capacity() > PARSER_SCRATCH_RETAIN_CAP {
            self.scratch_codes.shrink_to(PARSER_SCRATCH_RETAIN_CAP);
        }
        let blanket = if let CaptureGroupSlot::Group(list_slot) = self.groups.list
            && let MatchedByteGroup::Matched { bytes: list, .. } =
                directives_scan::capture_group(caps, list_slot)
            && !list.is_empty()
            && let CaptureGroupSlot::Group(name_slot) = self.groups.name
        {
            self.seen_codes.clear();
            if self.seen_codes.capacity() > PARSER_SCRATCH_RETAIN_CAP {
                self.seen_codes.shrink_to(PARSER_SCRATCH_RETAIN_CAP);
            }
            for raw_entry_cap in self.entry_re.0.captures_iter(list) {
                let entry_cap = CompiledByteCaptures(raw_entry_cap);
                if let MatchedByteGroup::Matched {
                    bytes: name_raw, ..
                } = directives_scan::capture_group(&entry_cap, name_slot)
                {
                    let name = RuleDirectiveTarget(name_raw);
                    let dup = if self.seen_codes.insert(name) {
                        Flag::Lowered
                    } else {
                        Flag::Raised
                    };
                    let auditable = match self.groups.audit {
                        CaptureGroupSlot::Absent => Flag::Raised,
                        CaptureGroupSlot::Group(audit_slot) => {
                            directives_scan::capture_has_group(&entry_cap, audit_slot)
                        }
                    };
                    self.scratch_codes.push(DirectiveCode {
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
        ParsedCodes {
            codes: self.scratch_codes.drain(..).collect(),
            blanket,
        }
    }

    /// Close the matching open block-disable range when an `enable` directive is encountered.
    fn close_enable(
        &mut self,
        codes: &[DirectiveCode<'src>],
        comment: &RawComment,
        standalone: StandaloneIndent<'_>,
    ) {
        self.scratch_key.clear();
        if self.scratch_key.capacity() > PARSER_SCRATCH_RETAIN_CAP {
            self.scratch_key.shrink_to(PARSER_SCRATCH_RETAIN_CAP);
        }
        self.scratch_key.extend(codes.iter().map(|dir| dir.name));
        let is_standalone = matches!(standalone, StandaloneIndent::Standalone(_));
        let mut matched_pos = usize::MAX;
        for idx in (0..self.open_stack.len()).rev() {
            if let Some(open) = self.open_stack.get(idx)
                && open.key.as_ref() == self.scratch_key.as_slice()
                && comment.span.start <= open.implicit_end
                && (open.flat == Flag::Raised || is_standalone)
            {
                matched_pos = idx;
                break;
            }
        }
        if matched_pos != usize::MAX {
            let opened = self.open_stack.remove(matched_pos);
            if let Some(entry) = self.out.get_mut(opened.audit_index.0)
                && let DirectiveScope::Range(range) = &mut entry.scope
            {
                range.span.end = comment.span.start.min(opened.implicit_end);
            }
            return;
        }
        if self.scratch_key.is_empty() {
            let out = &mut self.out;
            self.open_stack.retain(|open| {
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
            if self.open_stack.capacity() > PARSER_SCRATCH_RETAIN_CAP {
                self.open_stack.shrink_to(PARSER_SCRATCH_RETAIN_CAP);
            }
        }
    }

    /// Open an indentation-scoped `disable` or `disable_span` block and return its range scope.
    fn open_block_disable(
        &mut self,
        comment: &RawComment,
        line: Count,
        standalone: StandaloneIndent<'src>,
        codes: &[DirectiveCode<'src>],
        scope: RangeSpanScope,
    ) -> DirectiveAction {
        let StandaloneIndent::Standalone(ind) = standalone else {
            return DirectiveAction::Skip;
        };
        let DisableIndent::Valid(eff_ind) = directives_scan::classify_disable_indent(
            self.src,
            self.starts,
            self.comments,
            line,
            ind,
        ) else {
            return DirectiveAction::Skip;
        };
        let imp_end = directives_scan::implicit_disable_end(
            self.src,
            self.starts,
            self.comments,
            line,
            eff_ind,
            self.end_off,
        );
        self.open_stack.push(OpenDisable {
            key: codes.iter().map(|code| code.name).collect(),
            implicit_end: imp_end,
            audit_index: Count(self.out.len()),
            flat: Flag::Lowered,
        });
        DirectiveAction::Emit(DirectiveScope::Range(MarkedRange {
            span: EvalSpanKey {
                start: comment.span.start,
                end: imp_end,
            },
            scope,
        }))
    }

    /// Classify a matched directive's scope and update `open_stack` for block disable/enable pairs.
    fn classify_directive_scope(
        &mut self,
        caps: &CompiledByteCaptures<'_>,
        comment: &RawComment,
        line: Count,
        standalone: StandaloneIndent<'src>,
        codes: &[DirectiveCode<'src>],
    ) -> DirectiveAction {
        let has = |slot: CaptureGroupSlot| matches!(slot, CaptureGroupSlot::Group(idx) if directives_scan::capture_has_group(caps, idx) == Flag::Raised);
        let groups = self.groups;
        let scope = if has(groups.file) {
            let StandaloneIndent::Standalone(ind) = standalone else {
                return DirectiveAction::Skip;
            };
            if !ind.0.is_empty() {
                return DirectiveAction::Skip;
            }
            DirectiveScope::File
        } else if has(groups.file_any) {
            if matches!(standalone, StandaloneIndent::Trailing) {
                return DirectiveAction::Skip;
            }
            DirectiveScope::File
        } else if has(groups.same) {
            DirectiveScope::Lines {
                start: line,
                end: directives_scan::bracket_line_end(self.src, self.starts, self.comments, line),
            }
        } else if has(groups.next) {
            let start = directives_scan::next_target_line(comment, self.starts, line, standalone);
            DirectiveScope::Lines {
                start,
                end: directives_scan::bracket_line_end(self.src, self.starts, self.comments, start),
            }
        } else if has(groups.prev) {
            let Some(prev) = line.0.checked_sub(1) else {
                return DirectiveAction::Skip;
            };
            DirectiveScope::Lines {
                start: Count(prev),
                end: Count(prev),
            }
        } else if let CaptureGroupSlot::Group(lines_slot) = groups.lines
            && let MatchedByteGroup::Matched { bytes: raw, .. } =
                directives_scan::capture_group(caps, lines_slot)
        {
            match directives_scan::resolve_lines_scope(line, SourceBytes(raw)) {
                ParsedLinesScope::Range { start, end } => DirectiveScope::Lines { start, end },
                ParsedLinesScope::Skip => return DirectiveAction::Skip,
            }
        } else if has(groups.disable_flat) {
            self.open_stack.push(OpenDisable {
                key: codes.iter().map(|code| code.name).collect(),
                implicit_end: self.end_off,
                audit_index: Count(self.out.len()),
                flat: Flag::Raised,
            });
            DirectiveScope::Range(MarkedRange {
                span: EvalSpanKey {
                    start: comment.span.end,
                    end: self.end_off,
                },
                scope: RangeSpanScope::Overlap,
            })
        } else if has(groups.disable_span) {
            return self.open_block_disable(
                comment,
                line,
                standalone,
                codes,
                RangeSpanScope::Contain,
            );
        } else if has(groups.disable) {
            return self.open_block_disable(
                comment,
                line,
                standalone,
                codes,
                RangeSpanScope::Overlap,
            );
        } else {
            if has(groups.enable) {
                self.close_enable(codes, comment, standalone);
            }
            return DirectiveAction::Skip;
        };
        DirectiveAction::Emit(scope)
    }

    /// Check for a second `file_any` directive embedded after a `same`-line directive in one comment.
    fn try_embedded_file_any(
        &mut self,
        comment: &RawComment,
        first_span: EvalSpanKey,
    ) -> Result<(), WalkError> {
        let CaptureGroupSlot::Group(fa_slot) = self.groups.file_any else {
            return Ok(());
        };
        let c_start = directives_scan::offset_to_count(comment.span.start)?.0;
        let b_start = directives_scan::offset_to_count(comment.body.start)?.0;
        let b_end = directives_scan::offset_to_count(comment.body.end)?.0;
        let leader = match self.src.0.get(c_start..b_start) {
            Some(slice) if !slice.is_empty() => slice,
            _ => return Ok(()),
        };
        let after = directives_scan::offset_to_count(first_span.end)?.0;
        let Some(rel) = self
            .src
            .0
            .get(after..b_end)
            .and_then(|tail| memchr::memmem::find(tail, leader))
        else {
            return Ok(());
        };
        let sub_body_start = after + rel + leader.len();
        let Some(raw_caps) = self
            .src
            .0
            .get(sub_body_start..b_end)
            .and_then(|sub_body| self.dir_re.0.captures(sub_body))
        else {
            return Ok(());
        };
        let caps = CompiledByteCaptures(raw_caps);
        if directives_scan::capture_has_group(&caps, fa_slot) == Flag::Lowered {
            return Ok(());
        }
        let sub_comment = RawComment {
            span: ByteSpan {
                start: directives_scan::count_to_offset(Count(after + rel))?,
                end: comment.span.end,
            },
            body: ByteSpan {
                start: directives_scan::count_to_offset(Count(sub_body_start))?,
                end: comment.body.end,
            },
        };
        let span = directives_scan::directive_span(self.src, &sub_comment, &caps, self.groups.span);
        let parsed = self.extract_codes(&caps);
        self.out.push(AuditedDirective {
            span,
            scope: DirectiveScope::File,
            blanket: parsed.blanket,
            blanket_used: Flag::Lowered,
            codes: parsed.codes,
        });
        Ok(())
    }

    /// Parse one comment if it matches the active directive grammar.
    fn parse_comment(&mut self, comment: &'ctx RawComment) -> Result<(), WalkError> {
        let b_start = directives_scan::offset_to_count(comment.body.start)?.0;
        let b_end = directives_scan::offset_to_count(comment.body.end)?.0;
        let Some(raw_caps) = self
            .dir_re
            .0
            .captures(self.src.0.get(b_start..b_end).ok_or(WalkError::Library)?)
        else {
            return Ok(());
        };
        let caps = CompiledByteCaptures(raw_caps);
        let c_start = directives_scan::offset_to_count(comment.span.start)?.0;
        while self
            .starts
            .get(self.line.0 + 1)
            .is_some_and(|next| next.0 <= c_start)
        {
            self.line.0 += 1;
        }
        let line_start = match self.starts.get(self.line.0) {
            Some(&start) => start,
            None => Count(0),
        };
        let standalone = directives_scan::directive_standalone(
            self.src,
            line_start,
            comment,
            &caps,
            self.groups.span,
        );
        let span = directives_scan::directive_span(self.src, comment, &caps, self.groups.span);
        let ParsedCodes { codes, blanket } = self.extract_codes(&caps);
        let is_same = matches!(
            self.groups.same,
            CaptureGroupSlot::Group(idx) if directives_scan::capture_has_group(&caps, idx) == Flag::Raised
        );
        let DirectiveAction::Emit(scope) =
            self.classify_directive_scope(&caps, comment, self.line, standalone, &codes)
        else {
            return Ok(());
        };
        self.out.push(AuditedDirective {
            span,
            scope,
            blanket,
            blanket_used: Flag::Lowered,
            codes,
        });
        if is_same && !matches!(standalone, StandaloneIndent::Trailing) {
            self.try_embedded_file_any(comment, span)?;
        }
        Ok(())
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
    let end_off = directives_scan::count_to_offset(Count(src.0.len()))?;
    let mut parser = DirectiveParser {
        dir_re,
        entry_re,
        groups,
        src,
        starts,
        comments,
        end_off,
        line: Count(0),
        open_stack: Vec::new(),
        out: Vec::new(),
        scratch_codes: Vec::new(),
        seen_codes: FxHashSet::with_hasher(FxBuildHasher),
        scratch_key: Vec::new(),
    };
    for comment in comments {
        parser.parse_comment(comment)?;
    }
    Ok(parser.out)
}

/// Construct an empty directive mark set.
fn empty_directive_marks() -> DirectiveMarks {
    DirectiveMarks {
        lines: FxHashSet::with_hasher(FxBuildHasher),
        ranges: Vec::new(),
    }
}

impl<'a> DirectiveMarkTable<'a> {
    /// Record one directive's scope onto every target in `targets`.
    fn record_targets(&mut self, targets: &[RuleDirectiveTarget<'a>], scope: DirectiveScope) {
        for &target in targets {
            let entry = self
                .marks
                .entry(target)
                .or_insert_with(empty_directive_marks);
            match scope {
                DirectiveScope::File => entry.ranges.push(MarkedRange {
                    span: EvalSpanKey {
                        start: Offset(0),
                        end: self.end_off,
                    },
                    scope: RangeSpanScope::Overlap,
                }),
                DirectiveScope::Lines { start, end } => {
                    entry.lines.extend((start.0..=end.0).map(Count));
                }
                DirectiveScope::Range(range) => entry.ranges.push(range),
            }
        }
    }
}

/// Parse comment directives and index them by rule target for fast non-auditing suppression.
pub(super) fn index_directives<'a>(
    dir_re: &CompiledByteRegex,
    entry_re: &CompiledByteRegex,
    groups: DirectiveGroups,
    src: SourceBytes<'a>,
    starts: &[Count],
    comments: &[RawComment],
) -> Result<FxHashMap<RuleDirectiveTarget<'a>, DirectiveMarks>, WalkError> {
    let parsed = parse_directives(dir_re, entry_re, groups, src, starts, comments)?;
    if parsed.is_empty() {
        return Ok(FxHashMap::with_hasher(FxBuildHasher));
    }
    let mut table = DirectiveMarkTable {
        marks: FxHashMap::with_hasher(FxBuildHasher),
        end_off: directives_scan::count_to_offset(Count(src.0.len()))?,
    };
    let mut targets: Vec<RuleDirectiveTarget<'a>> = Vec::with_capacity(4);
    for item in parsed {
        targets.clear();
        if item.blanket == Flag::Raised {
            targets.push(RuleDirectiveTarget(&[]));
        } else {
            targets.extend(item.codes.iter().map(|code| code.name));
        }
        table.record_targets(&targets, item.scope);
    }
    Ok(table.marks)
}
