//! Incremental streaming Phase-1 chunk evaluator (`EvaluatorStream<EvalStreamState>`)
//! and lazy directive filter bounding `MatchedHits` and `OutState::governed` memory across mega-hit files.

use super::super::interface::{EvalFinishOutcome, EvaluatorServicePort};
use super::super::schema::{
    AttributeDecision, BindingsView, BoundLookup, HitBufferLen, LineCursor, PublishedHit,
    RecordAction, SimpleCapEstimate,
};
use super::super::types::{DeferredOutput, DeferredQueue, LazyDirectiveState};
use super::{EvaluatorStreamService, directives, directives_parse, extent, policy, window};
use crate::direct_match::concepts::matched_hits::schema::{HitHeader, MatchedHits};
use crate::direct_match::concepts::program_ir::schema::{
    CommentDirectiveGrammar, CompiledPolicy, DirectBoundNode, FactBytes, FactRead, RowStrategy,
};
use crate::direct_match::concepts::vm_ir::schema::{ClauseId, SourceBytes};
use crate::direct_match::schema::{
    BoundSlot, CompiledClause, DirectHit, NodeIdentity, RuleOrdinal,
};
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::walk::concepts::syntax_tree::schema::SyntaxFactBytesView;
use ryo_language::{Flag, KindBits, Offset};
use ryo_relations::table::types::Count;
use std::mem;
use std::slice;

/// Minimum `out.published` length before triggering periodic in-place deduplication during chunk flushes.
const COMPACT_PUBLISHED_MIN: usize = 65_536;
/// Maximum retained capacity of `OutState::governed` between non-audit streaming chunks.
const GOVERNED_CHUNK_RETAIN_CAP: usize = 16_384;
/// Finalized streamable-hit count threshold triggering an immediate deduplicated flush to the bound sink.
const DIRECT_HIT_FLUSH_THRESHOLD: usize = 16_384;
/// Maximum retained capacity for streaming `DirectHit` staging and flush buffers between chunks.
const DIRECT_HIT_RETAIN_CAP: usize = 32_768;
/// Maximum rule ordinals tracked inline for O(N) strictly-monotonic chunk-uniqueness verification.
const MONOTONIC_STREAM_RULES: usize = 512;
/// Minimum hit header count before estimating upfront published/governed capacities.
const SIMPLE_CAP_MIN_HEADERS: usize = 64;
/// Bit shift converting a rule ordinal into its 64-bit word index.
const WORD_SHIFT: u32 = 6;
/// Bit mask extracting the lane offset inside one 64-bit word.
const WORD_MASK: usize = 63;

/// Return `Flag::Raised` iff every hit in `published` has a strictly increasing `start` offset
/// within its own `RuleOrdinal`, proving all chunk entries are pairwise distinct without sorting.
#[inline]
fn streamable_strictly_monotonic_per_rule<N>(published: &[PublishedHit<N>]) -> Flag {
    let mut last_start = [0_u32; MONOTONIC_STREAM_RULES];
    let mut seen_rule = [0_u64; MONOTONIC_STREAM_RULES / 64];
    for pub_hit in published {
        let rule_idx = pub_hit.hit.rule.0;
        let Some(slot) = last_start.get_mut(rule_idx) else {
            return Flag::Lowered;
        };
        let word_idx = rule_idx >> WORD_SHIFT;
        let bit = 1_u64 << (rule_idx & WORD_MASK);
        let Some(word) = seen_rule.get_mut(word_idx) else {
            return Flag::Lowered;
        };
        let start = pub_hit.hit.start.0;
        if (*word & bit) == 0 {
            *word |= bit;
            *slot = start;
        } else if start > *slot {
            *slot = start;
        } else {
            return Flag::Lowered;
        }
    }
    Flag::Raised
}

