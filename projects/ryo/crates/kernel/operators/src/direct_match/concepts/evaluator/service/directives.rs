//! Comment-directive suppression application, unused-directive auditing, and final finding deduplication.

use super::super::types::{
    AuditedDirective, DirectiveMarks, DirectiveScope, DirectiveTarget, EvalSpanKey, ExcludedKey,
    GovernedHit, HitKey, MarkedRange, OutState, PublishedHit, RangeSpanScope,
};
use super::directives_index::{
    AuditDirectiveIndex, CodeSlotLookup, EarliestDir, INLINE_CODE_SCAN_MAX,
};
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

/// Outcome of the canonical shared comment-directive suppression and audit evaluation pass.
pub(super) struct AuditedDirectiveOutcome {
    /// Per-governed-hit mask aligned 1:1 with the input `governed` slice (`Flag::Raised` = publish).
    pub(super) keep_governed: Vec<Flag>,
    /// Unused/duplicate directive spans emitted as `(audit_idx, EvalSpanKey)` pairs.
    pub(super) audit_spans: Vec<(Count, EvalSpanKey)>,
}

/// Test whether `anchor` already occurred in `prior` hits sharing the exact same `DirectHit` key.
#[inline]
fn anchor_seen_in<N>(prior: &[PublishedHit<N>], anchor: DirectBoundNode<N>) -> Flag
where
    N: Copy + Eq,
{
    for prev in prior {
        let equal = match (prev.anchor, anchor) {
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
        if equal {
            return Flag::Raised;
        }
    }
    Flag::Lowered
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
            let mapped = match line_map.get(hit_line.0) {
                Some(&line_end) => line_end,
                None => hit_line,
            };
            Count(hit_line.0.max(direct.0).max(mapped.0))
        })
        .collect()
}

/// Test whether `line_set` or `ranges` suppresses `hit` at `hit_line` or `hit_logical`.
#[inline]
fn mark_covers_hit(
    line_set: &FxHashSet<Count>,
    ranges: &[MarkedRange],
    hit: DirectHit,
    hit_line: Count,
    hit_logical: Count,
) -> Flag {
    if line_set.contains(&hit_line) || line_set.contains(&hit_logical) {
        return Flag::Raised;
    }
    for &range in ranges {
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
        if matched {
            return Flag::Raised;
        }
    }
    Flag::Lowered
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
    if let Some(mark) = marks.get(&DirectiveTarget(&[]))
        && mark_covers_hit(&mark.lines, &mark.ranges, hit, hit_line, hit_logical) == Flag::Raised
    {
        return Flag::Raised;
    }
    for rule in rules {
        if let Some(mark) = marks.get(&DirectiveTarget(rule.as_bytes()))
            && mark_covers_hit(&mark.lines, &mark.ranges, hit, hit_line, hit_logical)
                == Flag::Raised
        {
            return Flag::Raised;
        }
    }
    Flag::Lowered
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
        let hit_logical = match logical_lines.get(idx) {
            Some(&logical) => logical,
            None => hit_line,
        };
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

/// Return whether `dir` explicitly names any rule code in `rule_set` (O(1) hash probe per code).
#[inline]
fn dir_names_rule(dir: &AuditedDirective<'_>, rule_set: &FxHashSet<&[u8]>) -> Flag {
    for code in &dir.codes {
        if rule_set.contains(code.name.0) {
            return Flag::Raised;
        }
    }
    Flag::Lowered
}

/// Return whether `dir` is unused or contains an unused/duplicate auditable rule code.
#[inline]
fn directive_is_unused(dir: &AuditedDirective<'_>) -> Flag {
    if dir.blanket == Flag::Raised {
        return if dir.blanket_used == Flag::Lowered {
            Flag::Raised
        } else {
            Flag::Lowered
        };
    }
    for code in &dir.codes {
        if code.auditable == Flag::Raised
            && (code.used == Flag::Lowered || code.duplicate == Flag::Raised)
        {
            return Flag::Raised;
        }
    }
    Flag::Lowered
}

/// Reusable collector for unused/duplicate directive spans across `AuditComments` clauses.
struct AuditSpanCollector<'a> {
    /// Reusable set of self-rule names for the active `AuditComments` clause.
    rule_set: FxHashSet<&'a [u8]>,
    /// Emitted `(audit_idx, span)` pairs.
    spans: Vec<(Count, EvalSpanKey)>,
}

