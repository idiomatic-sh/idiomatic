//! Comment-directive suppression application, unused-directive auditing, and final finding deduplication.

use super::super::interface::EvaluatorServicePort;
use super::super::schema::{
    AuditSpanHit, AuditedDirectiveOutcome, CodeSlotLookup, DirectiveMarks, EvalSpanKey,
    ExcludedKey, GovernedHit, HitAnchor, HitKey, MarkedRange, PublishedHit, RangeSpanScope,
    RuleDirectiveTarget,
};
use super::super::types::{
    AuditDirectiveIndex, AuditSpanCollector, AuditedDirective, DirectiveScope,
    DirectiveUsageTracker, EarliestDir, OutState,
};
use super::directives_index::{self, INLINE_CODE_SCAN_MAX};
use super::{EvaluatorStreamService, directives_parse, extent};
use crate::direct_match::concepts::program_ir::schema::{CommentDirectiveGrammar, CompiledPolicy};
use crate::direct_match::concepts::vm_ir::schema::ClauseId;
use crate::direct_match::schema::{DirectHit, DirectProgram, NodeIdentity};
use rustc_hash::{FxBuildHasher, FxHashMap, FxHashSet};
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_stream::schema::RawComment;
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::{Flag, KindBits, Offset};
use ryo_relations::table::types::Count;
use std::mem;

/// High-water retain capacity for reusable audit self-rule hash sets.
const RULE_SET_RETAIN_CAP: usize = 64;

/// Test whether `anchor` already occurred in `prior` hits sharing the exact same `DirectHit` key.
#[inline]
fn anchor_seen_in<N>(prior: &[PublishedHit<N>], anchor: HitAnchor<N>) -> Flag
where
    N: Copy + Eq,
{
    for prev in prior {
        let same = match (prev.anchor, anchor) {
            (HitAnchor::Node(lhs), HitAnchor::Node(rhs)) => lhs == rhs,
            (HitAnchor::Token(lhs), HitAnchor::Token(rhs)) => {
                prev.hit.id.start != prev.hit.id.end || lhs == rhs
            }
            (HitAnchor::Leaf, HitAnchor::Leaf) => true,
            _ => false,
        };
        if same {
            return Flag::Raised;
        }
    }
    Flag::Lowered
}

/// Test whether `anchor` already occurred in `prior` governed hits sharing the exact same `DirectHit` key.
#[inline]
fn anchor_seen_in_governed<N>(prior: &[GovernedHit<N>], anchor: HitAnchor<N>) -> Flag
where
    N: Copy + Eq,
{
    for prev in prior {
        let same = match (prev.published.anchor, anchor) {
            (HitAnchor::Node(lhs), HitAnchor::Node(rhs)) => lhs == rhs,
            (HitAnchor::Token(lhs), HitAnchor::Token(rhs)) => {
                prev.published.hit.id.start != prev.published.hit.id.end || lhs == rhs
            }
            (HitAnchor::Leaf, HitAnchor::Leaf) => true,
            _ => false,
        };
        if same {
            return Flag::Raised;
        }
    }
    Flag::Lowered
}

/// Map a byte offset `pos` to its zero-based physical line index.
#[inline]
pub(super) fn line_of_offset(starts: &[Count], pos: Offset) -> Count {
    let target = match usize::try_from(pos.0) {
        Ok(val) => val,
        Err(_) => usize::MAX,
    };
    Count(
        starts
            .partition_point(|next| next.0 <= target)
            .saturating_sub(1),
    )
}

