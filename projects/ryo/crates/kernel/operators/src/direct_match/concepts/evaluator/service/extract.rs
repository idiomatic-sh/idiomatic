//! Stage-1 summary row chunk evaluation, policy tracking, and projection for `EvaluatorStreamService`.

use super::super::interface::EvaluatorServicePort;
use super::super::schema::{
    AttributeDecision, AuditRuleSpanKey, BindingSlotPos, BoundLookup, EvalProjectedHit, EvalReject,
    EvalSpanKey, ExtractCellOutcome, GovernedHit, HitAnchor, ProjectedExtractRow, PublishedHit,
    SimpleClauseOutcome,
};
use super::super::types::{
    AcceptedExtractRow, DeferredOutput, DeferredQueue, ExtentTrack, ExtractExtentOutcome,
    ExtractOutState, FactRow, FactView, WinScalar,
};
use super::{EvaluatorStreamService, extent, policy, window};
use crate::compare::schema::{
    CompiledExtractColumn, CompiledExtractSpec, EvalCell, EvalRow, ExtractedRow,
};
use crate::direct_match::concepts::matched_hits::schema::MatchedHits;
use crate::direct_match::concepts::program_ir::schema::{
    AncCountQuery, CompiledPolicy, DirectBoundNode, RowStrategy,
};
use crate::direct_match::concepts::vm_ir::schema::ClauseId;
use crate::direct_match::schema::{BoundSlot, CompiledClause, DirectHit, NodeIdentity};
use rustc_hash::{FxBuildHasher, FxHashSet};
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_stream::schema::{RawComment, SyntaxValue};
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::{Count, Flag, KindBits};
use ryo_plan::compare_plan::types::{CompareCellType, ExtractExpr};
use ryo_plan::pattern_plan::types::MatchValue;
use std::mem;

/// High-water retain capacity for reusable extraction cell and row buffers.
const EXTRACT_RETAIN_CAP: usize = 64;

impl<N> ExtractOutState<N>
where
    N: Copy,
{
    /// Total count of surviving `FactRow`s currently referencing per-file flat pools.
    #[inline]
    fn retained_row_count(&self) -> Count {
        Count(self.accepted.len() + self.governed_rows.len() + self.audits.len())
    }

    /// Filter `governed_hits` and `governed_rows` in place against `excluded` and `earliest`.
    fn prune_governed_exclusions(&mut self) {
        if self.track.has_filters() == Flag::Lowered {
            return;
        }
        let len = self.governed_hits.len().min(self.governed_rows.len());
        let mut write = 0_usize;
        for read in 0..len {
            let Some(gov) = self.governed_hits.get(read) else {
                break;
            };
            if self.track.hit_survives(gov.published.hit) == Flag::Raised {
                if write != read {
                    self.governed_hits.swap(write, read);
                    self.governed_rows.swap(write, read);
                }
                write += 1;
            }
        }
        self.governed_hits.truncate(write);
        if self.governed_hits.capacity() > EXTRACT_RETAIN_CAP {
            self.governed_hits
                .shrink_to(EXTRACT_RETAIN_CAP.max(self.governed_hits.len()));
        }
        self.governed_rows.truncate(write);
        if self.governed_rows.capacity() > EXTRACT_RETAIN_CAP {
            self.governed_rows
                .shrink_to(EXTRACT_RETAIN_CAP.max(self.governed_rows.len()));
        }
    }
}

