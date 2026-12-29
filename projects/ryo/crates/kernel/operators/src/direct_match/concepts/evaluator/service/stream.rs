//! Incremental streaming Phase-1 chunk evaluator (`EvalStream`) and lazy directive filter
//! bounding `HitSlab` and `OutState::governed` memory across mega-hit files.

use super::super::interface::EvalStreamServicePort;
use super::super::types::{
    DeferredOutput, DirectiveMarks, DirectiveTarget, OutState, PublishedHit,
};
use super::deferred::DeferredQueue;
use super::extent::TreeLineSource;
use super::row_eval::{self, BoundLookup, RowWorkBufs};
use super::{
    EvaluatorPoint, EvaluatorReader, EvaluatorService, directives, directives_parse, extent, window,
};
use crate::direct_match::concepts::flow_reachability::interface::FlowReachabilityServicePort;
use crate::direct_match::schema::hit_slab::{HitHeader, HitSlab};
use crate::direct_match::schema::internal::{
    self, CommentDirectiveGrammar, CompiledPolicy, DirectBoundNode, FactBytes,
};
use crate::direct_match::schema::{
    CompiledClause, DirectHit, DirectHitSink, DirectProgram, FileContext, NodeIdentity,
    RowStrategy, RuleOrdinal, SourceBytes,
};
use instrumentation::Instruments;
use rustc_hash::FxHashMap;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::walk::concepts::syntax_tree::schema::FactBytesMatch;
use ryo_language::{Flag, KindBits, Offset};
use ryo_table::table::types::Count;
use std::slice;

/// Minimum `out.published` length before triggering periodic in-place deduplication during chunk flushes.
const COMPACT_PUBLISHED_MIN: usize = 65_536;

/// Maximum retained capacity of `OutState::governed` between non-audit streaming chunks.
const GOVERNED_CHUNK_RETAIN_CAP: usize = 16_384;

/// Finalized streamable-hit count threshold triggering an immediate deduplicated flush to `DirectHitSink`.
const DIRECT_HIT_FLUSH_THRESHOLD: usize = 16_384;

/// Maximum retained capacity for streaming `DirectHit` staging and flush buffers between chunks.
const DIRECT_HIT_RETAIN_CAP: usize = 32_768;

/// Maximum rule ordinals tracked inline for O(N) strictly-monotonic chunk-uniqueness verification.
const MONOTONIC_STREAM_RULES: usize = 512;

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
        let word_idx = rule_idx >> 6_u32;
        let bit = 1_u64 << (rule_idx & 63);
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
fn estimate_simple_caps(clauses: &[CompiledClause], headers: &[HitHeader]) -> (usize, usize) {
    if headers.len() <= 64 {
        return (0_usize, 0_usize);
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
    (pub_n, gov_n)
}

/// Lazily initialized per-file comment directive index shared across streaming chunks.
enum LazyDirectiveState<'s> {
    /// Comments have not been inspected yet.
    Uninit,
    /// No active comment directives apply to this file.
    Inactive,
    /// Parsed directive marks with incrementally extended logical-line map.
    Ready {
        /// Indexed line and span suppression marks keyed by rule target.
        marks: FxHashMap<DirectiveTarget<'s>, DirectiveMarks>,
        /// Raised when any entry in `marks` contains line-scoped suppressions.
        has_line_marks: Flag,
        /// Monotonically populated physical-line to logical-end-line table.
        line_map: Vec<Count>,
        /// Next physical line index not yet computed in `line_map`.
        line_map_next_line: usize,
    },
}

/// Per-file streaming comment-directive suppressor filtering governed hits per chunk.
struct LazyDirectiveFilter<'s> {
    /// Current lazy initialization state.
    state: LazyDirectiveState<'s>,
}

impl<'s> LazyDirectiveFilter<'s> {
    /// Construct an uninitialized directive filter with zero eager work.
    const fn new() -> Self {
        Self {
            state: LazyDirectiveState::Uninit,
        }
    }