impl<'a> AuditSpanCollector<'a> {
    /// Append unused/duplicate directive spans for one `AuditComments` clause.
    fn collect_clause(
        &mut self,
        parsed: &[AuditedDirective<'_>],
        self_rules: &'a [Box<str>],
        audit_idx: Count,
    ) {
        const RULE_SET_RETAIN_CAP: usize = 64;
        self.rule_set.clear();
        if self.rule_set.capacity() > RULE_SET_RETAIN_CAP {
            self.rule_set.shrink_to(RULE_SET_RETAIN_CAP);
        }
        self.rule_set
            .extend(self_rules.iter().map(|rule| rule.as_bytes()));
        for dir in parsed {
            if dir.scope == DirectiveScope::File
                && (dir.blanket == Flag::Raised
                    || dir_names_rule(dir, &self.rule_set) == Flag::Raised)
            {
                return;
            }
        }
        for dir in parsed {
            if dir_names_rule(dir, &self.rule_set) == Flag::Raised {
                continue;
            }
            if directive_is_unused(dir) == Flag::Raised {
                self.spans.push((audit_idx, dir.span));
            }
        }
    }
}

/// Check whether `code` matches any rule name in `rules` (only invoked for `<= 4` directive codes).
#[inline]
fn code_matches_rules(code: DirectiveTarget<'_>, rules: &[Box<str>]) -> Flag {
    for rule in rules {
        if rule.as_bytes() == code.0 {
            return Flag::Raised;
        }
    }
    Flag::Lowered
}

/// Mutable usage tracker over parsed directives during indexed hit matching.
struct DirectiveUsageTracker<'a> {
    /// Parsed directives whose usage flags are marked as hits are suppressed.
    parsed: Vec<AuditedDirective<'a>>,
}

impl DirectiveUsageTracker<'_> {
    /// Apply the first matching indexed directive to `hit`, marking matched codes in O(|rules|).
    fn apply_indexed(
        &mut self,
        index: &AuditDirectiveIndex<'_>,
        rules: &[Box<str>],
        hit: DirectHit,
        hit_line: Count,
        hit_logical: Count,
    ) -> Flag {
        let EarliestDir::At(dir_idx) = index.find_first_match(rules, hit, hit_line, hit_logical)
        else {
            return Flag::Lowered;
        };
        let Some(dir) = self.parsed.get_mut(dir_idx.0) else {
            return Flag::Lowered;
        };
        if dir.blanket == Flag::Raised {
            dir.blanket_used = Flag::Raised;
            Flag::Raised
        } else if dir.codes.len() <= INLINE_CODE_SCAN_MAX {
            let mut matched = Flag::Lowered;
            for code in &mut dir.codes {
                if code_matches_rules(code.name, rules) == Flag::Raised {
                    code.used = Flag::Raised;
                    matched = Flag::Raised;
                }
            }
            matched
        } else {
            let mut matched = Flag::Lowered;
            for rule in rules {
                if let CodeSlotLookup::At(code_idx) =
                    index.code_slot(dir_idx, DirectiveTarget(rule.as_bytes()))
                    && let Some(code) = dir.codes.get_mut(code_idx.0)
                {
                    code.used = Flag::Raised;
                    matched = Flag::Raised;
                }
            }
            matched
        }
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
    let parsed = directives_parse::parse_directives(
        &grammar.directive,
        &grammar.entry,
        grammar.groups,
        src,
        starts,
        comments,
    )?;
    let mut tracker = DirectiveUsageTracker { parsed };
    if !governed.is_empty() && !tracker.parsed.is_empty() {
        let index = AuditDirectiveIndex::build(&tracker.parsed);
        let has_line_dirs = tracker
            .parsed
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
            let hit_logical = match logical_lines.get(idx) {
                Some(&logical) => logical,
                None => hit_line,
            };
            let CompiledPolicy::Comments(rules) = &program
                .body
                .clauses
                .get(gov.clause.0)
                .ok_or(WalkError::Library)?
                .policy
            else {
                continue;
            };
            if tracker.apply_indexed(&index, rules, hit, hit_line, hit_logical) == Flag::Raised
                && let Some(slot) = keep_governed.get_mut(idx)
            {
                *slot = Flag::Lowered;
            }
        }
    }
    let mut collector = AuditSpanCollector {
        rule_set: FxHashSet::default(),
        spans: Vec::new(),
    };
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
        collector.collect_clause(&tracker.parsed, self_rules, Count(audit_idx));
    }
    Ok(AuditedDirectiveOutcome {
        keep_governed,
        audit_spans: collector.spans,
    })
}

