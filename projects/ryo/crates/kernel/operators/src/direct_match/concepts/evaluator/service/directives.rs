//! Comment-directive suppression application, unused-directive auditing, and final finding deduplication.

use super::super::types::{
    AuditedDirective, DirectiveCode, DirectiveMarks, DirectiveScope, DirectiveTarget, EvalSpanKey,
    ExcludedKey, GovernedHit, HitKey, MarkedRange, OutState, PublishedHit, RangeSpanScope,
};
use super::directives_index::{AuditDirectiveIndex, EarliestDir};
use super::{directives_parse, extent};
use crate::direct_match::schema::internal::{
    CommentDirectiveGrammar, CompiledPolicy, DirectBoundNode,
};
use crate::direct_match::schema::{ClauseId, DirectHit, DirectProgram, NodeIdentity, SourceBytes};
use rustc_hash::{FxHashMap, FxHashSet};
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_stream::schema::RawComment;
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::{Flag, KindBits, Offset};
use ryo_table::table::types::Count;
use std::iter;

/// Outcome of the canonical shared comment-directive suppression and audit evaluation pass.
pub(super) struct AuditedDirectiveOutcome {
    /// Per-governed-hit mask aligned 1:1 with the input `governed` slice (`Flag::Raised` = publish).
    pub(super) keep_governed: Vec<Flag>,
    /// Unused/duplicate directive spans emitted as `(audit_idx, EvalSpanKey)` pairs.
    pub(super) audit_spans: Vec<(Count, EvalSpanKey)>,
}

/// Return whether two bound anchors refer to the same syntax node or token occurrence.
#[inline]
fn same_anchor<N>(lhs: DirectBoundNode<N>, rhs: DirectBoundNode<N>) -> Flag
where
    N: Eq,
{
    let equal = match (lhs, rhs) {
        (DirectBoundNode::Node(left_node), DirectBoundNode::Node(right_node)) => {
            left_node == right_node
        }
        (
            DirectBoundNode::Token {
                owner: left_owner,
                token: left_tok,
            },
            DirectBoundNode::Token {
                owner: right_owner,
                token: right_tok,
            },
        ) => {
            left_tok.span == right_tok.span
                && left_tok.kind == right_tok.kind
                && (left_tok.span.start != left_tok.span.end || left_owner == right_owner)
        }
        (DirectBoundNode::Leaf, DirectBoundNode::Leaf) => true,
        _ => false,
    };
    if equal { Flag::Raised } else { Flag::Lowered }
}

/// Return whether `range` suppresses `hit` under its overlap or containment semantics.
#[inline]
fn range_contains_hit(range: MarkedRange, hit: DirectHit) -> Flag {
    let matched = match range.scope {
        RangeSpanScope::Overlap => {
            if hit.start == hit.end {
                hit.start >= range.span.start && hit.start <= range.span.end
            } else {
                hit.start < range.span.end && range.span.start < hit.end
            }
        }
        RangeSpanScope::Contain => hit.start >= range.span.start && hit.end <= range.span.end,
    };
    if matched { Flag::Raised } else { Flag::Lowered }
}

/// Map a byte offset `pos` to its zero-based physical line index.
#[inline]
fn line_of_offset(starts: &[Count], pos: Offset) -> Count {
    let target = usize::try_from(pos.0).unwrap_or(usize::MAX);
    Count(
        starts
            .partition_point(|next| next.0 <= target)
            .saturating_sub(1),
    )
}

/// Compute the logical end line for each comment-governed hit using `tree.logical_line_end`.
fn build_logical_lines<T, N>(tree: &T, starts: &[Count], governed: &[GovernedHit<N>]) -> Vec<Count>
where
    T: SyntaxTreeServicePort,
{
    let max_hit_line = governed
        .iter()
        .map(|gov| line_of_offset(starts, gov.published.hit.start).0)
        .max()
        .unwrap_or(0);
    let mut line_map = vec![Count(0); max_hit_line + 1];
    let mut line = 0_usize;
    while line <= max_hit_line {
        let Some(&line_start) = starts.get(line) else {
            break;
        };
        let off = Offset(u32::try_from(line_start.0).unwrap_or(u32::MAX));
        let end_off = tree.logical_line_end(off);
        let end_line = line_of_offset(starts, end_off).0.max(line);
        let fill_hi = end_line.min(max_hit_line);
        if let Some(slice) = line_map.get_mut(line..=fill_hi) {
            slice.fill(Count(end_line));
        }
        line = end_line + 1;
    }
    governed
        .iter()
        .map(|gov| {
            let hit_start = gov.published.hit.start;
            let hit_line = line_of_offset(starts, hit_start);
            let direct = line_of_offset(starts, tree.logical_line_end(hit_start));
            let mapped = line_map.get(hit_line.0).copied().unwrap_or(hit_line);
            Count(hit_line.0.max(direct.0).max(mapped.0))
        })
        .collect()
}

