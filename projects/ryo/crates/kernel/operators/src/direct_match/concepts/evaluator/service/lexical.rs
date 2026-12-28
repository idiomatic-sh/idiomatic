//! Streaming post-structural evaluator operating directly on `LexicalFileServicePort`
//! for rejected files (zero AST nodes, zero fake `SyntaxTreeServicePort`).

use super::super::interface::LexicalEvalStreamServicePort;
use super::super::types::{
    DirectFactEntry, EvalCtx, EvalReject, FactView, OutState, PublishedHit, RecordAction,
};
use super::extent::LexicalLineSource;
use super::row_eval::{BoundLookup, find_bound};
use super::{EvaluatorPoint, condition, directives, extent};
use crate::direct_match::schema::hit_slab::HitSlab;
use crate::direct_match::schema::internal::{CommentDirectiveGrammar, DirectBoundNode};
use crate::direct_match::schema::{
    BoundSlot, CompiledClause, CompiledCondition, DirectHit, DirectHitSink, DirectProgram,
    FileContext, LexicalNoNode, SourceBytes,
};
use instrumentation::Instruments;
use ryo_language::Flag;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_stream::schema::SyntaxValue;
use ryo_language::walk::concepts::syntax_tree::interface::LexicalFileServicePort;
use ryo_table::table::types::Count;

/// Finalized lexical hit count threshold triggering a bounded deduplicated flush to `DirectHitSink`.
const LEXICAL_DIRECT_HIT_FLUSH_THRESHOLD: usize = 16_384;

/// Maximum retained capacity for lexical streaming hit buffers between chunks.
const LEXICAL_DIRECT_HIT_RETAIN_CAP: usize = 32_768;

/// Streaming lexical-only evaluator for rejected files exposing `LexicalFileServicePort`.
pub(in super::super) struct LexicalEvalStream<'s, I, L> {
    /// Performance instrumentation recorder.
    instruments: &'s I,
    /// Borrowed lexical-only file view.
    lexical: &'s L,
    /// Compiled pack program.
    program: &'s DirectProgram,
    /// File path and metadata context.
    file: FileContext<'s>,
    /// Raw UTF-8 source bytes.
    source: SourceBytes<'s>,
    /// Raised once any non-empty lexical hit chunk has been processed.
    saw_any_hits: Flag,
    /// Accumulated evaluation output (published + comment-governed).
    out: OutState<LexicalNoNode>,
    /// Leading prefix length of `out.published` already partitioned as non-streamable.
    buffered_prefix_len: usize,
    /// Reusable staging buffer used only when flushing `>= LEXICAL_DIRECT_HIT_FLUSH_THRESHOLD` hits.
    streamable: Vec<PublishedHit<LexicalNoNode>>,
    /// Reusable bounded flush buffer projecting deduplicated `streamable` hits into `DirectHit`s.
    flush_buf: Vec<DirectHit>,
    /// Lazily populated physical line-start offsets.
    line_starts: Vec<Count>,
    /// Reusable per-hit materialized token facts.
    direct_facts: Vec<DirectFactEntry>,
    /// Reusable scalar condition scratch.
    cond_scratch: condition::CondEvalScratch<'s>,
}

