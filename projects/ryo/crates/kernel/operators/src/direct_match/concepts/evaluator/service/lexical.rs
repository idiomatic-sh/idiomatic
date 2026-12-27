//! Streaming post-structural evaluator operating directly on `LexicalFileServicePort`
//! for rejected files (zero AST nodes, zero fake `SyntaxTreeServicePort`).

use super::super::interface::LexicalEvalStreamServicePort;
use super::super::types::{DirectFactEntry, EvalCtx, EvalReject, FactView, OutState, RecordAction};
use super::extent::LexicalLineSource;
use super::row_eval::{BoundLookup, find_bound};
use super::{EvaluatorPoint, condition, directives, extent};
use crate::direct_match::schema::hit_slab::HitSlab;
use crate::direct_match::schema::internal::DirectBoundNode;
use crate::direct_match::schema::{
    BoundSlot, CompiledClause, CompiledCondition, DirectHit, DirectProgram, FileContext,
    LexicalNoNode, SourceBytes,
};
use instrumentation::Instruments;
use ryo_language::Flag;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_stream::schema::SyntaxValue;
use ryo_language::walk::concepts::syntax_tree::interface::LexicalFileServicePort;
use ryo_table::table::types::Count;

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

    /// Evaluate one chunk of lexical structural hits into `self.out`.
    fn eval_chunk_inner(&mut self, hits: &HitSlab<LexicalNoNode>) -> Result<(), WalkError> {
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
        Ok(())
    }
}

impl<I, L> LexicalEvalStreamServicePort for LexicalEvalStream<'_, I, L>
where
    I: Instruments,
    L: LexicalFileServicePort,
{
    fn push_chunk(&mut self, hits: &mut HitSlab<LexicalNoNode>) -> Result<(), WalkError> {
        if hits.is_empty() == Flag::Raised {
            return Ok(());
        }
        self.instruments
            .measure(EvaluatorPoint::Evaluate.into(), || {
                self.eval_chunk_inner(hits)
            })
    }

    fn is_empty_with(&self, final_hits: &HitSlab<LexicalNoNode>) -> Flag {
        if self.saw_any_hits == Flag::Lowered && final_hits.is_empty() == Flag::Raised {
            Flag::Raised
        } else {
            Flag::Lowered
        }
    }

    fn finish(
        mut self,
        final_hits: &mut HitSlab<LexicalNoNode>,
    ) -> Result<Vec<DirectHit>, WalkError> {
        self.instruments
            .measure(EvaluatorPoint::Evaluate.into(), || {
                if final_hits.is_empty() == Flag::Lowered {
                    self.eval_chunk_inner(final_hits)?;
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