    /// Initialize directive marks once on first governed hit when comment grammar is active.
    fn ensure_init<T>(
        &mut self,
        tree: &T,
        program: &DirectProgram,
        source: SourceBytes<'s>,
        line_starts: &mut Vec<Count>,
    ) -> Result<(), WalkError>
    where
        T: SyntaxTreeServicePort,
    {
        if !matches!(self.state, LazyDirectiveState::Uninit) {
            return Ok(());
        }
        let CommentDirectiveGrammar::Active(grammar) = &program.body.comment_grammar else {
            self.state = LazyDirectiveState::Inactive;
            return Ok(());
        };
        let comments = tree.comments();
        if comments.is_empty() {
            self.state = LazyDirectiveState::Inactive;
            return Ok(());
        }
        let starts = extent::ensure_lines(source, line_starts);
        let marks = directives_parse::index_directives(
            &grammar.directive,
            &grammar.entry,
            grammar.groups,
            source,
            starts,
            comments,
        )?;
        if marks.is_empty() {
            self.state = LazyDirectiveState::Inactive;
            return Ok(());
        }
        let has_line_marks = if marks.values().any(|mark| !mark.lines.is_empty()) {
            Flag::Raised
        } else {
            Flag::Lowered
        };
        self.state = LazyDirectiveState::Ready {
            marks,
            has_line_marks,
            line_map: Vec::new(),
            line_map_next_line: 0,
        };
        Ok(())
    }

    /// Extend `line_map` monotonically up to `target_line` using the exact `build_logical_line_map` algorithm.
    fn extend_line_map<T>(
        tree: &T,
        starts: &[Count],
        line_map: &mut Vec<Count>,
        next_line: &mut usize,
        target_line: usize,
    ) where
        T: SyntaxTreeServicePort,
    {
        if target_line < line_map.len() {
            return;
        }
        line_map.resize(target_line + 1, Count(0));
        while *next_line <= target_line {
            let line = *next_line;
            let Some(&line_start) = starts.get(line) else {
                break;
            };
            let off = Offset(u32::try_from(line_start.0).unwrap_or(u32::MAX));
            let end_off = tree.logical_line_end(off);
            let end_line = directives::line_of_offset(starts, end_off).0.max(line);
            if end_line >= line_map.len() {
                line_map.resize(end_line + 1, Count(0));
            }
            if let Some(slice) = line_map.get_mut(line..=end_line) {
                slice.fill(Count(end_line));
            }
            *next_line = end_line + 1;
        }
    }

    /// Return `Flag::Raised` iff `hit` under `rules` is suppressed by this file's comment directives.
    fn is_suppressed<T>(
        &mut self,
        tree: &T,
        program: &DirectProgram,
        source: SourceBytes<'s>,
        line_starts: &mut Vec<Count>,
        rules: &[Box<str>],
        hit: DirectHit,
    ) -> Result<Flag, WalkError>
    where
        T: SyntaxTreeServicePort,
    {
        self.ensure_init(tree, program, source, line_starts)?;
        let LazyDirectiveState::Ready {
            marks,
            has_line_marks,
            line_map,
            line_map_next_line,
        } = &mut self.state
        else {
            return Ok(Flag::Lowered);
        };
        let starts = extent::ensure_lines(source, line_starts);
        let hit_line = directives::line_of_offset(starts, hit.start);
        if *has_line_marks == Flag::Raised {
            Self::extend_line_map(tree, starts, line_map, line_map_next_line, hit_line.0);
        }
        let hit_logical = directives::logical_line_of(
            &TreeLineSource(tree),
            starts,
            line_map,
            hit.start,
            hit_line,
        );
        Ok(directives::marks_suppress_hit(
            marks,
            rules,
            hit,
            hit_line,
            hit_logical,
        ))
    }
}

