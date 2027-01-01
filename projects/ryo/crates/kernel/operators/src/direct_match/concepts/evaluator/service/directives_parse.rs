//! Comment-directive grammar parsing (`same`, `next`, `prev`, `lines`, `file`, `file_any`, `disable`, `disable_span`, `disable_flat`, `enable`).

use super::super::schema::{
    DirectiveMarks, DisableIndent, EvalSpanKey, LineCursor, MarkedRange, MatchedComment,
    ParsedLinesScope, RangeSpanScope, RawOffsetU32, RawOffsetUsize, RuleDirectiveTarget,
    StandaloneIndent,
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
/// Initial capacity for per-directive target staging vector.
const INITIAL_TARGETS_CAP: usize = 4;

/// Construct an empty directive mark set.
fn empty_directive_marks() -> DirectiveMarks {
    DirectiveMarks {
        lines: FxHashSet::with_hasher(FxBuildHasher),
        ranges: Vec::new(),
    }
}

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
        let codes: Box<[DirectiveCode<'src>]> = self.scratch_codes.drain(..).collect();
        ParsedCodes { codes, blanket }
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
        matched: &MatchedComment<'src, '_>,
        codes: &[DirectiveCode<'src>],
        scope: RangeSpanScope,
    ) -> DirectiveAction {
        let StandaloneIndent::Standalone(ind) = matched.standalone else {
            return DirectiveAction::Skip;
        };
        let DisableIndent::Valid(eff_ind) = directives_scan::classify_disable_indent(
            self.src,
            self.starts,
            self.comments,
            matched.line,
            ind,
        ) else {
            return DirectiveAction::Skip;
        };
        let imp_end = directives_scan::implicit_disable_end(
            self.src,
            self.starts,
            self.comments,
            matched.line,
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
                start: matched.comment.span.start,
                end: imp_end,
            },
            scope,
        }))
    }

    /// Classify a matched directive's scope and update `open_stack` for block disable/enable pairs.
    fn classify_directive_scope(
        &mut self,
        caps: &CompiledByteCaptures<'_>,
        matched: &MatchedComment<'src, '_>,
        codes: &[DirectiveCode<'src>],
    ) -> Result<DirectiveAction, WalkError> {
        let has_group = |slot: CaptureGroupSlot| match slot {
            CaptureGroupSlot::Group(idx) => {
                directives_scan::capture_has_group(caps, idx) == Flag::Raised
            }
            CaptureGroupSlot::Absent => false,
        };
        let groups = self.groups;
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
            let end_line = directives_scan::bracket_line_end(
                self.src,
                self.starts,
                self.comments,
                matched.line,
            );
            DirectiveScope::Lines {
                start: matched.line,
                end: end_line,
            }
        } else if has_group(groups.next) {
            let target_line = directives_scan::next_target_line(
                matched.comment,
                self.starts,
                matched.line,
                matched.standalone,
            )?;
            let end_line = directives_scan::bracket_line_end(
                self.src,
                self.starts,
                self.comments,
                target_line,
            );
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
            } = directives_scan::capture_group(caps, lines_slot)
        {
            match directives_scan::resolve_lines_scope(matched.line, SourceBytes(line_raw)) {
                ParsedLinesScope::Range { start, end } => DirectiveScope::Lines { start, end },
                ParsedLinesScope::Skip => return Ok(DirectiveAction::Skip),
            }
        } else if has_group(groups.disable_flat) {
            self.open_stack.push(OpenDisable {
                key: codes.iter().map(|code| code.name).collect(),
                implicit_end: self.end_off,
                audit_index: Count(self.out.len()),
                flat: Flag::Raised,
            });
            DirectiveScope::Range(MarkedRange {
                span: EvalSpanKey {
                    start: matched.comment.span.end,
                    end: self.end_off,
                },
                scope: RangeSpanScope::Overlap,
            })
        } else if has_group(groups.disable_span) {
            return Ok(self.open_block_disable(matched, codes, RangeSpanScope::Contain));
        } else if has_group(groups.disable) {
            return Ok(self.open_block_disable(matched, codes, RangeSpanScope::Overlap));
        } else {
            if has_group(groups.enable) {
                self.close_enable(codes, matched.comment, matched.standalone);
            }
            return Ok(DirectiveAction::Skip);
        };
        Ok(DirectiveAction::Emit(scope))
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
        let comment_start = directives_scan::u32_to_usize(RawOffsetU32(comment.span.start.0))?.0;
        let body_start = directives_scan::u32_to_usize(RawOffsetU32(comment.body.start.0))?.0;
        let body_end = directives_scan::u32_to_usize(RawOffsetU32(comment.body.end.0))?.0;
        let leader = match self.src.0.get(comment_start..body_start) {
            Some(slice) => slice,
            None => &[],
        };
        if leader.is_empty() {
            return Ok(());
        }
        let after = directives_scan::u32_to_usize(RawOffsetU32(first_span.end.0))?.0;
        let Some(tail) = self.src.0.get(after..body_end) else {
            return Ok(());
        };
        let Some(rel) = memchr::memmem::find(tail, leader) else {
            return Ok(());
        };
        let sub_body_start = after + rel + leader.len();
        let Some(sub_body) = self.src.0.get(sub_body_start..body_end) else {
            return Ok(());
        };
        let Some(raw_caps) = self.dir_re.0.captures(sub_body) else {
            return Ok(());
        };
        let caps = CompiledByteCaptures(raw_caps);
        if directives_scan::capture_has_group(&caps, fa_slot) == Flag::Lowered {
            return Ok(());
        }
        let sub_comment = RawComment {
            span: ByteSpan {
                start: Offset(directives_scan::usize_to_u32(RawOffsetUsize(after + rel))?.0),
                end: comment.span.end,
            },
            body: ByteSpan {
                start: Offset(directives_scan::usize_to_u32(RawOffsetUsize(sub_body_start))?.0),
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
        let body_start = directives_scan::u32_to_usize(RawOffsetU32(comment.body.start.0))?.0;
        let body_end = directives_scan::u32_to_usize(RawOffsetU32(comment.body.end.0))?.0;
        let Some(raw_caps) = self.dir_re.0.captures(
            self.src
                .0
                .get(body_start..body_end)
                .ok_or(WalkError::Library)?,
        ) else {
            return Ok(());
        };
        let caps = CompiledByteCaptures(raw_caps);
        let comment_start = directives_scan::u32_to_usize(RawOffsetU32(comment.span.start.0))?.0;
        while self
            .starts
            .get(self.line.0 + 1)
            .is_some_and(|next| next.0 <= comment_start)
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
        let is_same = match self.groups.same {
            CaptureGroupSlot::Group(idx) => {
                directives_scan::capture_has_group(&caps, idx) == Flag::Raised
            }
            CaptureGroupSlot::Absent => false,
        };
        let matched = MatchedComment {
            comment,
            line: Count(self.line.0),
            standalone,
        };
        let DirectiveAction::Emit(scope) =
            self.classify_directive_scope(&caps, &matched, &codes)?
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
    let end_off = Offset(directives_scan::usize_to_u32(RawOffsetUsize(src.0.len()))?.0);
    let mut parser = DirectiveParser {
        dir_re,
        entry_re,
        groups,
        src,
        starts,
        comments,
        end_off,
        line: LineCursor(0),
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

impl<'a> DirectiveMarkTable<'a> {
    /// Record one directive's scope onto every target in `targets`.
    fn record_targets(&mut self, targets: &[RuleDirectiveTarget<'a>], scope: DirectiveScope) {
        for &target in targets {
            let entry = self
                .marks
                .entry(target)
                .or_insert_with(empty_directive_marks);
            match scope {
                DirectiveScope::File => {
                    entry.ranges.push(MarkedRange {
                        span: EvalSpanKey {
                            start: Offset(0),
                            end: self.end_off,
                        },
                        scope: RangeSpanScope::Overlap,
                    });
                }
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
    let end_off = Offset(directives_scan::usize_to_u32(RawOffsetUsize(src.0.len()))?.0);
    let mut table = DirectiveMarkTable {
        marks: FxHashMap::with_hasher(FxBuildHasher),
        end_off,
    };
    let mut targets: Vec<RuleDirectiveTarget<'a>> = Vec::with_capacity(INITIAL_TARGETS_CAP);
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