impl<'s, Owner, T, H> EvaluatorStreamService<'s, Owner, T, H>
where
    Owner: EvaluatorServicePort,
    T: SyntaxTreeServicePort,
{
    /// Materialize one audited directive finding row by overlaying slot 0's span with zero `Rc`.
    fn build_audit_extract_row(
        &mut self,
        template: &AcceptedExtractRow<T::Node>,
        span: EvalSpanKey,
    ) -> Result<AcceptedExtractRow<T::Node>, WalkError> {
        let dir_id = NodeIdentity {
            start: span.start,
            end: span.end,
            kind: KindBits(0_u16),
        };
        let slot0_pos = template
            .row
            .bindings
            .slot_pos(&self.bufs.binding_pool, Count(0));
        let bindings = if let BindingSlotPos::At(patch_idx) = slot0_pos
            && let BoundLookup::Found(entry) = template
                .row
                .bindings
                .get_at(&self.bufs.binding_pool, patch_idx)
        {
            let base = self
                .bufs
                .prepare_overlay_base(template.row.bindings, slot0_pos)?;
            let patch = BoundSlot {
                slot: entry.slot,
                id: dir_id,
                start: span.start,
                end: span.end,
                field_index: entry.field_index,
                node: DirectBoundNode::Leaf,
                anc_ref: entry.anc_ref,
            };
            policy::overlay_bindings(&mut self.bufs.binding_pool, base, patch_idx, patch)?
        } else {
            template.row.bindings
        };
        Ok(AcceptedExtractRow {
            clause: template.clause,
            published: PublishedHit {
                hit: DirectHit {
                    rule: template.published.hit.rule,
                    id: dir_id,
                    start: span.start,
                    end: span.end,
                },
                anchor: HitAnchor::Leaf,
            },
            row: FactRow {
                bindings,
                facts: template.row.facts,
                anc_counts: template.row.anc_counts,
            },
        })
    }

    /// Record one surviving extraction row with canonical attribute, exclusion, and directive tracking.
    fn record_extract_with_policy(
        &mut self,
        clause: &'s CompiledClause,
        clause_id: ClauseId,
        row: FactRow<T::Node>,
    ) -> Result<(), WalkError> {
        let view = row.bindings.view(&self.bufs.binding_pool);
        let EvalProjectedHit::Hit(published) =
            extent::project(clause, view, self.bufs.source, &self.bufs.line_starts)
        else {
            return Ok(());
        };
        if self
            .extract
            .out
            .track
            .record_extent(clause.extent, published.hit)
            == ExtractExtentOutcome::Excluded
        {
            return Ok(());
        }
        match &clause.policy {
            CompiledPolicy::Unconditional => self.extract.out.accepted.push(AcceptedExtractRow {
                clause: clause_id,
                published,
                row,
            }),
            CompiledPolicy::Comments(_) => {
                self.extract.out.governed_hits.push(GovernedHit {
                    published,
                    clause: clause_id,
                });
                self.extract.out.governed_rows.push(row);
            }
            CompiledPolicy::AuditComments(_) => self.extract.out.audits.push(AcceptedExtractRow {
                clause: clause_id,
                published,
                row,
            }),
            CompiledPolicy::SuppressAttributes { owner, .. } => {
                let span = policy::resolve_attribute_span(*owner, view, published.hit)?;
                if self.extract.out.track.scoped_directives_loaded == Flag::Lowered {
                    self.tree
                        .scoped_directives(&mut self.extract.out.track.scoped_directives);
                    self.extract.out.track.scoped_directives_loaded = Flag::Raised;
                }
                if policy::decide_scoped_directives(
                    &self.extract.out.track.scoped_directives.0,
                    &clause.policy,
                    span,
                ) == AttributeDecision::Publish
                {
                    self.extract.out.accepted.push(AcceptedExtractRow {
                        clause: clause_id,
                        published,
                        row,
                    });
                }
            }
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
        if rows.capacity() > EXTRACT_RETAIN_CAP {
            rows.shrink_to(EXTRACT_RETAIN_CAP);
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
            let pool_mark = self.bufs.pool_mark();
            let out_before = self.extract.out.retained_row_count();
            if clause.rows == RowStrategy::Scalar {
                let SimpleClauseOutcome::Accept(facts) =
                    self.eval_simple_clause(clause, bindings, anc_counts)?
                else {
                    self.bufs.rewind_fact_pool(pool_mark.facts);
                    continue;
                };
                let row = self.bufs.push_row_slices(bindings, anc_counts, facts)?;
                self.bufs.populate_lines_for_extent(clause.extent);
                self.record_extract_with_policy(clause, clause_id, row)?;
                if self.extract.out.retained_row_count() == out_before {
                    self.bufs.rewind_pools(pool_mark);
                }
                continue;
            }
            self.expand_clause_rows(clause, bindings, anc_counts)?;
            if self.bufs.rows.is_empty() {
                self.bufs.rewind_pools(pool_mark);
                continue;
            }
            if clause.rows == RowStrategy::Expand {
                self.bufs.populate_lines_for_extent(clause.extent);
            }
            let escaped = self.extract.deferred.route_rows(
                clause,
                clause_id,
                &self.bufs.binding_pool,
                &mut self.bufs.rows,
            )?;
            if !self.bufs.rows.is_empty() {
                self.emit_expanded_extract_rows(clause, clause_id)?;
            }
            if escaped == Flag::Lowered && self.extract.out.retained_row_count() == out_before {
                self.bufs.rewind_pools(pool_mark);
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

    /// Resolve comment directives and audit-comment clauses via the canonical shared evaluator.
    fn finalize_extract_with_audit(&mut self, comments: &[RawComment]) -> Result<(), WalkError> {
        let audits = mem::take(&mut self.extract.out.audits);
        let governed_hits = mem::take(&mut self.extract.out.governed_hits);
        let governed_rows = mem::take(&mut self.extract.out.governed_rows);
        let audit_clauses: Vec<ClauseId> = audits.iter().map(|item| item.clause).collect();
        let outcome =
            self.evaluate_governed_and_audits_tree(comments, &governed_hits, &audit_clauses)?;
        for ((gov, row), keep) in governed_hits
            .into_iter()
            .zip(governed_rows)
            .zip(outcome.keep_governed)
        {
            if keep == Flag::Raised {
                self.extract.out.accepted.push(AcceptedExtractRow {
                    clause: gov.clause,
                    published: gov.published,
                    row,
                });
            }
        }
        let mut seen_audit: FxHashSet<AuditRuleSpanKey> = FxHashSet::with_hasher(FxBuildHasher);
        for hit in outcome.audit_spans {
            let Some(audit_item) = audits.get(hit.audit_idx.0) else {
                continue;
            };
            if seen_audit.insert(AuditRuleSpanKey {
                rule: audit_item.published.hit.rule,
                span: hit.span,
            }) {
                let audit_row = self.build_audit_extract_row(audit_item, hit.span)?;
                self.extract.out.accepted.push(audit_row);
            }
        }
        Ok(())
    }

    /// Evaluate one scalar `ExtractExpr::Scalar` column against bound slots, lazy facts, and child counts.
    fn eval_extract_scalar(
        &mut self,
        col: &'s CompiledExtractColumn,
        expr: &'s MatchValue,
        row: &mut FactRow<T::Node>,
        anc_count_queries: &[AncCountQuery],
    ) -> Result<ExtractCellOutcome, WalkError> {
        for read in &col.reads {
            let fact_view = FactView::Pool {
                pool: &self.bufs.fact_pool,
                head: row.facts,
            };
            if fact_view.has(read.slot, read.property) == Flag::Raised {
                continue;
            }
            let BoundLookup::Found(bound) =
                policy::find_bound_slot(row.bindings.view(&self.bufs.binding_pool), read.slot)
            else {
                return Ok(ExtractCellOutcome::Absent);
            };
            let val = self.read_bound_fact(bound, read.property)?;
            if matches!(val, SyntaxValue::Absent) {
                return Ok(ExtractCellOutcome::Absent);
            }
            row.facts = self
                .bufs
                .push_fact(row.facts, read.slot, read.property, val)?;
        }
        let mut rx_idx = Count(0_usize);
        let scalar =
            match self.eval_row_scalar(expr, *row, anc_count_queries, &col.regexes, &mut rx_idx) {
                Ok(val) => val,
                Err(EvalReject::Undefined | EvalReject::Mismatch) => {
                    return Ok(ExtractCellOutcome::Absent);
                }
                Err(EvalReject::LibraryFault) => return Err(WalkError::Library),
            };
        let cell = match (col.cell_type, scalar) {
            (CompareCellType::Number, WinScalar::Number(num)) => EvalCell::Number(num.0),
            (CompareCellType::File, WinScalar::Bytes(bytes)) => EvalCell::File(Box::from(
                String::from_utf8_lossy(bytes.0.as_ref()).as_ref(),
            )),
            (CompareCellType::Text, WinScalar::Bytes(bytes)) => EvalCell::Text(Box::from(
                String::from_utf8_lossy(bytes.0.as_ref()).as_ref(),
            )),
            _ => return Ok(ExtractCellOutcome::Absent),
        };
        Ok(ExtractCellOutcome::Cell(cell))
    }

    /// Project one surviving Stage-1 match row into an `ExtractedRow` if every column evaluates cleanly.
    fn project_extract_row(
        &mut self,
        spec: &'s CompiledExtractSpec,
        published_hit: DirectHit,
        row: &mut FactRow<T::Node>,
        anc_count_queries: &[AncCountQuery],
    ) -> Result<ProjectedExtractRow, WalkError> {
        self.extract.cells.clear();
        if self.extract.cells.capacity() > EXTRACT_RETAIN_CAP {
            self.extract.cells.shrink_to(EXTRACT_RETAIN_CAP);
        }
        let path = self.bufs.file.path.0;
        for col in &spec.columns {
            let outcome = match &col.expr {
                ExtractExpr::EmittedSpan => ExtractCellOutcome::Cell(EvalCell::Span {
                    file: Box::from(path),
                    start: published_hit.start,
                    end: published_hit.end,
                }),
                ExtractExpr::WitnessIdentity => {
                    ExtractCellOutcome::Cell(EvalCell::Witness(published_hit.id))
                }
                ExtractExpr::SlotSpan(slot) => {
                    match policy::find_bound_slot(row.bindings.view(&self.bufs.binding_pool), *slot)
                    {
                        BoundLookup::Found(bound) => ExtractCellOutcome::Cell(EvalCell::Span {
                            file: Box::from(path),
                            start: bound.start,
                            end: bound.end,
                        }),
                        BoundLookup::Absent => ExtractCellOutcome::Absent,
                    }
                }
                ExtractExpr::HullSpan(start_slot, end_slot) => {
                    let view = row.bindings.view(&self.bufs.binding_pool);
                    match (
                        policy::find_bound_slot(view, *start_slot),
                        policy::find_bound_slot(view, *end_slot),
                    ) {
                        (BoundLookup::Found(first), BoundLookup::Found(second)) => {
                            ExtractCellOutcome::Cell(EvalCell::Span {
                                file: Box::from(path),
                                start: first.start.min(second.start),
                                end: first.end.max(second.end),
                            })
                        }
                        _ => ExtractCellOutcome::Absent,
                    }
                }
                ExtractExpr::Scalar(expr) => {
                    self.eval_extract_scalar(col, expr, row, anc_count_queries)?
                }
            };
            match outcome {
                ExtractCellOutcome::Absent => return Ok(ProjectedExtractRow::Skip),
                ExtractCellOutcome::Cell(cell) => self.extract.cells.push(cell),
            }
        }
        Ok(ProjectedExtractRow::Row(ExtractedRow {
            relation_index: spec.relation_index,
            row: EvalRow {
                cells: self.extract.cells.drain(..).collect(),
            },
        }))
    }

    /// Apply comment-directive suppression, audit comments, exclusions, earliest-span filtering, and project rows.
    pub(super) fn finalize_and_project_extract(&mut self) -> Result<Vec<ExtractedRow>, WalkError> {
        self.extract.out.prune_governed_exclusions();
        if !self.extract.out.audits.is_empty() {
            let comments = self.tree.comments();
            self.finalize_extract_with_audit(comments)?;
        } else if !self.extract.out.governed_hits.is_empty() {
            let comments = self.tree.comments();
            let governed_hits = mem::take(&mut self.extract.out.governed_hits);
            let governed_rows = mem::take(&mut self.extract.out.governed_rows);
            let mask = self.governed_surviving_mask_tree(comments, &governed_hits)?;
            for ((gov, row), keep) in governed_hits.into_iter().zip(governed_rows).zip(mask) {
                if keep == Flag::Raised {
                    self.extract.out.accepted.push(AcceptedExtractRow {
                        clause: gov.clause,
                        published: gov.published,
                        row,
                    });
                }
            }
        } else {
            // Neither audits nor comment-governed rows require directive scanning.
        }
        let accepted = mem::take(&mut self.extract.out.accepted);
        let track = mem::replace(&mut self.extract.out.track, ExtentTrack::empty());
        let mut out = Vec::with_capacity(accepted.len());
        for mut item in accepted {
            let hit = item.published.hit;
            if track.hit_survives(hit) == Flag::Lowered {
                continue;
            }
            let clause = self
                .program
                .body
                .clauses
                .get(item.clause.0)
                .ok_or(WalkError::Library)?;
            let spec = self
                .extract
                .specs
                .get(clause.rule.0)
                .ok_or(WalkError::Library)?;
            if let ProjectedExtractRow::Row(projected) =
                self.project_extract_row(spec, hit, &mut item.row, &clause.anc_count_queries)?
            {
                out.push(projected);
            }
        }
        Ok(out)
    }
}