/// Incremental streaming evaluator for Phase-1 match hits and optional audit-mode exclusions.
pub(in super::super) struct EvalStream<'a, 's, G, I, T>
where
    T: SyntaxTreeServicePort,
{
    /// Borrowed bound evaluator reader holding reachability, instrumentation, and live tree.
    reader: &'s EvaluatorReader<'a, EvaluatorService<G, I>, T>,
    /// Compiled program being evaluated.
    program: &'s DirectProgram,
    /// Full file source bytes.
    source: SourceBytes<'s>,
    /// Raised when any clause in `program` uses `CompiledPolicy::AuditComments`.
    has_audit_clauses: Flag,
    /// Raised when `program` has Phase-2 exclusion deltas.
    has_exclude_deltas: Flag,
    /// Raised once any non-empty structural hit chunk has been processed.
    saw_any_hits: Flag,
    /// Raised when an `AuditComments` clause hit was observed across pushed chunks.
    saw_audit_hit: Flag,
    /// Distinct rule ordinals that emitted structural hits (populated only for audit+exclude packs).
    seen_rules: Vec<Flag>,
    /// Accumulated evaluation output across all pushed chunks.
    out: OutState<T::Node>,
    /// Leading prefix length of `out.published` already partitioned as non-streamable.
    buffered_prefix_len: usize,
    /// Reusable staging buffer used only when flushing `>= DIRECT_HIT_FLUSH_THRESHOLD` streamable hits.
    streamable: Vec<PublishedHit<T::Node>>,
    /// Reusable bounded flush buffer projecting deduplicated `streamable` hits into `DirectHit`s.
    flush_buf: Vec<DirectHit>,
    /// Deferred file-stream and group-window rows accumulated across all pushed chunks.
    deferred: DeferredQueue<T::Node>,
    /// Reusable per-file row evaluation buffers and lazy line index.
    bufs: RowWorkBufs<'s, T::Node>,
    /// Lazy per-file comment directive filter for non-audit streaming chunks.
    directive_filter: LazyDirectiveFilter<'s>,
    /// Watermark length on `out.published` for periodic in-place deduplication.
    next_compact_at: usize,
}

