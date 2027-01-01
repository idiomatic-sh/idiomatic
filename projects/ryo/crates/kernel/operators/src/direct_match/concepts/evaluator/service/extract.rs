//! Stage-1 summary row projection and canonical finalization helpers for `EvaluatorStream`.

use super::super::interface::EvaluatorServicePort;
use super::super::schema::{
    AttributeDecision, AuditRuleSpanKey, BoundLookup, EvalProjectedHit, EvalReject, EvalSpanKey,
    ExcludedKey, ExtractCellOutcome, GovernedHit, HitAnchor, HitKey, ProjectedExtractRow,
    PublishedHit,
};
use super::super::types::{
    AcceptedExtractRow, EvalCtx, ExtractExtentOutcome, ExtractOutState, FactEntry, FactRow,
    RowBindings, WinScalar,
};
use super::{EvaluatorStreamService, condition, extent, policy, row_eval};
use crate::compare::schema::{
    CompiledExtractColumn, CompiledExtractSpec, EvalCell, EvalRow, ExtractedRow,
};
use crate::direct_match::concepts::program_ir::schema::{
    AncCountQuery, CompiledPolicy, DirectBoundNode,
};
use crate::direct_match::concepts::vm_ir::schema::ClauseId;
use crate::direct_match::schema::{BoundSlot, CompiledClause, DirectHit, NodeIdentity};
use rustc_hash::{FxBuildHasher, FxHashSet};
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_stream::schema::{RawComment, SyntaxValue};
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::walk::concepts::syntax_tree::schema::ScopedDirective;
use ryo_language::{Count, Flag, KindBits};
use ryo_plan::compare_plan::types::{CompareCellType, ExtractExpr};
use ryo_plan::pattern_plan::types::{MatchExtent, MatchValue};
use std::mem;
use std::rc::Rc;

/// High-water retain capacity for reusable extraction cell buffers.
const EXTRACT_CELLS_RETAIN_CAP: usize = 32;

/// Materialize one audited directive finding row by sharing `Rc` facts/ancestors and rewriting slot 0's span.
fn build_audit_extract_row<N>(
    template: &AcceptedExtractRow<N>,
    span: EvalSpanKey,
) -> AcceptedExtractRow<N>
where
    N: Copy,
{
    let dir_id = NodeIdentity {
        start: span.start,
        end: span.end,
        kind: KindBits(0_u16),
    };
    let bindings = match &template.row.bindings {
        RowBindings::Owned(vec) => {
            let copied: Vec<BoundSlot<N>> = vec
                .iter()
                .map(|&entry| {
                    if entry.slot == Count(0_usize) {
                        BoundSlot {
                            slot: entry.slot,
                            id: dir_id,
                            start: span.start,
                            end: span.end,
                            field_index: entry.field_index,
                            node: DirectBoundNode::Leaf,
                            anc_ref: entry.anc_ref,
                        }
                    } else {
                        entry
                    }
                })
                .collect();
            RowBindings::Owned(copied)
        }
        RowBindings::Shared(base) => {
            let copied: Vec<BoundSlot<N>> = base
                .iter()
                .map(|&entry| {
                    if entry.slot == Count(0_usize) {
                        BoundSlot {
                            slot: entry.slot,
                            id: dir_id,
                            start: span.start,
                            end: span.end,
                            field_index: entry.field_index,
                            node: DirectBoundNode::Leaf,
                            anc_ref: entry.anc_ref,
                        }
                    } else {
                        entry
                    }
                })
                .collect();
            RowBindings::Owned(copied)
        }
        RowBindings::Overlay {
            base,
            patch_idx,
            patch,
        } => {
            let copied: Vec<BoundSlot<N>> = base
                .iter()
                .enumerate()
                .map(|(idx, &raw)| {
                    let entry = if idx == patch_idx.0 { *patch } else { raw };
                    if entry.slot == Count(0_usize) {
                        BoundSlot {
                            slot: entry.slot,
                            id: dir_id,
                            start: span.start,
                            end: span.end,
                            field_index: entry.field_index,
                            node: DirectBoundNode::Leaf,
                            anc_ref: entry.anc_ref,
                        }
                    } else {
                        entry
                    }
                })
                .collect();
            RowBindings::Owned(copied)
        }
    };
    let facts = template.row.facts.share_into_owned();
    let audit_row = FactRow {
        bindings,
        facts,
        anc_counts: Rc::clone(&template.row.anc_counts),
    };
    AcceptedExtractRow {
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
        row: audit_row,
    }
}

