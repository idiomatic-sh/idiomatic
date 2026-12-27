//! Incremental streaming Phase-2 exclusion (`ExcludeStream`) and Stage-1 extraction (`ExtractStream`).

use super::super::interface::{ExcludeStreamServicePort, ExtractStreamServicePort};
use super::super::types::{EvalSpanKey, ExcludedKey, HitKey, OutState};
use super::deferred::DeferredQueue;
use super::row_eval::RowWorkBufs;
use super::{EvaluatorPoint, EvaluatorReader, EvaluatorService, extent, extract, window};
use crate::compare::schema::{CompiledExtractSpec, ExtractedRow};
use crate::direct_match::concepts::flow_reachability::interface::FlowReachabilityServicePort;
use crate::direct_match::schema::hit_slab::HitSlab;
use crate::direct_match::schema::{DirectHit, DirectProgram, FileContext, SourceBytes};
use instrumentation::Instruments;
use ryo_language::Flag;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::policy::interface::PolicyServicePort;
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;

/// Incremental streaming evaluator for Phase-2 exclusion hits.
pub(in super::super) struct ExcludeStream<'a, 's, Pol, G, I, T>
where
    Pol: PolicyServicePort,
    T: SyntaxTreeServicePort,
{
    /// Borrowed bound evaluator reader.
    reader: &'s EvaluatorReader<'a, EvaluatorService<'a, Pol, G, I>, T>,
    /// Compiled program being evaluated.
    program: &'s DirectProgram,
    /// Full file source bytes.
    source: SourceBytes<'s>,
    /// Accumulated exclusion key set.
    out: OutState<T::Node, Pol::Facts>,
    /// Reusable per-file row evaluation buffers.
    bufs: RowWorkBufs<'s, T::Node>,
}

