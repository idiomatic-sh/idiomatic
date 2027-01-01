//! Streaming post-structural evaluator operating directly on `LexicalFileServicePort`
//! for rejected files (zero AST nodes, zero fake `SyntaxTreeServicePort`).

use super::super::interface::{EvalFinishOutcome, EvaluatorServicePort};
use super::super::schema::{
    AuditedDirectiveOutcome, BindingsView, BoundLookup, DirectFactEntry, EvalReject, GovernedHit,
    HitBufferLen, RecordAction,
};
use super::super::types::{DirectiveScope, DirectiveUsageTracker, EvalCtx, FactView, OutState};
use super::{
    LexicalEvalStreamService, directives, directives_index, directives_parse, extent, policy,
};
use crate::direct_match::concepts::matched_hits::schema::MatchedHits;
use crate::direct_match::concepts::program_ir::schema::{
    CommentDirectiveGrammar, CompiledPolicy, DirectBoundNode,
};
use crate::direct_match::concepts::vm_ir::schema::{ClauseId, LexicalNoNode};
use crate::direct_match::schema::{
    BoundSlot, CompiledClause, CompiledCondition, CompiledOrGroup, DirectHit,
};
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::lexical_file::interface::LexicalFileServicePort;
use ryo_language::walk::concepts::syntax_stream::schema::{RawComment, SyntaxValue};
use ryo_language::{Flag, Offset, SyntaxProperty};
use ryo_relations::table::types::Count;
use std::mem;

/// Finalized lexical hit count threshold triggering a bounded deduplicated flush to the bound sink.
const LEXICAL_DIRECT_HIT_FLUSH_THRESHOLD: usize = 16_384;
/// Maximum retained capacity for lexical streaming hit buffers between chunks.
const LEXICAL_DIRECT_HIT_RETAIN_CAP: usize = 32_768;
/// Maximum retained capacity for per-hit materialized lexical facts.
const LEXICAL_FACTS_RETAIN_CAP: usize = 64;

/// Return whether `(slot, prop)` has already been materialized in `facts`.
#[inline]
pub(super) fn has_lexical_fact(
    facts: &[DirectFactEntry],
    slot: Count,
    prop: SyntaxProperty,
) -> Flag {
    for entry in facts {
        if entry.direct_slot == slot && entry.direct_prop == prop {
            return Flag::Raised;
        }
    }
    Flag::Lowered
}