/// Estimate upfront `published` and `governed` capacities for condition-free simple hits.
fn estimate_simple_caps(clauses: &[CompiledClause], headers: &[HitHeader]) -> SimpleCapEstimate {
    if headers.len() <= SIMPLE_CAP_MIN_HEADERS {
        return SimpleCapEstimate {
            published: Count(0),
            governed: Count(0),
        };
    }
    let mut pub_n = 0_usize;
    let mut gov_n = 0_usize;
    for &header in headers {
        if let Some(clause) = clauses.get(header.clause.0)
            && clause.conditions.is_empty()
            && clause.or_groups.is_empty()
            && clause.rows == RowStrategy::Scalar
        {
            match clause.policy {
                CompiledPolicy::Unconditional => pub_n += 1,
                CompiledPolicy::Comments(_) => gov_n += 1,
                CompiledPolicy::AuditComments(_) | CompiledPolicy::SuppressAttributes { .. } => {}
            }
        }
    }
    SimpleCapEstimate {
        published: Count(pub_n),
        governed: Count(gov_n),
    }
}

impl<'s, Owner, T, F> EvaluatorStreamService<'s, Owner, T, F>
where
    Owner: EvaluatorServicePort,
    T: SyntaxTreeServicePort,
    F: FnMut(&[DirectHit]) -> Result<(), WalkError>,
{
    /// Project `bindings` and publish the candidate finding if scoped attribute suppression allows it.
    fn record_eval_with_policy(
        &mut self,
        clause: &'s CompiledClause,
        clause_id: ClauseId,
        bindings: BindingsView<'_, T::Node>,
    ) -> Result<(), WalkError> {
        let action = self.eval.out.record_projected(
            clause,
            clause_id,
            bindings,
            self.source,
            &self.bufs.line_starts,
        );
        if let RecordAction::CheckSuppress {
            policy,
            owner,
            cand,
        } = action
        {
            let span = policy::resolve_attribute_span(owner, bindings, cand.hit)?;
            if self.eval.out.scoped_directives_loaded == Flag::Lowered {
                self.tree
                    .scoped_directives(&mut self.eval.out.scoped_directives);
                self.eval.out.scoped_directives_loaded = Flag::Raised;
            }
            if policy::decide_scoped_directives(&self.eval.out.scoped_directives.0, policy, span)
                == AttributeDecision::Publish
            {
                self.eval.out.published.push(cand);
            }
        }
        Ok(())
    }

    /// Initialize lazy comment directive marks once on first governed hit when comment grammar is active.
    fn ensure_lazy_directive_init(&mut self) -> Result<(), WalkError> {
        if !matches!(self.eval.directive_filter.state, LazyDirectiveState::Uninit) {
            return Ok(());
        }
        let CommentDirectiveGrammar::Active(grammar) = &self.program.body.comment_grammar else {
            self.eval.directive_filter.state = LazyDirectiveState::Inactive;
            return Ok(());
        };
        let comments = self.tree.comments();
        if comments.is_empty() {
            self.eval.directive_filter.state = LazyDirectiveState::Inactive;
            return Ok(());
        }
        let starts = extent::ensure_lines(self.source, &mut self.bufs.line_starts);
        let marks = directives_parse::index_directives(
            &grammar.directive,
            &grammar.entry,
            grammar.groups,
            self.source,
            starts,
            comments,
        )?;
        if marks.is_empty() {
            self.eval.directive_filter.state = LazyDirectiveState::Inactive;
            return Ok(());
        }
        let has_line_marks = if marks.values().any(|mark| !mark.lines.is_empty()) {
            Flag::Raised
        } else {
            Flag::Lowered
        };
        self.eval.directive_filter.state = LazyDirectiveState::Ready {
            marks,
            has_line_marks,
            line_map: Vec::new(),
            line_map_next_line: LineCursor(0),
        };
        Ok(())
    }

    /// Return `Flag::Raised` iff `hit` under `policy` is suppressed by this file's comment directives.
    fn is_governed_suppressed(&mut self, policy: &CompiledPolicy, hit: DirectHit) -> Flag {
        if !matches!(
            self.eval.directive_filter.state,
            LazyDirectiveState::Ready { .. }
        ) {
            return Flag::Lowered;
        }
        extent::populate_lines(self.source, &mut self.bufs.line_starts);
        let starts = self.bufs.line_starts.as_slice();
        let hit_line = directives::line_of_offset(starts, hit.start);
        let LazyDirectiveState::Ready {
            marks,
            has_line_marks,
            line_map,
            line_map_next_line,
        } = &mut self.eval.directive_filter.state
        else {
            return Flag::Lowered;
        };
        if *has_line_marks == Flag::Raised && hit_line.0 >= line_map.len() {
            line_map.resize(hit_line.0 + 1, Count(0));
            while line_map_next_line.0 <= hit_line.0 {
                let line = line_map_next_line.0;
                let Some(&line_start) = starts.get(line) else {
                    break;
                };
                let end_off = self
                    .tree
                    .logical_line_end(directives::line_start_offset(line_start));
                let end_line = directives::line_of_offset(starts, end_off).0.max(line);
                if end_line >= line_map.len() {
                    line_map.resize(end_line + 1, Count(0));
                }
                if let Some(slice) = line_map.get_mut(line..=end_line) {
                    slice.fill(Count(end_line));
                }
                line_map_next_line.0 = end_line + 1;
            }
        }
        let hit_logical = if line_map.is_empty() {
            hit_line
        } else {
            let direct = directives::line_of_offset(starts, self.tree.logical_line_end(hit.start));
            let mapped = match line_map.get(hit_line.0) {
                Some(&line_end) => line_end,
                None => hit_line,
            };
            Count(hit_line.0.max(direct.0).max(mapped.0))
        };
        directives::marks_suppress_hit(marks, policy, hit, hit_line, hit_logical)
    }

    /// Record distinct rule ordinals and audit presence for audit-mode Phase-2 exclusion screening.
    fn record_audit_headers(&mut self, headers: &[HitHeader]) {
        if self.eval.has_audit_clauses == Flag::Lowered
            || self.eval.has_exclude_deltas == Flag::Lowered
        {
            return;
        }
        for &header in headers {
            if let Some(clause) = self.program.body.clauses.get(header.clause.0) {
                if matches!(clause.policy, CompiledPolicy::AuditComments(_)) {
                    self.eval.saw_audit_hit = Flag::Raised;
                }
                let rule_idx = clause.rule.0;
                if rule_idx >= self.eval.seen_rules.len() {
                    self.eval.seen_rules.resize(rule_idx + 1, Flag::Lowered);
                }
                if let Some(slot) = self.eval.seen_rules.get_mut(rule_idx) {
                    *slot = Flag::Raised;
                }
            }
        }
    }

    /// Filter `out.governed` immediately against cached comment directives when no audit clauses exist.
    fn drain_governed_chunk(&mut self) -> Result<(), WalkError> {
        if self.eval.has_audit_clauses == Flag::Raised || self.eval.out.governed.is_empty() {
            return Ok(());
        }
        self.ensure_lazy_directive_init()?;
        let len = self.eval.out.governed.len();
        for idx in 0..len {
            let Some(&gov) = self.eval.out.governed.get(idx) else {
                break;
            };
            let policy = &self
                .program
                .body
                .clauses
                .get(gov.clause.0)
                .ok_or(WalkError::Library)?
                .policy;
            if !matches!(policy, CompiledPolicy::Comments(_)) {
                self.eval.out.published.push(gov.published);
                continue;
            }
            if self.is_governed_suppressed(policy, gov.published.hit) == Flag::Lowered {
                self.eval.out.published.push(gov.published);
            }
        }
        self.eval.out.governed.clear();
        if self.eval.out.governed.capacity() > GOVERNED_CHUNK_RETAIN_CAP {
            self.eval.out.governed.shrink_to(GOVERNED_CHUNK_RETAIN_CAP);
        }
        Ok(())
    }

    /// Sort hit headers stably so CFG-dependent clauses evaluate first.
    pub(super) fn sort_chunk_cfg_first(&self, hits: &mut MatchedHits<T::Node>) {
        window::sort_cfg_hits_first(&self.program.body.clauses, &mut hits.headers);
    }

    /// Periodically deduplicate `out.published` in place to bound memory on duplicate-heavy mega-files.
    pub(super) fn maybe_compact_published(&mut self) {
        if self.eval.out.published.len() >= self.eval.next_compact_at.0 {
            directives::dedup_published_slice(&mut self.eval.out.published);
            self.eval.buffered_prefix_len = HitBufferLen(
                self.eval
                    .buffered_prefix_len
                    .0
                    .min(self.eval.out.published.len()),
            );
            self.eval.next_compact_at = HitBufferLen(
                self.eval
                    .out
                    .published
                    .len()
                    .saturating_mul(2)
                    .max(COMPACT_PUBLISHED_MIN),
            );
        }
    }

    /// Partition and flush finalized chunk-streamable hits out of `out.published[buffered_prefix_len..]`.
    pub(super) fn maybe_flush_streamable(&mut self) -> Result<(), WalkError> {
        let total = self.eval.out.published.len();
        if total.saturating_sub(self.eval.buffered_prefix_len.0) < DIRECT_HIT_FLUSH_THRESHOLD {
            return Ok(());
        }
        let mut write = self.eval.buffered_prefix_len.0;
        for read in self.eval.buffered_prefix_len.0..total {
            let Some(&pub_hit) = self.eval.out.published.get(read) else {
                break;
            };
            if policy::is_rule_chunk_streamable(&self.program.body, pub_hit.hit.rule)
                == Flag::Raised
            {
                self.eval.streamable.push(pub_hit);
            } else {
                if write != read
                    && let Some(dst) = self.eval.out.published.get_mut(write)
                {
                    *dst = pub_hit;
                }
                write += 1;
            }
        }
        self.eval.out.published.truncate(write);
        self.eval.buffered_prefix_len = HitBufferLen(write);
        if self.eval.out.published.is_empty()
            && self.eval.out.published.capacity() > DIRECT_HIT_RETAIN_CAP
        {
            self.eval.out.published.shrink_to(DIRECT_HIT_RETAIN_CAP);
        }
        if !self.eval.streamable.is_empty() {
            if self.eval.streamable.len() > 1
                && streamable_strictly_monotonic_per_rule(&self.eval.streamable) == Flag::Lowered
            {
                directives::dedup_published_slice(&mut self.eval.streamable);
            }
            self.eval.flush_buf.clear();
            self.eval.flush_buf.reserve(self.eval.streamable.len());
            self.eval
                .flush_buf
                .extend(self.eval.streamable.iter().map(|pub_hit| pub_hit.hit));
            if !self.eval.flush_buf.is_empty() {
                (self.sink)(&self.eval.flush_buf)?;
                for hit in &self.eval.flush_buf {
                    if hit.rule.0 >= self.eval.streamed_counts.len() {
                        self.eval.streamed_counts.resize(hit.rule.0 + 1, Count(0));
                    }
                    if let Some(slot) = self.eval.streamed_counts.get_mut(hit.rule.0) {
                        slot.0 += 1;
                    }
                }
            }
            self.eval.streamable.clear();
            if self.eval.streamable.capacity() > DIRECT_HIT_RETAIN_CAP {
                self.eval.streamable.shrink_to(DIRECT_HIT_RETAIN_CAP);
            }
            self.eval.flush_buf.clear();
            if self.eval.flush_buf.capacity() > DIRECT_HIT_RETAIN_CAP {
                self.eval.flush_buf.shrink_to(DIRECT_HIT_RETAIN_CAP);
            }
        }
        Ok(())
    }

    /// Evaluate one `RowStrategy::Repeated` hit directly into `self.eval.deferred`.
    fn push_repeated_hit(
        &mut self,
        clause_id: ClauseId,
        read: FactRead,
        bindings: &[BoundSlot<T::Node>],
    ) -> Result<(), WalkError> {
        let BoundLookup::Found(bound) =
            policy::find_bound_slot(BindingsView::Slice(bindings), read.slot)
        else {
            return Ok(());
        };
        let anchor = policy::find_bound_slot(BindingsView::Slice(bindings), Count(0));
        match bound.node {
            DirectBoundNode::Node(node) => {
                let fact = self.tree.fact_bytes(node, read.property)?;
                if let SyntaxFactBytesView::Bytes(slice) = SyntaxFactBytesView::from(&fact)
                    && let BoundLookup::Found(first) = anchor
                {
                    self.eval
                        .deferred
                        .repeat(clause_id, SourceBytes(slice.into()), first)?;
                }
            }
            DirectBoundNode::Token { owner, token } => {
                let val = self.tree.token_fact(owner, token, read.property)?;
                if let FactBytes::Bytes(bytes) = FactBytes::from(&val)
                    && let BoundLookup::Found(first) = anchor
                {
                    self.eval
                        .deferred
                        .repeat(clause_id, SourceBytes(bytes), first)?;
                }
            }
            DirectBoundNode::Leaf => {}
        }
        Ok(())
    }

    /// Emit expanded immediate rows from `self.bufs.rows` for `clause` through the canonical policy pipeline.
    fn emit_expanded_rows(
        &mut self,
        clause: &'s CompiledClause,
        clause_id: ClauseId,
    ) -> Result<(), WalkError> {
        let mut rows = mem::take(&mut self.bufs.rows);
        let res = rows.drain(..).try_for_each(|row| {
            self.record_eval_with_policy(clause, clause_id, row.bindings.view())
        });
        if rows.capacity() > DIRECT_HIT_RETAIN_CAP {
            rows.shrink_to(DIRECT_HIT_RETAIN_CAP);
        }
        self.bufs.rows = rows;
        res
    }

    /// Evaluate one chunk of Phase-1 hits into `self.eval.out` and `self.eval.deferred`.
    pub(super) fn eval_chunk_inner(
        &mut self,
        hits: &MatchedHits<T::Node>,
    ) -> Result<(), WalkError> {
        if policy::hits_is_empty(hits) == Flag::Raised {
            return Ok(());
        }
        self.record_audit_headers(&hits.headers);
        if self.eval.saw_any_hits == Flag::Lowered {
            let est = estimate_simple_caps(&self.program.body.clauses, &hits.headers);
            if self.eval.has_audit_clauses == Flag::Lowered {
                self.eval.out.published.reserve(
                    est.published
                        .0
                        .saturating_add(est.governed.0)
                        .min(DIRECT_HIT_RETAIN_CAP),
                );
            } else {
                self.eval.out.published.reserve(est.published.0);
                self.eval.out.governed.reserve(est.governed.0);
            }
            self.eval.saw_any_hits = Flag::Raised;
        }
        for &header in &hits.headers {
            let clause_id = header.clause;
            let clause = self
                .program
                .body
                .clauses
                .get(clause_id.0)
                .ok_or(WalkError::Library)?;
            let bindings = policy::hits_bindings_of(hits, header)?;
            let anc_counts = policy::hits_anc_counts_of(hits, header)?;
            if let RowStrategy::Repeated(read) = clause.rows {
                self.push_repeated_hit(clause_id, read, bindings)?;
                continue;
            }
            if clause.rows == RowStrategy::Scalar {
                if self.eval_simple_clause(clause, bindings, anc_counts)? == Flag::Raised {
                    self.bufs.populate_lines_for_extent(clause.extent);
                    self.record_eval_with_policy(clause, clause_id, BindingsView::Slice(bindings))?;
                }
                continue;
            }
            self.expand_clause_rows(clause, bindings, anc_counts)?;
            if clause.rows == RowStrategy::Expand {
                self.bufs.populate_lines_for_extent(clause.extent);
            }
            self.eval
                .deferred
                .route_rows(clause, clause_id, &mut self.bufs.rows)?;
            if !self.bufs.rows.is_empty() {
                self.emit_expanded_rows(clause, clause_id)?;
            }
        }
        self.drain_governed_chunk()
    }

    /// Record all expanded exclusion rows currently buffered in `self.bufs.rows`.
    fn record_excluded_buf_rows(&mut self, clause: &CompiledClause) {
        self.bufs.populate_lines_for_extent(clause.extent);
        for row in self.bufs.rows.drain(..) {
            self.eval.out.record_excluded(
                clause,
                row.bindings.view(),
                self.source,
                &self.bufs.line_starts,
            );
        }
    }

    /// Evaluate one chunk of Phase-2 exclusion hits directly into `self.eval.out.excluded`.
    pub(super) fn eval_exclude_chunk_inner(
        &mut self,
        hits: &MatchedHits<T::Node>,
    ) -> Result<(), WalkError> {
        for &header in &hits.headers {
            let clause = self
                .program
                .body
                .clauses
                .get(header.clause.0)
                .ok_or(WalkError::Library)?;
            let bindings = policy::hits_bindings_of(hits, header)?;
            let anc_counts = policy::hits_anc_counts_of(hits, header)?;
            if clause.rows == RowStrategy::Scalar {
                if self.eval_simple_clause(clause, bindings, anc_counts)? == Flag::Raised {
                    let starts = self.bufs.ensure_lines_for_extent(clause.extent);
                    self.eval.out.record_excluded(
                        clause,
                        BindingsView::Slice(bindings),
                        self.source,
                        starts,
                    );
                }
                continue;
            }
            self.expand_clause_rows(clause, bindings, anc_counts)?;
            self.record_excluded_buf_rows(clause);
        }
        Ok(())
    }

    /// Report whether any `AuditComments` clause hit was observed across pushed chunks or `final_hits`.
    pub(super) fn check_has_audit_hits(&self, final_hits: &MatchedHits<T::Node>) -> Flag {
        if self.eval.has_audit_clauses == Flag::Lowered
            || self.eval.has_exclude_deltas == Flag::Lowered
        {
            return Flag::Lowered;
        }
        if self.eval.saw_audit_hit == Flag::Raised {
            return Flag::Raised;
        }
        if final_hits.headers.iter().any(|hit| {
            self.program
                .body
                .clauses
                .get(hit.clause.0)
                .is_some_and(|clause| matches!(clause.policy, CompiledPolicy::AuditComments(_)))
        }) {
            Flag::Raised
        } else {
            Flag::Lowered
        }
    }

    /// Build deduplicated per-rule probe hits for Phase-2 exclusion screening when audit clauses matched.
    pub(super) fn collect_audit_probe_rules(&self) -> Vec<DirectHit> {
        self.eval
            .seen_rules
            .iter()
            .enumerate()
            .filter_map(|(rule_idx, &seen)| {
                (seen == Flag::Raised).then_some(DirectHit {
                    rule: RuleOrdinal(rule_idx),
                    id: NodeIdentity {
                        start: Offset(0),
                        end: Offset(0),
                        kind: KindBits(0),
                    },
                    start: Offset(0),
                    end: Offset(0),
                })
            })
            .collect()
    }

    /// Drain deferred queues, flush streamable hits, and finalize all remaining findings.
    pub(super) fn finish_stream_inner(mut self) -> Result<EvalFinishOutcome, WalkError> {
        let deferred = mem::replace(&mut self.eval.deferred, DeferredQueue::empty());
        for ready in self.evaluate_deferred(deferred)? {
            let clause = self
                .program
                .body
                .clauses
                .get(ready.clause.0)
                .ok_or(WalkError::Library)?;
            self.bufs.populate_lines_for_extent(clause.extent);
            let bindings = match &ready.output {
                DeferredOutput::Row(full) => full.bindings.view(),
                DeferredOutput::Anchor(anchor) => BindingsView::Slice(slice::from_ref(anchor)),
            };
            self.record_eval_with_policy(clause, ready.clause, bindings)?;
        }
        self.drain_governed_chunk()?;
        self.maybe_flush_streamable()?;
        let streamed_counts = mem::take(&mut self.eval.streamed_counts);
        let tree = self.tree;
        let comments = if self.eval.out.governed.is_empty() && self.eval.out.audits.is_empty() {
            &[][..]
        } else {
            tree.comments()
        };
        let hits = self.finalize_tree_hits(comments)?;
        Ok(EvalFinishOutcome {
            hits,
            streamed_counts,
        })
    }
}