impl<'a, 's, G, I, T> EvalStream<'a, 's, G, I, T>
where
    G: FlowReachabilityServicePort,
    I: Instruments,
    T: SyntaxTreeServicePort,
{
    /// Construct a fresh incremental Phase-1 evaluation stream with zero eager allocations.
    pub(super) fn new(
        reader: &'s EvaluatorReader<'a, EvaluatorService<G, I>, T>,
        program: &'s DirectProgram,
        file: FileContext<'s>,
        source: SourceBytes<'s>,
    ) -> Self {
        let has_audit_clauses = if program
            .body
            .clauses
            .iter()
            .any(|clause| matches!(clause.policy, CompiledPolicy::AuditComments(_)))
        {
            Flag::Raised
        } else {
            Flag::Lowered
        };
        let has_exclude_deltas = if program.body.base_admit.exclude_deltas.is_empty() {
            Flag::Lowered
        } else {
            Flag::Raised
        };
        Self {
            reader,
            program,
            source,
            has_audit_clauses,
            has_exclude_deltas,
            saw_any_hits: Flag::Lowered,
            saw_audit_hit: Flag::Lowered,
            seen_rules: Vec::new(),
            out: extent::empty_out(),
            buffered_prefix_len: 0,
            streamable: Vec::new(),
            flush_buf: Vec::new(),
            deferred: DeferredQueue::new(),
            bufs: RowWorkBufs::new(file, source),
            directive_filter: LazyDirectiveFilter::new(),
            next_compact_at: COMPACT_PUBLISHED_MIN,
        }
    }

    /// Record distinct rule ordinals and audit presence for audit-mode Phase-2 exclusion screening.
    fn record_audit_headers(&mut self, headers: &[HitHeader]) {
        if self.has_audit_clauses == Flag::Lowered || self.has_exclude_deltas == Flag::Lowered {
            return;
        }
        for &header in headers {
            if let Some(clause) = self.program.body.clauses.get(header.clause.0) {
                if matches!(clause.policy, CompiledPolicy::AuditComments(_)) {
                    self.saw_audit_hit = Flag::Raised;
                }
                let rule_idx = clause.rule.0;
                if rule_idx >= self.seen_rules.len() {
                    self.seen_rules.resize(rule_idx + 1, Flag::Lowered);
                }
                if let Some(slot) = self.seen_rules.get_mut(rule_idx) {
                    *slot = Flag::Raised;
                }
            }
        }
    }

    /// Filter `out.governed` immediately against cached comment directives when no audit clauses exist.
    fn drain_governed_chunk(&mut self) -> Result<(), WalkError> {
        if self.has_audit_clauses == Flag::Raised || self.out.governed.is_empty() {
            return Ok(());
        }
        let mut idx = 0_usize;
        let len = self.out.governed.len();
        while idx < len {
            let Some(&gov) = self.out.governed.get(idx) else {
                break;
            };
            idx += 1;
            let CompiledPolicy::Comments(rules) = &self
                .program
                .body
                .clauses
                .get(gov.clause.0)
                .ok_or(WalkError::Library)?
                .policy
            else {
                self.out.published.push(gov.published);
                continue;
            };
            if self.directive_filter.is_suppressed(
                self.reader.tree,
                self.program,
                self.source,
                &mut self.bufs.line_starts,
                rules,
                gov.published.hit,
            )? == Flag::Lowered
            {
                self.out.published.push(gov.published);
            }
        }
        self.out.governed.clear();
        if self.out.governed.capacity() > GOVERNED_CHUNK_RETAIN_CAP {
            self.out.governed.shrink_to(GOVERNED_CHUNK_RETAIN_CAP);
        }
        Ok(())
    }

    /// Periodically deduplicate `out.published` in place to bound memory on duplicate-heavy mega-files.
    fn maybe_compact_published(&mut self) {
        if self.out.published.len() >= self.next_compact_at {
            directives::dedup_published_in_place(&mut self.out.published);
            self.buffered_prefix_len = self.buffered_prefix_len.min(self.out.published.len());
            self.next_compact_at = self
                .out
                .published
                .len()
                .saturating_mul(2)
                .max(COMPACT_PUBLISHED_MIN);
        }
    }

    /// Partition and flush finalized chunk-streamable hits out of `out.published[buffered_prefix_len..]`
    /// once at least `DIRECT_HIT_FLUSH_THRESHOLD` newly finalized hits have accumulated.
    fn maybe_flush_streamable<S>(&mut self, sink: &mut S) -> Result<(), WalkError>
    where
        S: DirectHitSink,
    {
        let total = self.out.published.len();
        if total.saturating_sub(self.buffered_prefix_len) < DIRECT_HIT_FLUSH_THRESHOLD {
            return Ok(());
        }
        let mut write = self.buffered_prefix_len;
        for read in self.buffered_prefix_len..total {
            let Some(&pub_hit) = self.out.published.get(read) else {
                break;
            };
            if self.program.body.is_rule_chunk_streamable(pub_hit.hit.rule) == Flag::Raised {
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
        self.buffered_prefix_len = write;
        if self.out.published.is_empty() && self.out.published.capacity() > DIRECT_HIT_RETAIN_CAP {
            self.out.published.shrink_to(DIRECT_HIT_RETAIN_CAP);
        }
        if !self.streamable.is_empty() {
            if self.streamable.len() > 1
                && streamable_strictly_monotonic_per_rule(&self.streamable) == Flag::Lowered
            {
                directives::dedup_published_in_place(&mut self.streamable);
            }
            self.flush_buf.clear();
            self.flush_buf.reserve(self.streamable.len());
            self.flush_buf
                .extend(self.streamable.iter().map(|pub_hit| pub_hit.hit));
            if !self.flush_buf.is_empty() {
                sink.on_hits(&self.flush_buf)?;
            }
            self.streamable.clear();
            if self.streamable.capacity() > DIRECT_HIT_RETAIN_CAP {
                self.streamable.shrink_to(DIRECT_HIT_RETAIN_CAP);
            }
            self.flush_buf.clear();
            if self.flush_buf.capacity() > DIRECT_HIT_RETAIN_CAP {
                self.flush_buf.shrink_to(DIRECT_HIT_RETAIN_CAP);
            }
        }
        Ok(())
    }

    /// Evaluate one chunk of Phase-1 hits into `self.out` and `self.deferred`, streaming
    /// finalized mega-hit batches directly into `sink`.
    fn eval_chunk_inner<S>(
        &mut self,
        hits: &mut HitSlab<T::Node>,
        sink: &mut S,
    ) -> Result<(), WalkError>
    where
        S: DirectHitSink,
    {
        if hits.is_empty() == Flag::Raised {
            return Ok(());
        }
        window::sort_cfg_hits_first(&self.program.body.clauses, hits.headers_mut());
        self.record_audit_headers(hits.headers());
        if self.saw_any_hits == Flag::Lowered {
            let (pub_cap, gov_cap) =
                estimate_simple_caps(&self.program.body.clauses, hits.headers());
            if self.has_audit_clauses == Flag::Lowered {
                self.out
                    .published
                    .reserve(pub_cap.saturating_add(gov_cap).min(DIRECT_HIT_RETAIN_CAP));
            } else {
                self.out.published.reserve(pub_cap);
                self.out.governed.reserve(gov_cap);
            }
            self.saw_any_hits = Flag::Raised;
        }
        for &header in hits.headers() {
            let clause_id = header.clause;
            let clause = self
                .program
                .body
                .clauses
                .get(clause_id.0)
                .ok_or(WalkError::Library)?;
            let bindings = hits.bindings_of(header)?;
            let anc_counts = hits.anc_counts_of(header)?;
            if let RowStrategy::Repeated(read) = clause.rows {
                let tree = self.reader.tree;
                let BoundLookup::Found(bound) = row_eval::find_bound(bindings, read.slot) else {
                    continue;
                };
                let anchor = row_eval::find_bound(bindings, Count(0));
                let mut accept = |bytes: SourceBytes<'_>| {
                    let BoundLookup::Found(first) = anchor else {
                        return Ok(());
                    };
                    self.deferred.repeat(clause_id, bytes, first)
                };
                match bound.node {
                    DirectBoundNode::Node(node) => {
                        if let FactBytesMatch::Found(res) =
                            tree.with_fact_bytes(node, read.property, |bytes| {
                                accept(SourceBytes(bytes))
                            })?
                        {
                            res?;
                        }
                    }
                    DirectBoundNode::Token { owner, token } => {
                        let val = tree.token_fact(owner, token, read.property)?;
                        if let FactBytes::Bytes(bytes) = internal::syntax_value_bytes(&val) {
                            accept(SourceBytes(bytes))?;
                        }
                    }
                    DirectBoundNode::Leaf => {}
                }
                continue;
            }
            if clause.rows == RowStrategy::Scalar {
                if self
                    .bufs
                    .eval_simple_clause(self.reader.tree, clause, bindings, anc_counts)?
                    == Flag::Raised
                {
                    let starts = self.bufs.ensure_lines_for_extent(clause.extent);
                    self.reader.record_with_policy(
                        clause,
                        clause_id,
                        bindings,
                        self.source,
                        starts,
                        &mut self.out,
                    )?;
                }
                continue;
            }
            self.reader
                .expand_clause_rows(clause, bindings, anc_counts, &mut self.bufs)?;
            if clause.rows == RowStrategy::Expand {
                self.bufs.populate_lines_for_extent(clause.extent);
            }
            let line_starts = &self.bufs.line_starts;
            self.deferred
                .route_rows(clause, clause_id, &mut self.bufs.rows, |row| {
                    self.reader.record_with_policy(
                        clause,
                        clause_id,
                        &row.bindings,
                        self.source,
                        line_starts,
                        &mut self.out,
                    )
                })?;
        }
        self.drain_governed_chunk()?;
        self.maybe_flush_streamable(sink)?;
        self.maybe_compact_published();
        Ok(())
    }

    /// Evaluate one chunk of Phase-2 exclusion hits directly into `self.out.excluded`.
    fn eval_exclude_chunk_inner(&mut self, hits: &HitSlab<T::Node>) -> Result<(), WalkError> {
        for &header in hits.headers() {
            let clause = self
                .program
                .body
                .clauses
                .get(header.clause.0)
                .ok_or(WalkError::Library)?;
            let bindings = hits.bindings_of(header)?;
            let anc_counts = hits.anc_counts_of(header)?;
            if clause.rows == RowStrategy::Scalar {
                if self
                    .bufs
                    .eval_simple_clause(self.reader.tree, clause, bindings, anc_counts)?
                    == Flag::Raised
                {
                    let starts = self.bufs.ensure_lines_for_extent(clause.extent);
                    extent::record_excluded(clause, bindings, self.source, starts, &mut self.out);
                }
                continue;
            }
            self.reader
                .expand_clause_rows(clause, bindings, anc_counts, &mut self.bufs)?;
            self.bufs.record_excluded_rows(clause, &mut self.out);
        }
        Ok(())
    }
}

impl<G, I, T> EvalStreamServicePort<T::Node> for EvalStream<'_, '_, G, I, T>
where
    G: FlowReachabilityServicePort,
    I: Instruments,
    T: SyntaxTreeServicePort,
{
    fn push_chunk<S>(&mut self, hits: &mut HitSlab<T::Node>, sink: &mut S) -> Result<(), WalkError>
    where
        S: DirectHitSink,
    {
        if hits.is_empty() == Flag::Raised {
            return Ok(());
        }
        self.reader
            .owner
            .instruments
            .measure(EvaluatorPoint::Evaluate.into(), || {
                self.eval_chunk_inner(hits, sink)
            })
    }

    fn has_audit_hits(&self, final_hits: &HitSlab<T::Node>) -> Flag {
        if self.has_audit_clauses == Flag::Lowered || self.has_exclude_deltas == Flag::Lowered {
            return Flag::Lowered;
        }
        if self.saw_audit_hit == Flag::Raised {
            return Flag::Raised;
        }
        if final_hits.headers().iter().any(|hit| {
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

    fn audit_probe_rules(&self) -> Vec<DirectHit> {
        self.seen_rules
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

    fn push_exclude_chunk(&mut self, hits: &HitSlab<T::Node>) -> Result<(), WalkError> {
        if hits.is_empty() == Flag::Raised {
            return Ok(());
        }
        self.reader
            .owner
            .instruments
            .measure(EvaluatorPoint::EvaluateExclusions.into(), || {
                self.eval_exclude_chunk_inner(hits)
            })
    }

    fn is_empty_with(&self, final_hits: &HitSlab<T::Node>) -> Flag {
        if self.saw_any_hits == Flag::Lowered && final_hits.is_empty() == Flag::Raised {
            Flag::Raised
        } else {
            Flag::Lowered
        }
    }

    fn finish<S>(
        mut self,
        final_hits: &mut HitSlab<T::Node>,
        sink: &mut S,
    ) -> Result<Vec<DirectHit>, WalkError>
    where
        S: DirectHitSink,
    {
        self.reader
            .owner
            .instruments
            .measure(EvaluatorPoint::Evaluate.into(), || {
                if final_hits.is_empty() == Flag::Lowered {
                    self.eval_chunk_inner(final_hits, sink)?;
                }
                final_hits.release_bindings();
                let reader = self.reader;
                let source = self.source;
                let out = &mut self.out;
                self.deferred.drain_with(
                    reader.tree,
                    self.program,
                    &mut self.bufs,
                    |clause, cid, row, starts| {
                        let bindings = match &row {
                            DeferredOutput::Row(full) => full.bindings.as_slice(),
                            DeferredOutput::Anchor(anchor) => slice::from_ref(anchor),
                        };
                        reader.record_with_policy(clause, cid, bindings, source, starts, out)
                    },
                )?;
                self.deferred = DeferredQueue::new();
                self.drain_governed_chunk()?;
                self.maybe_flush_streamable(sink)?;
                let comments = if self.out.governed.is_empty() && self.out.audits.is_empty() {
                    &[][..]
                } else {
                    self.reader.tree.comments()
                };
                directives::finalize_hits(
                    &TreeLineSource(self.reader.tree),
                    self.program,
                    self.source,
                    comments,
                    &mut self.bufs.line_starts,
                    self.out,
                )
            })
    }
}