impl<'s, Owner, L, F> LexicalEvalStreamService<'s, Owner, L, F>
where
    Owner: EvaluatorServicePort,
    L: LexicalFileServicePort,
    F: FnMut(&[DirectHit]) -> Result<(), WalkError>,
{
    /// Evaluate one lexical-only condition against `bindings`.
    fn eval_cond(
        &mut self,
        cond: &'s CompiledCondition,
        bindings: &[BoundSlot<LexicalNoNode>],
    ) -> Result<Flag, WalkError> {
        for read in &cond.reads {
            if has_lexical_fact(&self.direct_facts, read.slot, read.property) == Flag::Raised {
                continue;
            }
            let BoundLookup::Found(bound) =
                policy::find_bound_slot(BindingsView::Slice(bindings), read.slot)
            else {
                return Ok(Flag::Lowered);
            };
            let val = match bound.node {
                DirectBoundNode::Token { token, .. } => {
                    self.lexical.token_fact(token, read.property)?
                }
                DirectBoundNode::Leaf | DirectBoundNode::Node(_) => SyntaxValue::Absent,
            };
            if matches!(val, SyntaxValue::Absent) {
                return Ok(Flag::Lowered);
            }
            self.direct_facts.push(DirectFactEntry {
                direct_slot: read.slot,
                direct_prop: read.property,
                direct_val: val,
            });
        }
        if cond.meta.needs_lines == Flag::Raised {
            extent::populate_lines(self.source, &mut self.line_starts);
        }
        let ctx = EvalCtx {
            bindings: BindingsView::Slice(bindings),
            source: self.source,
            file: self.file,
            line_starts: &self.line_starts,
            facts: FactView::Direct(&self.direct_facts),
            ops: &[],
            anc_counts: &[],
            anc_count_queries: &[],
            child_counts: &[],
            window: Err(EvalReject::Undefined),
        };
        match self.cond_scratch.eval_cond(cond, &ctx) {
            Ok(()) => Ok(Flag::Raised),
            Err(EvalReject::Undefined | EvalReject::Mismatch) => Ok(Flag::Lowered),
            Err(EvalReject::LibraryFault) => Err(WalkError::Library),
        }
    }

    /// Evaluate one disjunctive `or` group against `bindings` without nested loops.
    fn eval_or_group(
        &mut self,
        group: &'s CompiledOrGroup,
        bindings: &[BoundSlot<LexicalNoNode>],
    ) -> Result<Flag, WalkError> {
        for branch in &group.0 {
            if branch.is_empty() {
                return Ok(Flag::Raised);
            }
        }
        let mut cur_branch = usize::MAX;
        let mut failed_branch = usize::MAX;
        for (branch_idx, cond) in group
            .0
            .iter()
            .enumerate()
            .flat_map(|(bi, branch)| branch.iter().map(move |cond| (bi, cond)))
        {
            if cur_branch != usize::MAX && branch_idx != cur_branch && failed_branch != cur_branch {
                return Ok(Flag::Raised);
            }
            cur_branch = branch_idx;
            if failed_branch == branch_idx {
                continue;
            }
            if self.eval_cond(cond, bindings)? == Flag::Lowered {
                failed_branch = branch_idx;
            }
        }
        if cur_branch != usize::MAX && failed_branch != cur_branch {
            return Ok(Flag::Raised);
        }
        Ok(Flag::Lowered)
    }

    /// Evaluate all conjunctive and disjunctive lexical conditions of `clause`.
    pub(super) fn clause_holds(
        &mut self,
        clause: &'s CompiledClause,
        bindings: &[BoundSlot<LexicalNoNode>],
    ) -> Result<Flag, WalkError> {
        self.direct_facts.clear();
        if self.direct_facts.capacity() > LEXICAL_FACTS_RETAIN_CAP {
            self.direct_facts.shrink_to(LEXICAL_FACTS_RETAIN_CAP);
        }
        for cond in &clause.conditions {
            if self.eval_cond(cond, bindings)? == Flag::Lowered {
                return Ok(Flag::Lowered);
            }
        }
        for group in &clause.or_groups {
            if self.eval_or_group(group, bindings)? == Flag::Lowered {
                return Ok(Flag::Lowered);
            }
        }
        Ok(Flag::Raised)
    }

    /// Partition and flush finalized streamable lexical hits once at least
    /// `LEXICAL_DIRECT_HIT_FLUSH_THRESHOLD` newly finalized hits have accumulated.
    fn maybe_flush_streamable(&mut self) -> Result<(), WalkError> {
        if matches!(
            self.program.body.comment_grammar,
            CommentDirectiveGrammar::Unused
        ) && !self.out.governed.is_empty()
        {
            self.out
                .published
                .extend(self.out.governed.drain(..).map(|gov| gov.published));
            if self.out.governed.capacity() > LEXICAL_DIRECT_HIT_RETAIN_CAP {
                self.out.governed.shrink_to(LEXICAL_DIRECT_HIT_RETAIN_CAP);
            }
        }
        let total = self.out.published.len();
        if total.saturating_sub(self.buffered_prefix_len.0) < LEXICAL_DIRECT_HIT_FLUSH_THRESHOLD {
            return Ok(());
        }
        let mut write = self.buffered_prefix_len.0;
        for read in self.buffered_prefix_len.0..total {
            let Some(&pub_hit) = self.out.published.get(read) else {
                break;
            };
            if policy::is_rule_chunk_streamable(&self.program.body, pub_hit.hit.rule)
                == Flag::Raised
            {
                self.streamable.push(pub_hit);
            } else {
                if write != read
                    && let Some(dst) = self.out.published.get_mut(write)
                {
                    *dst = pub_hit;
                }
                write += 1;
            }
        }
        self.out.published.truncate(write);
        self.buffered_prefix_len = HitBufferLen(write);
        if !self.streamable.is_empty() {
            directives::dedup_published_slice(&mut self.streamable);
            self.flush_buf.clear();
            self.flush_buf.reserve(self.streamable.len());
            self.flush_buf
                .extend(self.streamable.iter().map(|pub_hit| pub_hit.hit));
            if !self.flush_buf.is_empty() {
                (self.sink)(&self.flush_buf)?;
                for hit in &self.flush_buf {
                    if hit.rule.0 >= self.streamed_counts.len() {
                        self.streamed_counts.resize(hit.rule.0 + 1, Count(0));
                    }
                    if let Some(slot) = self.streamed_counts.get_mut(hit.rule.0) {
                        slot.0 += 1;
                    }
                }
            }
            self.streamable.clear();
            if self.streamable.capacity() > LEXICAL_DIRECT_HIT_RETAIN_CAP {
                self.streamable.shrink_to(LEXICAL_DIRECT_HIT_RETAIN_CAP);
            }
            self.flush_buf.clear();
            if self.flush_buf.capacity() > LEXICAL_DIRECT_HIT_RETAIN_CAP {
                self.flush_buf.shrink_to(LEXICAL_DIRECT_HIT_RETAIN_CAP);
            }
        }
        Ok(())
    }

    /// Evaluate one chunk of lexical structural hits into `self.out`, streaming mega-hit chunks.
    pub(super) fn eval_lexical_chunk(
        &mut self,
        hits: &MatchedHits<LexicalNoNode>,
    ) -> Result<(), WalkError> {
        if policy::hits_is_empty(hits) == Flag::Raised {
            return Ok(());
        }
        self.saw_any_hits = Flag::Raised;
        for &header in &hits.headers {
            let cid = header.clause;
            let clause = self
                .program
                .body
                .clauses
                .get(cid.0)
                .ok_or(WalkError::Library)?;
            let bindings = policy::hits_bindings_of(hits, header)?;
            if self.clause_holds(clause, bindings)? == Flag::Raised {
                if extent::extent_needs_lines(clause.extent) == Flag::Raised {
                    extent::populate_lines(self.source, &mut self.line_starts);
                }
                match self.out.record_projected(
                    clause,
                    cid,
                    BindingsView::Slice(bindings),
                    self.source,
                    &self.line_starts,
                ) {
                    RecordAction::Done | RecordAction::CheckSuppress { .. } => {}
                }
            }
        }
        self.maybe_flush_streamable()
    }

    /// Evaluate remaining lexical hits, apply comment directives, and return tail findings.
    pub(super) fn finish_lexical_stream(
        mut self,
        final_hits: &mut MatchedHits<LexicalNoNode>,
    ) -> Result<EvalFinishOutcome, WalkError> {
        if policy::hits_is_empty(final_hits) == Flag::Lowered {
            self.eval_lexical_chunk(final_hits)?;
        }
        policy::release_hit_bindings(final_hits);
        let streamed_counts = mem::take(&mut self.streamed_counts);
        let comments = if self.out.governed.is_empty() && self.out.audits.is_empty() {
            &[][..]
        } else {
            self.lexical.comments()
        };
        let hits = self.finalize_lexical_hits(comments)?;
        Ok(EvalFinishOutcome {
            hits,
            streamed_counts,
        })
    }

    /// Build the per-line logical-end-line map using `self.lexical`.
    fn build_lexical_logical_line_map(
        &self,
        starts: &[Count],
        governed: &[GovernedHit<LexicalNoNode>],
    ) -> Vec<Count> {
        let max_hit_line = governed
            .iter()
            .map(|gov| directives::line_of_offset(starts, gov.published.hit.start).0)
            .max()
            .unwrap_or(0);
        let mut line_map = vec![Count(0); max_hit_line + 1];
        let mut line = 0_usize;
        while line <= max_hit_line {
            let Some(&line_start) = starts.get(line) else {
                break;
            };
            let end_off = self
                .lexical
                .logical_line_end(directives::line_start_offset(line_start));
            let end_line = directives::line_of_offset(starts, end_off).0.max(line);
            let fill_hi = end_line.min(max_hit_line);
            if let Some(slice) = line_map.get_mut(line..=fill_hi) {
                slice.fill(Count(end_line));
            }
            line = end_line + 1;
        }
        line_map
    }

    /// Resolve the logical end line of `hit_start` using `self.lexical` and `line_map`.
    #[inline]
    fn lexical_logical_line_of(
        &self,
        starts: &[Count],
        line_map: &[Count],
        hit_start: Offset,
        hit_line: Count,
    ) -> Count {
        if line_map.is_empty() {
            return hit_line;
        }
        let direct = directives::line_of_offset(starts, self.lexical.logical_line_end(hit_start));
        let mapped = match line_map.get(hit_line.0) {
            Some(&line_end) => line_end,
            None => hit_line,
        };
        Count(hit_line.0.max(direct.0).max(mapped.0))
    }

    /// Filter `governed` in place against `comments` using `self.lexical`.
    fn retain_surviving_lexical_governed(
        &mut self,
        comments: &[RawComment],
        governed: &mut Vec<GovernedHit<LexicalNoNode>>,
    ) -> Result<(), WalkError> {
        let CommentDirectiveGrammar::Active(grammar) = &self.program.body.comment_grammar else {
            return Ok(());
        };
        extent::populate_lines(self.source, &mut self.line_starts);
        let starts = self.line_starts.as_slice();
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
            self.build_lexical_logical_line_map(starts, governed)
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
            let hit_line = directives::line_of_offset(starts, hit.start);
            let hit_logical = self.lexical_logical_line_of(starts, &line_map, hit.start, hit_line);
            directives::marks_suppress_hit(&marks, &clause.policy, hit, hit_line, hit_logical)
                == Flag::Lowered
        });
        if err_seen == Flag::Raised {
            return Err(WalkError::Library);
        }
        Ok(())
    }

    /// Apply exclusions, comment directives, audits, and anchor deduplication for lexical hits.
    pub(super) fn finalize_lexical_hits(
        &mut self,
        comments: &[RawComment],
    ) -> Result<Vec<DirectHit>, WalkError> {
        let mut out = mem::replace(&mut self.out, OutState::empty());
        out.retain_unexcluded_governed();
        if !out.audits.is_empty() {
            let audit_clauses: Vec<ClauseId> = out.audits.iter().map(|req| req.clause).collect();
            let outcome =
                self.evaluate_lexical_governed_and_audits(comments, &out.governed, &audit_clauses)?;
            out.apply_audited_outcome(outcome);
        } else if !out.governed.is_empty() {
            if !comments.is_empty()
                && matches!(
                    self.program.body.comment_grammar,
                    CommentDirectiveGrammar::Active(_)
                )
            {
                self.retain_surviving_lexical_governed(comments, &mut out.governed)?;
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

    /// Evaluate governed directives and `AuditComments` clauses for lexical-only files.
    fn evaluate_lexical_governed_and_audits(
        &mut self,
        comments: &[RawComment],
        governed: &[GovernedHit<LexicalNoNode>],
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
        extent::populate_lines(self.source, &mut self.line_starts);
        let starts = self.line_starts.as_slice();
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
                self.build_lexical_logical_line_map(starts, governed)
            } else {
                Vec::new()
            };
            for (idx, gov) in governed.iter().enumerate() {
                let hit = gov.published.hit;
                let hit_line = directives::line_of_offset(starts, hit.start);
                let hit_logical =
                    self.lexical_logical_line_of(starts, &line_map, hit.start, hit_line);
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
        let audit_spans =
            directives::collect_audit_spans(&tracker.parsed, self.program, audit_clauses)?;
        Ok(AuditedDirectiveOutcome {
            keep_governed,
            audit_spans,
        })
    }
}