/// Advance to the exclusive end index of a contiguous run sharing `key`.
#[inline]
fn published_run_end<N>(published: &[PublishedHit<N>], run_start: usize, key: DirectHit) -> usize {
    let mut run_end = run_start + 1;
    while published.get(run_end).is_some_and(|entry| entry.hit == key) {
        run_end += 1;
    }
    run_end
}

/// Test whether `anchor` already occurred in `prior` hits of the same key run.
#[inline]
fn anchor_seen_in<N>(prior: &[PublishedHit<N>], anchor: DirectBoundNode<N>) -> Flag
where
    N: Copy + Eq,
{
    if prior
        .iter()
        .any(|prev| same_anchor(prev.anchor, anchor) == Flag::Raised)
    {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Append anchor-deduplicated entries for one contiguous equal-key run into `deduped`.
fn dedup_published_run<N>(run: &[PublishedHit<N>], key: DirectHit, deduped: &mut Vec<DirectHit>)
where
    N: Copy + Eq,
{
    for (idx, current) in run.iter().enumerate() {
        let duplicate = run
            .get(..idx)
            .is_some_and(|prior| anchor_seen_in(prior, current.anchor) == Flag::Raised);
        if !duplicate {
            deduped.push(key);
        }
    }
}

/// Apply exclusions, earliest-span filtering, comment directives, audits, and anchor deduplication.
pub(super) fn finalize_hits<T, F>(
    tree: &T,
    program: &DirectProgram,
    src: SourceBytes<'_>,
    comments: &[RawComment],
    mut out: OutState<T::Node, F>,
) -> Result<Vec<DirectHit>, WalkError>
where
    T: SyntaxTreeServicePort,
{
    if !out.excluded.is_empty() || !out.earliest.is_empty() {
        out.governed.retain(|gov| {
            let hit = gov.published.hit;
            let hit_key = HitKey {
                rule: hit.rule,
                id: hit.id,
            };
            let span_key = EvalSpanKey {
                start: hit.start,
                end: hit.end,
            };
            !out.excluded.contains(&ExcludedKey {
                hit: hit_key,
                span: span_key,
            }) && out
                .earliest
                .get(&hit_key)
                .is_none_or(|&earliest| earliest == span_key)
        });
    }
    if !out.audits.is_empty() {
        finalize_with_audit(tree, program, src, comments, &mut out)?;
    } else if !out.governed.is_empty() {
        finalize_fast(tree, program, src, comments, &mut out)?;
    } else {
        // Neither audits nor comment-governed findings need directive scanning.
    }
    out.published.retain(|pub_hit| {
        let hit = pub_hit.hit;
        let hit_key = HitKey {
            rule: hit.rule,
            id: hit.id,
        };
        let span_key = EvalSpanKey {
            start: hit.start,
            end: hit.end,
        };
        !out.excluded.contains(&ExcludedKey {
            hit: hit_key,
            span: span_key,
        }) && out
            .earliest
            .get(&hit_key)
            .is_none_or(|&earliest| earliest == span_key)
    });
    out.published.sort_unstable_by_key(|pub_hit| {
        (
            pub_hit.hit.rule,
            pub_hit.hit.id,
            pub_hit.hit.start,
            pub_hit.hit.end,
        )
    });
    let mut deduped = Vec::with_capacity(out.published.len());
    let mut run_start = 0_usize;
    while let Some(first) = out.published.get(run_start) {
        let key = first.hit;
        let run_end = published_run_end(&out.published, run_start, key);
        if let Some(run) = out.published.get(run_start..run_end) {
            dedup_published_run(run, key, &mut deduped);
        }
        run_start = run_end;
    }
    Ok(deduped)
}

/// Test whether `mark` suppresses `hit` at `hit_line` or `hit_logical`.
#[inline]
fn mark_covers_hit(
    mark: &DirectiveMarks,
    hit: DirectHit,
    hit_line: Count,
    hit_logical: Count,
) -> Flag {
    if mark.lines.contains(&hit_line)
        || mark.lines.contains(&hit_logical)
        || mark
            .ranges
            .iter()
            .any(|&range| range_contains_hit(range, hit) == Flag::Raised)
    {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Test whether any blanket or rule-specific entry in `marks` suppresses `hit`.
#[inline]
fn marks_suppress_hit(
    marks: &FxHashMap<DirectiveTarget<'_>, DirectiveMarks>,
    rules: &[Box<str>],
    hit: DirectHit,
    hit_line: Count,
    hit_logical: Count,
) -> Flag {
    let suppressed = iter::once(DirectiveTarget(&[]))
        .chain(rules.iter().map(|rule| DirectiveTarget(rule.as_bytes())))
        .any(|target| {
            marks.get(&target).is_some_and(|mark| {
                mark_covers_hit(mark, hit, hit_line, hit_logical) == Flag::Raised
            })
        });
    if suppressed {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Classify which comment-governed hits survive directive suppression (`Flag::Raised` = publish).
pub(super) fn governed_surviving_mask<T, N>(
    tree: &T,
    program: &DirectProgram,
    src: SourceBytes<'_>,
    comments: &[RawComment],
    line_starts: &mut Vec<Count>,
    governed: &[GovernedHit<N>],
) -> Result<Vec<Flag>, WalkError>
where
    T: SyntaxTreeServicePort,
{
    let mut keep = vec![Flag::Raised; governed.len()];
    let CommentDirectiveGrammar::Active(grammar) = &program.body.comment_grammar else {
        return Ok(keep);
    };
    if comments.is_empty() || governed.is_empty() {
        return Ok(keep);
    }
    let starts = extent::ensure_lines(src, line_starts);
    let marks = directives_parse::index_directives(
        &grammar.directive,
        &grammar.entry,
        grammar.groups,
        src,
        starts,
        comments,
    )?;
    if marks.is_empty() {
        return Ok(keep);
    }
    let has_line_marks = marks.values().any(|mark| !mark.lines.is_empty());
    let logical_lines = if has_line_marks {
        build_logical_lines(tree, starts, governed)
    } else {
        Vec::new()
    };
    for (idx, gov) in governed.iter().enumerate() {
        let hit = gov.published.hit;
        let hit_line = line_of_offset(starts, hit.start);
        let hit_logical = logical_lines.get(idx).copied().unwrap_or(hit_line);
        let CompiledPolicy::Comments(rules) = &program
            .body
            .clauses
            .get(gov.clause.0)
            .ok_or(WalkError::Library)?
            .policy
        else {
            continue;
        };
        if marks_suppress_hit(&marks, rules, hit, hit_line, hit_logical) == Flag::Raised
            && let Some(slot) = keep.get_mut(idx)
        {
            *slot = Flag::Lowered;
        }
    }
    Ok(keep)
}

/// Filter comment-governed findings using indexed directive marks when no audit rule is active.
fn finalize_fast<T, F>(
    tree: &T,
    program: &DirectProgram,
    src: SourceBytes<'_>,
    comments: &[RawComment],
    out: &mut OutState<T::Node, F>,
) -> Result<(), WalkError>
where
    T: SyntaxTreeServicePort,
{
    let mask = governed_surviving_mask(
        tree,
        program,
        src,
        comments,
        &mut out.line_starts,
        &out.governed,
    )?;
    for (gov, keep) in out.governed.iter().zip(mask) {
        if keep == Flag::Raised {
            out.published.push(gov.published);
        }
    }
    Ok(())
}

/// Return whether `dir` explicitly names any rule code in `rule_set` (O(1) hash probe per code).
#[inline]
fn dir_names_rule(dir: &AuditedDirective<'_>, rule_set: &FxHashSet<&[u8]>) -> Flag {
    if dir.codes.iter().any(|code| rule_set.contains(code.name.0)) {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Return whether any file-scoped directive suppresses `rule_set`.
#[inline]
fn file_directive_suppresses(parsed: &[AuditedDirective<'_>], rule_set: &FxHashSet<&[u8]>) -> Flag {
    if parsed.iter().any(|dir| {
        dir.scope == DirectiveScope::File
            && (dir.blanket == Flag::Raised || dir_names_rule(dir, rule_set) == Flag::Raised)
    }) {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Return whether `dir` is unused or contains an unused/duplicate auditable rule code.
#[inline]
fn directive_is_unused(dir: &AuditedDirective<'_>) -> Flag {
    let unused = if dir.blanket == Flag::Raised {
        dir.blanket_used == Flag::Lowered
    } else {
        dir.codes.iter().any(|code| {
            code.auditable == Flag::Raised
                && (code.used == Flag::Lowered || code.duplicate == Flag::Raised)
        })
    };
    if unused { Flag::Raised } else { Flag::Lowered }
}

/// Append unused/duplicate directive spans for one `AuditComments` clause into `audit_spans`.
fn collect_clause_audit_spans(
    parsed: &[AuditedDirective<'_>],
    self_rules: &[Box<str>],
    audit_idx: Count,
    audit_spans: &mut Vec<(Count, EvalSpanKey)>,
) {
    let rule_set: FxHashSet<&[u8]> = self_rules.iter().map(|rule| rule.as_bytes()).collect();
    if file_directive_suppresses(parsed, &rule_set) == Flag::Raised {
        return;
    }
    for dir in parsed {
        if dir_names_rule(dir, &rule_set) == Flag::Raised {
            continue;
        }
        if directive_is_unused(dir) == Flag::Raised {
            audit_spans.push((audit_idx, dir.span));
        }
    }
}

/// Collect unused or duplicate directive spans for every requested `AuditComments` clause.
fn collect_audit_spans(
    program: &DirectProgram,
    parsed: &[AuditedDirective<'_>],
    audit_clauses: &[ClauseId],
) -> Result<Vec<(Count, EvalSpanKey)>, WalkError> {
    let mut audit_spans = Vec::new();
    for (audit_idx, &clause_id) in audit_clauses.iter().enumerate() {
        let CompiledPolicy::AuditComments(self_rules) = &program
            .body
            .clauses
            .get(clause_id.0)
            .ok_or(WalkError::Library)?
            .policy
        else {
            continue;
        };
        collect_clause_audit_spans(parsed, self_rules, Count(audit_idx), &mut audit_spans);
    }
    Ok(audit_spans)
}

/// Return whether `name` appears in a small `rules` slice.
#[inline]
fn rule_slice_contains(rules: &[Box<str>], name: &[u8]) -> Flag {
    if rules.iter().any(|rule| rule.as_bytes() == name) {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Probe whether `rule_set` contains `name` in O(1) expected time.
#[inline]
fn rule_set_has(rule_set: &FxHashSet<&[u8]>, name: &[u8]) -> Flag {
    if rule_set.contains(name) {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Mark every code in `codes` matching `rules` as used, returning `Flag::Raised` if any matched.
#[inline]
fn mark_matching_codes(codes: &mut [DirectiveCode<'_>], rules: &[Box<str>]) -> Flag {
    let mut matched = Flag::Lowered;
    if rules.len() <= 4 {
        for code in codes {
            if rule_slice_contains(rules, code.name.0) == Flag::Raised {
                code.used = Flag::Raised;
                matched = Flag::Raised;
            }
        }
    } else {
        let rule_set: FxHashSet<&[u8]> = rules.iter().map(|rule| rule.as_bytes()).collect();
        for code in codes {
            if rule_set_has(&rule_set, code.name.0) == Flag::Raised {
                code.used = Flag::Raised;
                matched = Flag::Raised;
            }
        }
    }
    matched
}

/// Apply the first matching indexed directive to `hit`, updating usage flags in `parsed`.
fn apply_indexed_directive(
    index: &AuditDirectiveIndex<'_>,
    parsed: &mut [AuditedDirective<'_>],
    rules: &[Box<str>],
    hit: DirectHit,
    hit_line: Count,
    hit_logical: Count,
) -> Flag {
    let EarliestDir::At(dir_idx) = index.find_first_match(rules, hit, hit_line, hit_logical) else {
        return Flag::Lowered;
    };
    let Some(dir) = parsed.get_mut(dir_idx.0) else {
        return Flag::Lowered;
    };
    if dir.blanket == Flag::Raised {
        dir.blanket_used = Flag::Raised;
        Flag::Raised
    } else {
        mark_matching_codes(&mut dir.codes, rules)
    }
}

/// Canonical single shared comment-directive suppression and `AuditComments` evaluator
/// consumed by BOTH ordinary evaluation (`directives.rs`) and Stage-1 extraction (`extract.rs`).
pub(super) fn evaluate_governed_and_audits<T, N>(
    tree: &T,
    program: &DirectProgram,
    src: SourceBytes<'_>,
    comments: &[RawComment],
    line_starts: &mut Vec<Count>,
    governed: &[GovernedHit<N>],
    audit_clauses: &[ClauseId],
) -> Result<AuditedDirectiveOutcome, WalkError>
where
    T: SyntaxTreeServicePort,
{
    let mut keep_governed = vec![Flag::Raised; governed.len()];
    let CommentDirectiveGrammar::Active(grammar) = &program.body.comment_grammar else {
        return Ok(AuditedDirectiveOutcome {
            keep_governed,
            audit_spans: Vec::new(),
        });
    };
    if comments.is_empty() {
        return Ok(AuditedDirectiveOutcome {
            keep_governed,
            audit_spans: Vec::new(),
        });
    }
    let starts = extent::ensure_lines(src, line_starts);
    let mut parsed = directives_parse::parse_directives(
        &grammar.directive,
        &grammar.entry,
        grammar.groups,
        src,
        starts,
        comments,
    )?;
    if !governed.is_empty() && !parsed.is_empty() {
        let index = AuditDirectiveIndex::build(&parsed);
        let has_line_dirs = parsed
            .iter()
            .any(|dir| matches!(dir.scope, DirectiveScope::Lines { .. }));
        let logical_lines = if has_line_dirs {
            build_logical_lines(tree, starts, governed)
        } else {
            Vec::new()
        };
        for (idx, gov) in governed.iter().enumerate() {
            let hit = gov.published.hit;
            let hit_line = line_of_offset(starts, hit.start);
            let hit_logical = logical_lines.get(idx).copied().unwrap_or(hit_line);
            let CompiledPolicy::Comments(rules) = &program
                .body
                .clauses
                .get(gov.clause.0)
                .ok_or(WalkError::Library)?
                .policy
            else {
                continue;
            };
            if apply_indexed_directive(&index, &mut parsed, rules, hit, hit_line, hit_logical)
                == Flag::Raised
                && let Some(slot) = keep_governed.get_mut(idx)
            {
                *slot = Flag::Lowered;
            }
        }
    }
    let audit_spans = collect_audit_spans(program, &parsed, audit_clauses)?;
    Ok(AuditedDirectiveOutcome {
        keep_governed,
        audit_spans,
    })
}

/// Filter comment-governed findings while tracking per-directive usage for unused-directive audits.
fn finalize_with_audit<T, F>(
    tree: &T,
    program: &DirectProgram,
    src: SourceBytes<'_>,
    comments: &[RawComment],
    out: &mut OutState<T::Node, F>,
) -> Result<(), WalkError>
where
    T: SyntaxTreeServicePort,
{
    let audit_clauses: Vec<ClauseId> = out.audits.iter().map(|req| req.clause).collect();
    let outcome = evaluate_governed_and_audits(
        tree,
        program,
        src,
        comments,
        &mut out.line_starts,
        &out.governed,
        &audit_clauses,
    )?;
    for (gov, keep) in out.governed.iter().zip(outcome.keep_governed) {
        if keep == Flag::Raised {
            out.published.push(gov.published);
        }
    }
    for (audit_idx, span) in outcome.audit_spans {
        let Some(req) = out.audits.get(audit_idx.0) else {
            continue;
        };
        out.published.push(PublishedHit {
            hit: DirectHit {
                rule: req.rule,
                id: NodeIdentity {
                    start: span.start,
                    end: span.end,
                    kind: KindBits(0),
                },
                start: span.start,
                end: span.end,
            },
            anchor: DirectBoundNode::Leaf,
        });
    }
    Ok(())
}