impl<'s, I, L> LexicalEvalStream<'s, I, L>
where
    I: Instruments,
    L: LexicalFileServicePort,
{
    /// Construct a fresh lexical-only evaluation stream with zero eager allocations.
    pub(super) fn new(
        instruments: &'s I,
        lexical: &'s L,
        program: &'s DirectProgram,
        file: FileContext<'s>,
        source: SourceBytes<'s>,
    ) -> Self {
        Self {
            instruments,
            lexical,
            program,
            file,
            source,
            saw_any_hits: Flag::Lowered,
            out: extent::empty_out(),
            buffered_prefix_len: 0,
            streamable: Vec::new(),
            flush_buf: Vec::new(),
            line_starts: Vec::new(),
            direct_facts: Vec::new(),
            cond_scratch: condition::CondEvalScratch::new(),
        }
    }

    /// Materialize one lexical token fact into `self.direct_facts` if not already loaded.
    fn load_lexical_fact(
        &mut self,
        bindings: &[BoundSlot<LexicalNoNode>],
        slot: Count,
        prop: ryo_language::SyntaxProperty,
    ) -> Result<Flag, WalkError> {
        if self
            .direct_facts
            .iter()
            .any(|entry| entry.slot == slot && entry.prop == prop)
        {
            return Ok(Flag::Raised);
        }
        let BoundLookup::Found(bound) = find_bound(bindings, slot) else {
            return Ok(Flag::Lowered);
        };
        let val = match bound.node {
            DirectBoundNode::Token { token, .. } => self.lexical.token_fact(token, prop)?,
            DirectBoundNode::Leaf | DirectBoundNode::Node(_) => SyntaxValue::Absent,
        };
        if matches!(val, SyntaxValue::Absent) {
            return Ok(Flag::Lowered);
        }
        self.direct_facts.push(DirectFactEntry { slot, prop, val });
        Ok(Flag::Raised)
    }

    /// Evaluate one lexical-only condition against `bindings`.
    fn eval_cond(
        &mut self,
        cond: &'s CompiledCondition,
        bindings: &[BoundSlot<LexicalNoNode>],
    ) -> Result<Flag, WalkError> {
        for read in &cond.reads {
            if self.load_lexical_fact(bindings, read.slot, read.property)? == Flag::Lowered {
                return Ok(Flag::Lowered);
            }
        }
        if cond.meta.needs_lines == Flag::Raised {
            extent::populate_lines(self.source, &mut self.line_starts);
        }
        let ctx = EvalCtx {
            bindings,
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
        match condition::eval_cond(cond, &ctx, &mut self.cond_scratch) {
            Ok(()) => Ok(Flag::Raised),
            Err(EvalReject::Undefined | EvalReject::Mismatch) => Ok(Flag::Lowered),
            Err(EvalReject::LibraryFault) => Err(WalkError::Library),
        }
    }

    /// Evaluate all conjunctive and disjunctive lexical conditions of `clause`.
    fn clause_holds(
        &mut self,
        clause: &'s CompiledClause,
        bindings: &[BoundSlot<LexicalNoNode>],
    ) -> Result<Flag, WalkError> {
        self.direct_facts.clear();
        for cond in &clause.conditions {
            if self.eval_cond(cond, bindings)? == Flag::Lowered {
                return Ok(Flag::Lowered);
            }
        }
        for group in &clause.or_groups {
            let mut group_ok = Flag::Lowered;
            for branch in &group.0 {
                let mut branch_ok = Flag::Raised;
                for cond in branch {
                    if self.eval_cond(cond, bindings)? == Flag::Lowered {
                        branch_ok = Flag::Lowered;
                        break;
                    }
                }
                if branch_ok == Flag::Raised {
                    group_ok = Flag::Raised;
                    break;
                }
            }
            if group_ok == Flag::Lowered {
                return Ok(Flag::Lowered);
            }
        }
        Ok(Flag::Raised)
    }

    /// Partition and flush finalized streamable lexical hits once at least
    /// `LEXICAL_DIRECT_HIT_FLUSH_THRESHOLD` newly finalized hits have accumulated.
    fn maybe_flush_streamable<S>(&mut self, sink: &mut S) -> Result<(), WalkError>
    where
        S: DirectHitSink,
    {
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
        if total.saturating_sub(self.buffered_prefix_len) < LEXICAL_DIRECT_HIT_FLUSH_THRESHOLD {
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
        if !self.streamable.is_empty() {
            directives::dedup_published_in_place(&mut self.streamable);
            self.flush_buf.clear();
            self.flush_buf.reserve(self.streamable.len());
            self.flush_buf
                .extend(self.streamable.iter().map(|pub_hit| pub_hit.hit));
            if !self.flush_buf.is_empty() {
                sink.on_hits(&self.flush_buf)?;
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
    fn eval_chunk_inner<S>(
        &mut self,
        hits: &HitSlab<LexicalNoNode>,
        sink: &mut S,
    ) -> Result<(), WalkError>
    where
        S: DirectHitSink,
    {
        if hits.is_empty() == Flag::Raised {
            return Ok(());
        }
        self.saw_any_hits = Flag::Raised;
        for &header in hits.headers() {
            let cid = header.clause;
            let clause = self
                .program
                .body
                .clauses
                .get(cid.0)
                .ok_or(WalkError::Library)?;
            let bindings = hits.bindings_of(header)?;
            if self.clause_holds(clause, bindings)? == Flag::Raised {
                if extent::extent_needs_lines(clause.extent) == Flag::Raised {
                    extent::populate_lines(self.source, &mut self.line_starts);
                }
                match extent::record_projected(
                    clause,
                    cid,
                    bindings,
                    self.source,
                    &self.line_starts,
                    &mut self.out,
                ) {
                    RecordAction::Done | RecordAction::CheckSuppress { .. } => {}
                }
            }
        }
        self.maybe_flush_streamable(sink)
    }
}

impl<I, L> LexicalEvalStreamServicePort for LexicalEvalStream<'_, I, L>
where
    I: Instruments,
    L: LexicalFileServicePort,
{
    fn push_chunk<S>(
        &mut self,
        hits: &mut HitSlab<LexicalNoNode>,
        sink: &mut S,
    ) -> Result<(), WalkError>
    where
        S: DirectHitSink,
    {
        if hits.is_empty() == Flag::Raised {
            return Ok(());
        }
        self.instruments
            .measure(EvaluatorPoint::Evaluate.into(), || {
                self.eval_chunk_inner(hits, sink)
            })
    }

    fn is_empty_with(&self, final_hits: &HitSlab<LexicalNoNode>) -> Flag {
        if self.saw_any_hits == Flag::Lowered && final_hits.is_empty() == Flag::Raised {
            Flag::Raised
        } else {
            Flag::Lowered
        }
    }

    fn finish<S>(
        mut self,
        final_hits: &mut HitSlab<LexicalNoNode>,
        sink: &mut S,
    ) -> Result<Vec<DirectHit>, WalkError>
    where
        S: DirectHitSink,
    {
        self.instruments
            .measure(EvaluatorPoint::Evaluate.into(), || {
                if final_hits.is_empty() == Flag::Lowered {
                    self.eval_chunk_inner(final_hits, sink)?;
                }
                final_hits.release_bindings();
                let comments = if self.out.governed.is_empty() && self.out.audits.is_empty() {
                    &[][..]
                } else {
                    self.lexical.comments()
                };
                directives::finalize_hits(
                    &LexicalLineSource(self.lexical),
                    self.program,
                    self.source,
                    comments,
                    &mut self.line_starts,
                    self.out,
                )
            })
    }
}