/// Convert a line-start `Count` into a clamped `Offset`.
#[inline]
pub(super) fn line_start_offset(line_start: Count) -> Offset {
    match u32::try_from(line_start.0) {
        Ok(val) => Offset(val),
        Err(_) => Offset(u32::MAX),
    }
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
pub(super) fn marks_suppress_hit(
    marks: &FxHashMap<RuleDirectiveTarget<'_>, DirectiveMarks>,
    policy: &CompiledPolicy,
    hit: DirectHit,
    hit_line: Count,
    hit_logical: Count,
) -> Flag {
    if let Some(mark) = marks.get(&RuleDirectiveTarget(&[]))
        && mark_covers_hit(&mark.lines, &mark.ranges, hit, hit_line, hit_logical) == Flag::Raised
    {
        return Flag::Raised;
    }
    if let CompiledPolicy::Comments(rules) = policy {
        for rule in rules {
            if let Some(mark) = marks.get(&RuleDirectiveTarget(rule.as_bytes()))
                && mark_covers_hit(&mark.lines, &mark.ranges, hit, hit_line, hit_logical)
                    == Flag::Raised
            {
                return Flag::Raised;
            }
        }
    }
    Flag::Lowered
}

/// Return whether `dir` explicitly names any rule code in `rule_set` (O(1) hash probe per code).
#[inline]
fn dir_names_rule(
    dir: &AuditedDirective<'_>,
    rule_set: &FxHashSet<RuleDirectiveTarget<'_>>,
) -> Flag {
    for code in &dir.codes {
        if rule_set.contains(&code.name) {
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

/// Check whether `code` matches any rule name in `policy` (only invoked for `<= 4` directive codes).
#[inline]
fn code_matches_policy(code: RuleDirectiveTarget<'_>, policy: &CompiledPolicy) -> Flag {
    if let CompiledPolicy::Comments(rules) = policy {
        for rule in rules {
            if rule.as_bytes() == code.0 {
                return Flag::Raised;
            }
        }
    }
    Flag::Lowered
}

impl<'a> AuditSpanCollector<'a> {
    /// Append unused/duplicate directive spans for one `AuditComments` clause.
    fn collect_clause(
        &mut self,
        parsed: &[AuditedDirective<'_>],
        policy: &'a CompiledPolicy,
        audit_idx: Count,
    ) {
        let CompiledPolicy::AuditComments(self_rules) = policy else {
            return;
        };
        self.rule_set.clear();
        if self.rule_set.capacity() > RULE_SET_RETAIN_CAP {
            self.rule_set.shrink_to(RULE_SET_RETAIN_CAP);
        }
        self.rule_set.extend(
            self_rules
                .iter()
                .map(|rule| RuleDirectiveTarget(rule.as_bytes())),
        );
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
                self.spans.push(AuditSpanHit {
                    audit_idx,
                    span: dir.span,
                });
            }
        }
    }
}

impl DirectiveUsageTracker<'_> {
    /// Apply the first matching indexed directive to `hit`, marking matched codes in O(|rules|).
    pub(super) fn apply_indexed(
        &mut self,
        index: &AuditDirectiveIndex<'_>,
        policy: &CompiledPolicy,
        hit: DirectHit,
        hit_line: Count,
        hit_logical: Count,
    ) -> Flag {
        let EarliestDir::At(dir_idx) = index.find_first_match(policy, hit, hit_line, hit_logical)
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
                if code_matches_policy(code.name, policy) == Flag::Raised {
                    code.used = Flag::Raised;
                    matched = Flag::Raised;
                }
            }
            matched
        } else if let CompiledPolicy::Comments(rules) = policy {
            let mut matched = Flag::Lowered;
            for rule in rules {
                if let CodeSlotLookup::At(code_idx) =
                    index.code_slot(dir_idx, RuleDirectiveTarget(rule.as_bytes()))
                    && let Some(code) = dir.codes.get_mut(code_idx.0)
                {
                    code.used = Flag::Raised;
                    matched = Flag::Raised;
                }
            }
            matched
        } else {
            Flag::Lowered
        }
    }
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

/// Collect unused/duplicate directive spans across all `audit_clauses`.
pub(super) fn collect_audit_spans(
    parsed: &[AuditedDirective<'_>],
    program: &DirectProgram,
    audit_clauses: &[ClauseId],
) -> Result<Vec<AuditSpanHit>, WalkError> {
    let mut collector = AuditSpanCollector {
        rule_set: FxHashSet::with_hasher(FxBuildHasher),
        spans: Vec::new(),
    };
    for (audit_idx, &clause_id) in audit_clauses.iter().enumerate() {
        let policy = &program
            .body
            .clauses
            .get(clause_id.0)
            .ok_or(WalkError::Library)?
            .policy;
        collector.collect_clause(parsed, policy, Count(audit_idx));
    }
    Ok(collector.spans)
}

impl<N> OutState<N>
where
    N: Copy + Eq,
{
    /// Sort and deduplicate `self.governed` in place by `(rule, id, start, end)` and anchor identity.
    pub(super) fn dedup_governed_in_place(&mut self) {
        if self.governed.len() <= 1 {
            return;
        }
        self.governed.sort_unstable_by_key(|gov| {
            (
                gov.published.hit.rule,
                gov.published.hit.id,
                gov.published.hit.start,
                gov.published.hit.end,
            )
        });
        let mut write = 0_usize;
        let mut run_start = 0_usize;
        for read in 0..self.governed.len() {
            let Some(&current) = self.governed.get(read) else {
                break;
            };
            if write > run_start
                && self
                    .governed
                    .get(run_start)
                    .is_some_and(|first| first.published.hit != current.published.hit)
            {
                run_start = write;
            }
            let duplicate = self.governed.get(run_start..write).is_some_and(|prior| {
                anchor_seen_in_governed(prior, current.published.anchor) == Flag::Raised
            });
            if !duplicate {
                if let Some(dst) = self.governed.get_mut(write) {
                    *dst = current;
                }
                write += 1;
            }
        }
        self.governed.truncate(write);
        self.governed.shrink_to(write.max(RULE_SET_RETAIN_CAP));
    }

    /// Filter `self.governed` in place against exclusions and earliest-span records.
    pub(super) fn retain_unexcluded_governed(&mut self) {
        if (!self.excluded.is_empty() || !self.earliest.is_empty()) && !self.governed.is_empty() {
            let excluded = &self.excluded;
            let earliest = &self.earliest;
            self.governed.retain(|gov| {
                hit_survives_filters(gov.published.hit, excluded, earliest) == Flag::Raised
            });
            self.governed
                .shrink_to(self.governed.len().max(RULE_SET_RETAIN_CAP));
        }
    }

    /// Merge audited directive outcomes, filter `published`, deduplicate, and return final `DirectHit`s.
    pub(super) fn finish_published(mut self) -> Vec<DirectHit> {
        if !self.excluded.is_empty() || !self.earliest.is_empty() {
            let excluded = &self.excluded;
            let earliest = &self.earliest;
            self.published.retain(|pub_hit| {
                hit_survives_filters(pub_hit.hit, excluded, earliest) == Flag::Raised
            });
            self.published
                .shrink_to(self.published.len().max(RULE_SET_RETAIN_CAP));
        }
        dedup_published_slice(&mut self.published);
        self.published
            .into_iter()
            .map(|pub_hit| pub_hit.hit)
            .collect()
    }

    /// Append surviving governed hits and audit spans from `outcome` into `self.published`.
    pub(super) fn apply_audited_outcome(&mut self, outcome: AuditedDirectiveOutcome) {
        self.published.reserve(
            self.governed
                .len()
                .saturating_add(outcome.audit_spans.len()),
        );
        for (gov, keep) in self.governed.iter().zip(outcome.keep_governed) {
            if keep == Flag::Raised {
                self.published.push(gov.published);
            }
        }
        self.governed.clear();
        self.governed.shrink_to(RULE_SET_RETAIN_CAP);
        for hit in outcome.audit_spans {
            let Some(req) = self.audits.get(hit.audit_idx.0) else {
                continue;
            };
            self.published.push(PublishedHit {
                hit: DirectHit {
                    rule: req.rule,
                    id: NodeIdentity {
                        start: hit.span.start,
                        end: hit.span.end,
                        kind: KindBits(0),
                    },
                    start: hit.span.start,
                    end: hit.span.end,
                },
                anchor: HitAnchor::Leaf,
            });
        }
    }
}

/// Sort and deduplicate `published` in place by `(rule, id, start, end)` and structural anchor identity.
pub(super) fn dedup_published_slice<N>(published: &mut Vec<PublishedHit<N>>)
where
    N: Copy + Eq,
{
    if published.len() <= 1 {
        return;
    }
    published.sort_unstable_by_key(|pub_hit| {
        (
            pub_hit.hit.rule,
            pub_hit.hit.id,
            pub_hit.hit.start,
            pub_hit.hit.end,
        )
    });
    let mut write = 0_usize;
    let mut run_start = 0_usize;
    for read in 0..published.len() {
        let Some(&current) = published.get(read) else {
            break;
        };
        if write > run_start
            && published
                .get(run_start)
                .is_some_and(|first| first.hit != current.hit)
        {
            run_start = write;
        }
        let duplicate = published
            .get(run_start..write)
            .is_some_and(|prior| anchor_seen_in(prior, current.anchor) == Flag::Raised);
        if !duplicate {
            if let Some(dst) = published.get_mut(write) {
                *dst = current;
            }
            write += 1;
        }
    }
    published.truncate(write);
}

impl<Owner, T, H> EvaluatorStreamService<'_, Owner, T, H>
where
    Owner: EvaluatorServicePort,
    T: SyntaxTreeServicePort,
{
    /// Build the per-line logical-end-line map up to `max_hit_line` using `self.tree`.
    fn build_tree_logical_line_map(
        &self,
        starts: &[Count],
        governed: &[GovernedHit<T::Node>],
    ) -> Vec<Count> {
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
            let end_off = self.tree.logical_line_end(line_start_offset(line_start));
            let end_line = line_of_offset(starts, end_off).0.max(line);
            let fill_hi = end_line.min(max_hit_line);
            if let Some(slice) = line_map.get_mut(line..=fill_hi) {
                slice.fill(Count(end_line));
            }
            line = end_line + 1;
        }
        line_map
    }

    /// Resolve the logical end line of `hit_start` using `self.tree` and `line_map`.
    #[inline]
    pub(super) fn tree_logical_line_of(
        &self,
        starts: &[Count],
        line_map: &[Count],
        hit_start: Offset,
        hit_line: Count,
    ) -> Count {
        if line_map.is_empty() {
            return hit_line;
        }
        let direct = line_of_offset(starts, self.tree.logical_line_end(hit_start));
        let mapped = match line_map.get(hit_line.0) {
            Some(&line_end) => line_end,
            None => hit_line,
        };
        Count(hit_line.0.max(direct.0).max(mapped.0))
    }

    /// Classify which comment-governed hits survive directive suppression using `self.tree`.
    pub(super) fn governed_surviving_mask_tree(
        &mut self,
        comments: &[RawComment],
        governed: &[GovernedHit<T::Node>],
    ) -> Result<Vec<Flag>, WalkError> {
        let mut keep = vec![Flag::Raised; governed.len()];
        let CommentDirectiveGrammar::Active(grammar) = &self.program.body.comment_grammar else {
            return Ok(keep);
        };
        if comments.is_empty() || governed.is_empty() {
            return Ok(keep);
        }
        extent::populate_lines(self.source, &mut self.bufs.line_starts);
        let starts = self.bufs.line_starts.as_slice();
        let marks = directives_parse::index_directives(
            &grammar.directive,
            &grammar.entry,
            grammar.groups,
            self.source,
            starts,
            comments,
        )?;
        if marks.is_empty() {
            return Ok(keep);
        }
        let has_line_marks = marks.values().any(|mark| !mark.lines.is_empty());
        let line_map = if has_line_marks {
            self.build_tree_logical_line_map(starts, governed)
        } else {
            Vec::new()
        };
        for (idx, gov) in governed.iter().enumerate() {
            let hit = gov.published.hit;
            let hit_line = line_of_offset(starts, hit.start);
            let hit_logical = self.tree_logical_line_of(starts, &line_map, hit.start, hit_line);
            let policy = &self
                .program
                .body
                .clauses
                .get(gov.clause.0)
                .ok_or(WalkError::Library)?
                .policy;
            if matches!(policy, CompiledPolicy::Comments(_))
                && marks_suppress_hit(&marks, policy, hit, hit_line, hit_logical) == Flag::Raised
                && let Some(slot) = keep.get_mut(idx)
            {
                *slot = Flag::Lowered;
            }
        }
        Ok(keep)
    }

    /// Evaluate governed directives and `AuditComments` clauses using `self.tree`.
    pub(super) fn evaluate_governed_and_audits_tree(
        &mut self,
        comments: &[RawComment],
        governed: &[GovernedHit<T::Node>],
        audit_clauses: &[ClauseId],
    ) -> Result<AuditedDirectiveOutcome, WalkError> {
        let mut keep_governed = vec![Flag::Raised; governed.len()];
        let CommentDirectiveGrammar::Active(grammar) = &self.program.body.comment_grammar else {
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
        extent::populate_lines(self.source, &mut self.bufs.line_starts);
        let starts = self.bufs.line_starts.as_slice();
        let parsed = directives_parse::parse_directives(
            &grammar.directive,
            &grammar.entry,
            grammar.groups,
            self.source,
            starts,
            comments,
        )?;
        let mut tracker = DirectiveUsageTracker { parsed };
        if !governed.is_empty() && !tracker.parsed.is_empty() {
            let index = directives_index::build_audit_directive_index(&tracker.parsed);
            let has_line_dirs = tracker
                .parsed
                .iter()
                .any(|dir| matches!(dir.scope, DirectiveScope::Lines { .. }));
            let line_map = if has_line_dirs {
                self.build_tree_logical_line_map(starts, governed)
            } else {
                Vec::new()
            };
            for (idx, gov) in governed.iter().enumerate() {
                let hit = gov.published.hit;
                let hit_line = line_of_offset(starts, hit.start);
                let hit_logical = self.tree_logical_line_of(starts, &line_map, hit.start, hit_line);
                let policy = &self
                    .program
                    .body
                    .clauses
                    .get(gov.clause.0)
                    .ok_or(WalkError::Library)?
                    .policy;
                if matches!(policy, CompiledPolicy::Comments(_))
                    && tracker.apply_indexed(&index, policy, hit, hit_line, hit_logical)
                        == Flag::Raised
                    && let Some(slot) = keep_governed.get_mut(idx)
                {
                    *slot = Flag::Lowered;
                }
            }
        }
        let audit_spans = collect_audit_spans(&tracker.parsed, self.program, audit_clauses)?;
        Ok(AuditedDirectiveOutcome {
            keep_governed,
            audit_spans,
        })
    }

    /// Filter `governed` in place against `comments` using `self.tree`.
    fn retain_surviving_tree_governed(
        &mut self,
        comments: &[RawComment],
        governed: &mut Vec<GovernedHit<T::Node>>,
    ) -> Result<(), WalkError> {
        let CommentDirectiveGrammar::Active(grammar) = &self.program.body.comment_grammar else {
            return Ok(());
        };
        extent::populate_lines(self.source, &mut self.bufs.line_starts);
        let starts = self.bufs.line_starts.as_slice();
        let marks = directives_parse::index_directives(
            &grammar.directive,
            &grammar.entry,
            grammar.groups,
            self.source,
            starts,
            comments,
        )?;
        if marks.is_empty() {
            return Ok(());
        }
        let has_line_marks = marks.values().any(|mark| !mark.lines.is_empty());
        let line_map = if has_line_marks {
            self.build_tree_logical_line_map(starts, governed)
        } else {
            Vec::new()
        };
        let mut err_seen = Flag::Lowered;
        governed.retain(|gov| {
            if err_seen == Flag::Raised {
                return false;
            }
            let Some(clause) = self.program.body.clauses.get(gov.clause.0) else {
                err_seen = Flag::Raised;
                return false;
            };
            if !matches!(clause.policy, CompiledPolicy::Comments(_)) {
                return true;
            }
            let hit = gov.published.hit;
            let hit_line = line_of_offset(starts, hit.start);
            let hit_logical = self.tree_logical_line_of(starts, &line_map, hit.start, hit_line);
            marks_suppress_hit(&marks, &clause.policy, hit, hit_line, hit_logical) == Flag::Lowered
        });
        if err_seen == Flag::Raised {
            return Err(WalkError::Library);
        }
        Ok(())
    }
    /// Apply exclusions, earliest-span filtering, comment directives, audits, and anchor deduplication.
    pub(super) fn finalize_tree_hits(
        &mut self,
        comments: &[RawComment],
    ) -> Result<Vec<DirectHit>, WalkError> {
        let mut out = mem::replace(&mut self.eval.out, OutState::empty());
        out.retain_unexcluded_governed();
        if !out.audits.is_empty() {
            let audit_clauses: Vec<ClauseId> = out.audits.iter().map(|req| req.clause).collect();
            let outcome =
                self.evaluate_governed_and_audits_tree(comments, &out.governed, &audit_clauses)?;
            out.apply_audited_outcome(outcome);
        } else if !out.governed.is_empty() {
            if !comments.is_empty()
                && matches!(
                    self.program.body.comment_grammar,
                    CommentDirectiveGrammar::Active(_)
                )
            {
                self.retain_surviving_tree_governed(comments, &mut out.governed)?;
            }
            if out.published.is_empty() {
                out.dedup_governed_in_place();
                return Ok(out
                    .governed
                    .into_iter()
                    .map(|gov| gov.published.hit)
                    .collect());
            }
            out.published.reserve(out.governed.len());
            out.published
                .extend(out.governed.drain(..).map(|gov| gov.published));
        } else {
            // Neither audits nor comment-governed findings need directive scanning.
        }
        Ok(out.finish_published())
    }
}