impl<'a, 's, Pol, G, I, T> ExcludeStream<'a, 's, Pol, G, I, T>
where
    Pol: PolicyServicePort,
    G: FlowReachabilityServicePort,
    I: Instruments,
    T: SyntaxTreeServicePort,
{
    /// Construct an empty Phase-2 exclusion stream.
    pub(super) fn new(
        reader: &'s EvaluatorReader<'a, EvaluatorService<'a, Pol, G, I>, T>,
        program: &'s DirectProgram,
        file: FileContext<'s>,
        source: SourceBytes<'s>,
    ) -> Self {
        Self {
            reader,
            program,
            source,
            out: extent::empty_out(),
            bufs: RowWorkBufs::new(file, source),
        }
    }

    /// Evaluate one chunk of Phase-2 exclusion hits into `self.out.excluded`.
    fn eval_chunk_inner(&mut self, hits: &HitSlab<T::Node>) -> Result<(), WalkError> {
        for &header in hits.headers() {
            let clause = self
                .program
                .body
                .clauses
                .get(header.clause.0)
                .ok_or(WalkError::Library)?;
            let bindings = hits.bindings_of(header)?;
            let anc_counts = hits.anc_counts_of(header)?;
            if window::is_simple_clause(clause) == Flag::Raised {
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

impl<Pol, G, I, T> ExcludeStreamServicePort<T::Node> for ExcludeStream<'_, '_, Pol, G, I, T>
where
    Pol: PolicyServicePort,
    G: FlowReachabilityServicePort,
    I: Instruments,
    T: SyntaxTreeServicePort,
{
    fn push_chunk(&mut self, hits: &HitSlab<T::Node>) -> Result<(), WalkError> {
        if hits.is_empty() == Flag::Raised {
            return Ok(());
        }
        self.reader
            .owner
            .instruments
            .measure(EvaluatorPoint::EvaluateExclusions.into(), || {
                self.eval_chunk_inner(hits)
            })
    }

    fn finish(
        mut self,
        final_hits: &HitSlab<T::Node>,
        published: &mut Vec<DirectHit>,
    ) -> Result<(), WalkError> {
        self.reader
            .owner
            .instruments
            .measure(EvaluatorPoint::EvaluateExclusions.into(), || {
                if final_hits.is_empty() == Flag::Lowered {
                    self.eval_chunk_inner(final_hits)?;
                }
                if !self.out.excluded.is_empty() {
                    published.retain(|hit| {
                        !self.out.excluded.contains(&ExcludedKey {
                            hit: HitKey {
                                rule: hit.rule,
                                id: hit.id,
                            },
                            span: EvalSpanKey {
                                start: hit.start,
                                end: hit.end,
                            },
                        })
                    });
                }
                Ok(())
            })
    }
}

/// Incremental streaming evaluator for Stage-1 extraction hits.
pub(in super::super) struct ExtractStream<'a, 's, Pol, G, I, T>
where
    Pol: PolicyServicePort,
    T: SyntaxTreeServicePort,
{
    /// Borrowed bound evaluator reader.
    reader: &'s EvaluatorReader<'a, EvaluatorService<'a, Pol, G, I>, T>,
    /// Compiled extraction program.
    program: &'s DirectProgram,
    /// Per-clause column extraction specs.
    specs: &'s [CompiledExtractSpec],
    /// File metadata context.
    file: FileContext<'s>,
    /// Full file source bytes.
    source: SourceBytes<'s>,
    /// Raised once any non-empty structural hit chunk has been processed.
    saw_any_hits: Flag,
    /// Accumulated Stage-1 extraction rows and policy/directive state.
    state: extract::ExtractOutState<T::Node, Pol::Facts>,
    /// Deferred file-stream and group-window rows accumulated across chunks.
    deferred: DeferredQueue<T::Node>,
    /// Reusable per-file row evaluation buffers.
    bufs: RowWorkBufs<'s, T::Node>,
}

impl<'a, 's, Pol, G, I, T> ExtractStream<'a, 's, Pol, G, I, T>
where
    Pol: PolicyServicePort,
    G: FlowReachabilityServicePort,
    I: Instruments,
    T: SyntaxTreeServicePort,
{
    /// Construct an empty Stage-1 extraction stream.
    pub(super) fn new(
        reader: &'s EvaluatorReader<'a, EvaluatorService<'a, Pol, G, I>, T>,
        program: &'s DirectProgram,
        specs: &'s [CompiledExtractSpec],
        file: FileContext<'s>,
        source: SourceBytes<'s>,
    ) -> Self {
        Self {
            reader,
            program,
            specs,
            file,
            source,
            saw_any_hits: Flag::Lowered,
            state: extract::ExtractOutState::new(),
            deferred: DeferredQueue::new(),
            bufs: RowWorkBufs::new(file, source),
        }
    }

    /// Evaluate one chunk of Stage-1 extraction hits into `self.state` and `self.deferred`.
    fn eval_chunk_inner(&mut self, hits: &mut HitSlab<T::Node>) -> Result<(), WalkError> {
        if hits.is_empty() == Flag::Raised {
            return Ok(());
        }
        self.saw_any_hits = Flag::Raised;
        window::sort_cfg_hits_first(&self.program.body.clauses, hits.headers_mut());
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
            if window::is_simple_clause(clause) == Flag::Raised {
                if self
                    .bufs
                    .eval_simple_clause(self.reader.tree, clause, bindings, anc_counts)?
                    == Flag::Lowered
                {
                    continue;
                }
                let row = self.bufs.make_simple_extract_row(bindings, anc_counts);
                let starts = self.bufs.ensure_lines_for_extent(clause.extent);
                self.reader.record_extract_with_policy(
                    clause,
                    clause_id,
                    row,
                    self.source,
                    starts,
                    &mut self.state,
                )?;
                continue;
            }
            self.reader
                .expand_clause_rows(clause, bindings, anc_counts, &mut self.bufs)?;
            if window::clause_has_file_stream(clause) == Flag::Lowered
                && clause.has_window == Flag::Lowered
            {
                self.bufs.populate_lines_for_extent(clause.extent);
            }
            let line_starts = &self.bufs.line_starts;
            self.deferred
                .route_rows(clause, clause_id, &mut self.bufs.rows, |row| {
                    self.reader.record_extract_with_policy(
                        clause,
                        clause_id,
                        row,
                        self.source,
                        line_starts,
                        &mut self.state,
                    )
                })?;
        }
        Ok(())
    }
}

impl<Pol, G, I, T> ExtractStreamServicePort<T::Node> for ExtractStream<'_, '_, Pol, G, I, T>
where
    Pol: PolicyServicePort,
    G: FlowReachabilityServicePort,
    I: Instruments,
    T: SyntaxTreeServicePort,
{
    fn push_chunk(&mut self, hits: &mut HitSlab<T::Node>) -> Result<(), WalkError> {
        if hits.is_empty() == Flag::Raised {
            return Ok(());
        }
        self.reader
            .owner
            .instruments
            .measure(EvaluatorPoint::Evaluate.into(), || {
                self.eval_chunk_inner(hits)
            })
    }

    fn is_empty_with(&self, final_hits: &HitSlab<T::Node>) -> Flag {
        if self.saw_any_hits == Flag::Lowered && final_hits.is_empty() == Flag::Raised {
            Flag::Raised
        } else {
            Flag::Lowered
        }
    }

    fn finish(mut self, final_hits: &mut HitSlab<T::Node>) -> Result<Vec<ExtractedRow>, WalkError> {
        self.reader
            .owner
            .instruments
            .measure(EvaluatorPoint::Evaluate.into(), || {
                if final_hits.is_empty() == Flag::Lowered {
                    self.eval_chunk_inner(final_hits)?;
                }
                final_hits.release_bindings();
                let reader = self.reader;
                let source = self.source;
                let state = &mut self.state;
                self.deferred.drain_with(
                    reader.tree,
                    self.program,
                    &mut self.bufs,
                    |clause, cid, row, starts| {
                        reader.record_extract_with_policy(clause, cid, row, source, starts, state)
                    },
                )?;
                let mut out = Vec::new();
                self.state.finalize_and_project(
                    self.reader.tree,
                    self.program,
                    extract::ExtractFinalizeInput {
                        specs: self.specs,
                        file: self.file,
                        source: self.source,
                    },
                    self.bufs.line_starts,
                    &mut out,
                )?;
                Ok(out)
            })
    }
}