/// Return whether `hit` survives exclusion and earliest-span filters.
#[inline]
fn hit_survives_filters(
    hit: DirectHit,
    excluded: &FxHashSet<ExcludedKey>,
    earliest: &FxHashMap<HitKey, EvalSpanKey>,
) -> Flag {
    let hit_key = HitKey {
        rule: hit.rule,
        id: hit.id,
    };
    let span_key = EvalSpanKey {
        start: hit.start,
        end: hit.end,
    };
    let allowed = !excluded.contains(&ExcludedKey {
        hit: hit_key,
        span: span_key,
    }) && earliest
        .get(&hit_key)
        .is_none_or(|&first| first == span_key);
    if allowed { Flag::Raised } else { Flag::Lowered }
}

/// Deduplicate a sorted slice of `PublishedHit`s by structural anchor identity within equal-key runs.
fn dedup_sorted_published<N>(published: &[PublishedHit<N>]) -> Vec<DirectHit>
where
    N: Copy + Eq,
{
    let mut deduped = Vec::with_capacity(published.len());
    let mut run_start = 0_usize;
    for (idx, current) in published.iter().enumerate() {
        if published
            .get(run_start)
            .is_some_and(|first| first.hit != current.hit)
        {
            run_start = idx;
        }
        let duplicate = published
            .get(run_start..idx)
            .is_some_and(|prior| anchor_seen_in(prior, current.anchor) == Flag::Raised);
        if !duplicate {
            deduped.push(current.hit);
        }
    }
    deduped
}

/// Apply exclusions, earliest-span filtering, comment directives, audits, and anchor deduplication.
pub(super) fn finalize_hits<T, F>(
    tree: &T,
    program: &DirectProgram,
    src: SourceBytes<'_>,
    comments: &[RawComment],
    line_starts: &mut Vec<Count>,
    mut out: OutState<T::Node, F>,
) -> Result<Vec<DirectHit>, WalkError>
where
    T: SyntaxTreeServicePort,
{
    if !out.excluded.is_empty() || !out.earliest.is_empty() {
        out.governed.retain(|gov| {
            hit_survives_filters(gov.published.hit, &out.excluded, &out.earliest) == Flag::Raised
        });
    }
    if !out.audits.is_empty() {
        let audit_clauses: Vec<ClauseId> = out.audits.iter().map(|req| req.clause).collect();
        let outcome = evaluate_governed_and_audits(
            tree,
            program,
            src,
            comments,
            line_starts,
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
    } else if !out.governed.is_empty() {
        let mask =
            governed_surviving_mask(tree, program, src, comments, line_starts, &out.governed)?;
        for (gov, keep) in out.governed.iter().zip(mask) {
            if keep == Flag::Raised {
                out.published.push(gov.published);
            }
        }
    } else {
        // Neither audits nor comment-governed findings need directive scanning.
    }
    out.published.retain(|pub_hit| {
        hit_survives_filters(pub_hit.hit, &out.excluded, &out.earliest) == Flag::Raised
    });
    out.published.sort_unstable_by_key(|pub_hit| {
        (
            pub_hit.hit.rule,
            pub_hit.hit.id,
            pub_hit.hit.start,
            pub_hit.hit.end,
        )
    });
    Ok(dedup_sorted_published(&out.published))
}