impl<N> ExtractOutState<N>
where
    N: Copy,
{
    /// Record exclusion or earliest-span tracking for `published` without heap allocation.
    pub(super) fn record_extract_extent(
        &mut self,
        clause: &CompiledClause,
        published: &PublishedHit<N>,
    ) -> ExtractExtentOutcome {
        let hit = published.hit;
        let hk = HitKey {
            rule: hit.rule,
            id: hit.id,
        };
        let sk = EvalSpanKey {
            start: hit.start,
            end: hit.end,
        };
        if matches!(
            clause.extent,
            MatchExtent::Exclude(_)
                | MatchExtent::ExcludeSpan(_)
                | MatchExtent::ExcludeLine
                | MatchExtent::ExcludeBounds(..)
        ) {
            self.excluded.extend([ExcludedKey { hit: hk, span: sk }]);
            return ExtractExtentOutcome::Excluded;
        }
        if clause.extent == MatchExtent::First {
            let entry = self.earliest.entry(hk).or_insert(sk);
            if sk < *entry {
                *entry = sk;
            }
        }
        ExtractExtentOutcome::Continue
    }

    /// Filter `governed_hits` and `governed_rows` in place against `excluded` and `earliest`.
    fn prune_governed_exclusions(&mut self) {
        if self.excluded.is_empty() && self.earliest.is_empty() {
            return;
        }
        let len = self.governed_hits.len().min(self.governed_rows.len());
        let mut write = 0_usize;
        for read in 0..len {
            let Some(gov) = self.governed_hits.get(read) else {
                break;
            };
            let hit = gov.published.hit;
            let hit_key = HitKey {
                rule: hit.rule,
                id: hit.id,
            };
            let span_key = EvalSpanKey {
                start: hit.start,
                end: hit.end,
            };
            let allowed = self
                .excluded
                .get(&ExcludedKey {
                    hit: hit_key,
                    span: span_key,
                })
                .is_none()
                && self
                    .earliest
                    .get(&hit_key)
                    .is_none_or(|&earliest| earliest == span_key);
            if allowed {
                if write != read {
                    self.governed_hits.swap(write, read);
                    self.governed_rows.swap(write, read);
                }
                write += 1;
            }
        }
        self.governed_hits.truncate(write);
        if self.governed_hits.capacity() > EXTRACT_CELLS_RETAIN_CAP {
            self.governed_hits
                .shrink_to(EXTRACT_CELLS_RETAIN_CAP.max(self.governed_hits.len()));
        }
        self.governed_rows.truncate(write);
        if self.governed_rows.capacity() > EXTRACT_CELLS_RETAIN_CAP {
            self.governed_rows
                .shrink_to(EXTRACT_CELLS_RETAIN_CAP.max(self.governed_rows.len()));
        }
    }
}

