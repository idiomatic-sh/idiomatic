//! Incremental streaming Phase-2 exclusion finalization and Stage-1 extraction for `EvaluatorStreamService`.

use super::super::interface::EvaluatorServicePort;
use super::super::schema::{EvalSpanKey, ExcludedKey, HitKey};
use super::super::types::{DeferredOutput, DeferredQueue};
use super::{EvaluatorStreamService, policy, window};
use crate::compare::schema::ExtractedRow;
use crate::direct_match::concepts::matched_hits::schema::MatchedHits;
use crate::direct_match::concepts::program_ir::schema::RowStrategy;
use crate::direct_match::concepts::vm_ir::schema::ClauseId;
use crate::direct_match::schema::{CompiledClause, DirectHit};
use rustc_hash::FxHashSet;
use ryo_language::Flag;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use std::mem;

/// Test whether `hit` is present in `excluded`.
#[inline]
fn hit_is_excluded(excluded: &FxHashSet<ExcludedKey>, hit: DirectHit) -> Flag {
    if excluded.contains(&ExcludedKey {
        hit: HitKey {
            rule: hit.rule,
            id: hit.id,
        },
        span: EvalSpanKey {
            start: hit.start,
            end: hit.end,
        },
    }) {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

impl<'s, Owner, T, F> EvaluatorStreamService<'s, Owner, T, F>
where
    Owner: EvaluatorServicePort,
    T: SyntaxTreeServicePort,
    F: FnMut(&[DirectHit]) -> Result<(), WalkError>,
{
    /// Evaluate any remaining exclusion hits and filter excluded entries out of `published`.
    pub(super) fn finish_exclude_stream(
        mut self,
        final_hits: &MatchedHits<T::Node>,
        published: &mut Vec<DirectHit>,
    ) -> Result<(), WalkError> {
        if policy::hits_is_empty(final_hits) == Flag::Lowered {
            self.eval_exclude_chunk_inner(final_hits)?;
        }
        if !self.eval.out.excluded.is_empty() {
            let excluded = &self.eval.out.excluded;
            published.retain(|&hit| hit_is_excluded(excluded, hit) == Flag::Lowered);
        }
        Ok(())
    }

    /// Emit expanded immediate extraction rows from `self.bufs.rows` for `clause`.
    fn emit_expanded_extract_rows(
        &mut self,
        clause: &'s CompiledClause,
        clause_id: ClauseId,
    ) -> Result<(), WalkError> {
        let mut rows = mem::take(&mut self.bufs.rows);
        let res = rows
            .drain(..)
            .try_for_each(|row| self.record_extract_with_policy(clause, clause_id, row));
        if rows.capacity() > 64 {
            rows.shrink_to(64);
        }
        self.bufs.rows = rows;
        res
    }

    /// Evaluate one chunk of Stage-1 extraction hits into `self.extract.out` and `self.extract.deferred`.
    pub(super) fn eval_extract_chunk(
        &mut self,
        hits: &mut MatchedHits<T::Node>,
    ) -> Result<(), WalkError> {
        if policy::hits_is_empty(hits) == Flag::Raised {
            return Ok(());
        }
        self.extract.saw_any_hits = Flag::Raised;
        window::sort_cfg_hits_first(&self.program.body.clauses, &mut hits.headers);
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
            if clause.rows == RowStrategy::Scalar {
                if self.eval_simple_clause(clause, bindings, anc_counts)? == Flag::Lowered {
                    continue;
                }
                let row = self.bufs.make_simple_extract_row(bindings, anc_counts);
                self.bufs.populate_lines_for_extent(clause.extent);
                self.record_extract_with_policy(clause, clause_id, row)?;
                continue;
            }
            self.expand_clause_rows(clause, bindings, anc_counts)?;
            if clause.rows == RowStrategy::Expand {
                self.bufs.populate_lines_for_extent(clause.extent);
            }
            self.extract
                .deferred
                .route_rows(clause, clause_id, &mut self.bufs.rows)?;
            if !self.bufs.rows.is_empty() {
                self.emit_expanded_extract_rows(clause, clause_id)?;
            }
        }
        Ok(())
    }

    /// Evaluate remaining Stage-1 hits, drain deferred rows, and project typed `ExtractedRow`s.
    pub(super) fn finish_extract_stream(
        mut self,
        final_hits: &mut MatchedHits<T::Node>,
    ) -> Result<Vec<ExtractedRow>, WalkError> {
        if policy::hits_is_empty(final_hits) == Flag::Lowered {
            self.eval_extract_chunk(final_hits)?;
        }
        policy::release_hit_bindings(final_hits);
        let deferred = mem::replace(&mut self.extract.deferred, DeferredQueue::empty());
        for ready in self.evaluate_deferred(deferred)? {
            let clause = self
                .program
                .body
                .clauses
                .get(ready.clause.0)
                .ok_or(WalkError::Library)?;
            let DeferredOutput::Row(row) = ready.output else {
                return Err(WalkError::Library);
            };
            self.bufs.populate_lines_for_extent(clause.extent);
            self.record_extract_with_policy(clause, ready.clause, row)?;
        }
        self.finalize_and_project_extract()
    }
}