impl<'s, Owner, T, H> EvaluatorStreamService<'s, Owner, T, H>
where
    Owner: EvaluatorServicePort,
    T: SyntaxTreeServicePort,
{
    /// Lazily load scoped directives once per file into `self.extract.out.scoped_directives`.
    fn load_extract_scoped_directives(&mut self) -> &[ScopedDirective] {
        if self.extract.out.scoped_directives_loaded == Flag::Lowered {
            self.tree
                .scoped_directives(&mut self.extract.out.scoped_directives);
            self.extract.out.scoped_directives_loaded = Flag::Raised;
        }
        &self.extract.out.scoped_directives.0
    }

    /// Record one surviving extraction row with canonical attribute, exclusion, and directive tracking.
    pub(super) fn record_extract_with_policy(
        &mut self,
        clause: &'s CompiledClause,
        clause_id: ClauseId,
        row: FactRow<T::Node>,
    ) -> Result<(), WalkError> {
        let EvalProjectedHit::Hit(published) = extent::project(
            clause,
            row.bindings.view(),
            self.source,
            &self.bufs.line_starts,
        ) else {
            return Ok(());
        };
        if self.extract.out.record_extract_extent(clause, &published)
            == ExtractExtentOutcome::Excluded
        {
            return Ok(());
        }
        match &clause.policy {
            CompiledPolicy::Unconditional => {
                self.extract.out.accepted.push(AcceptedExtractRow {
                    clause: clause_id,
                    published,
                    row,
                });
            }
            CompiledPolicy::Comments(_) => {
                self.extract.out.governed_hits.push(GovernedHit {
                    published,
                    clause: clause_id,
                });
                self.extract.out.governed_rows.push(row);
            }
            CompiledPolicy::AuditComments(_) => {
                self.extract.out.audits.push(AcceptedExtractRow {
                    clause: clause_id,
                    published,
                    row,
                });
            }
            CompiledPolicy::SuppressAttributes { owner, .. } => {
                let span =
                    policy::resolve_attribute_span(*owner, row.bindings.view(), published.hit)?;
                let decision = {
                    let dirs = self.load_extract_scoped_directives();
                    policy::decide_scoped_directives(dirs, &clause.policy, span)
                };
                if decision == AttributeDecision::Publish {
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
            let key = AuditRuleSpanKey {
                rule: audit_item.published.hit.rule,
                span: hit.span,
            };
            if !seen_audit.insert(key) {
                continue;
            }
            self.extract
                .out
                .accepted
                .push(build_audit_extract_row(audit_item, hit.span));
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
            if row_eval::has_fact(row.facts.view(), read.slot, read.property) == Flag::Raised {
                continue;
            }
            let BoundLookup::Found(bound) = policy::find_bound_slot(row.bindings.view(), read.slot)
            else {
                return Ok(ExtractCellOutcome::Absent);
            };
            let val = self.read_bound_fact(bound, read.property)?;
            if matches!(val, SyntaxValue::Absent) {
                return Ok(ExtractCellOutcome::Absent);
            }
            row.facts.push_entry(FactEntry {
                slot: read.slot,
                prop: read.property,
                val: Rc::new(val),
            });
        }
        let view = row.bindings.view();
        self.collect_ops_for(&[expr], view);
        self.collect_child_counts_for(&[expr], view);
        let needs_lines = condition::needs_line_index(expr) == Flag::Raised;
        if needs_lines {
            extent::populate_lines(self.source, &mut self.bufs.line_starts);
        }
        let starts = if needs_lines {
            self.bufs.line_starts.as_slice()
        } else {
            &[][..]
        };
        let ctx = EvalCtx {
            bindings: view,
            source: self.source,
            file: self.extract.file,
            line_starts: starts,
            facts: row.facts.view(),
            ops: &self.bufs.eval.ops,
            anc_counts: &row.anc_counts,
            anc_count_queries,
            child_counts: &self.bufs.eval.child_counts,
            window: Err(EvalReject::Undefined),
        };
        let mut rx_idx = Count(0_usize);
        let scalar = match self.bufs.eval.cond_scratch.eval_scalar_owned(
            expr,
            &ctx,
            &col.regexes,
            &mut rx_idx,
        ) {
            Ok(val) => val,
            Err(EvalReject::Undefined | EvalReject::Mismatch) => {
                return Ok(ExtractCellOutcome::Absent);
            }
            Err(EvalReject::LibraryFault) => return Err(WalkError::Library),
        };
        let cell = match (col.cell_type, scalar) {
            (CompareCellType::Number, WinScalar::Number(num)) => EvalCell::Number(num.0),
            (CompareCellType::File, WinScalar::Bytes(bytes)) => {
                let text = String::from_utf8_lossy(bytes.0.as_ref());
                EvalCell::File(Box::from(text.as_ref()))
            }
            (CompareCellType::Text, WinScalar::Bytes(bytes)) => {
                let text = String::from_utf8_lossy(bytes.0.as_ref());
                EvalCell::Text(Box::from(text.as_ref()))
            }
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
        if self.extract.cells.capacity() > EXTRACT_CELLS_RETAIN_CAP {
            self.extract.cells.shrink_to(EXTRACT_CELLS_RETAIN_CAP);
        }
        for col in &spec.columns {
            let outcome = match &col.expr {
                ExtractExpr::EmittedSpan => ExtractCellOutcome::Cell(EvalCell::Span {
                    file: Box::from(self.extract.file.path.0),
                    start: published_hit.start,
                    end: published_hit.end,
                }),
                ExtractExpr::WitnessIdentity => {
                    ExtractCellOutcome::Cell(EvalCell::Witness(published_hit.id))
                }
                ExtractExpr::SlotSpan(slot) => {
                    match policy::find_bound_slot(row.bindings.view(), *slot) {
                        BoundLookup::Found(bound) => ExtractCellOutcome::Cell(EvalCell::Span {
                            file: Box::from(self.extract.file.path.0),
                            start: bound.start,
                            end: bound.end,
                        }),
                        BoundLookup::Absent => ExtractCellOutcome::Absent,
                    }
                }
                ExtractExpr::HullSpan(start_slot, end_slot) => match (
                    policy::find_bound_slot(row.bindings.view(), *start_slot),
                    policy::find_bound_slot(row.bindings.view(), *end_slot),
                ) {
                    (BoundLookup::Found(first), BoundLookup::Found(second)) => {
                        ExtractCellOutcome::Cell(EvalCell::Span {
                            file: Box::from(self.extract.file.path.0),
                            start: first.start.min(second.start),
                            end: first.end.max(second.end),
                        })
                    }
                    _ => ExtractCellOutcome::Absent,
                },
                ExtractExpr::Scalar(expr) => {
                    self.eval_extract_scalar(col, expr, row, anc_count_queries)?
                }
            };
            match outcome {
                ExtractCellOutcome::Absent => return Ok(ProjectedExtractRow::Skip),
                ExtractCellOutcome::Cell(cell) => self.extract.cells.push(cell),
            }
        }
        let row_cells: Box<[EvalCell]> = self.extract.cells.drain(..).collect();
        Ok(ProjectedExtractRow::Row(ExtractedRow {
            relation_index: spec.relation_index,
            row: EvalRow { cells: row_cells },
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
        let excluded = mem::take(&mut self.extract.out.excluded);
        let earliest = mem::take(&mut self.extract.out.earliest);
        let mut out = Vec::with_capacity(accepted.len());
        for mut item in accepted {
            let hit = item.published.hit;
            let hit_key = HitKey {
                rule: hit.rule,
                id: hit.id,
            };
            let span_key = EvalSpanKey {
                start: hit.start,
                end: hit.end,
            };
            if excluded
                .get(&ExcludedKey {
                    hit: hit_key,
                    span: span_key,
                })
                .is_some()
            {
                continue;
            }
            if earliest
                .get(&hit_key)
                .is_some_and(|&first| first != span_key)
            {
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
