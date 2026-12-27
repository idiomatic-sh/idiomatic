//! Stage-1 summary row projection and canonical finalization helpers for `EvaluatorSessionServicePort::extract`.

use super::super::types::{
    EvalCtx, EvalReject, EvalSpanKey, ExcludedKey, FactEntry, FactRow, FactView, GovernedHit,
    HitAnchor, HitKey, ProjectedHit, PublishedHit, ScopedDirectivesCache, WinScalar,
};
use super::extent::TreeLineSource;
use super::window_eval::StreamEvalScratch;
use super::{condition, directives, extent, row_eval};
use crate::compare::schema::{
    CompareCell, CompareRow, CompiledExtractColumn, CompiledExtractSpec, ExtractedRow,
};
use crate::direct_match::schema::internal::{AncCountQuery, CompiledPolicy, DirectBoundNode};
use crate::direct_match::schema::{
    BoundSlot, ClauseId, CompiledClause, DirectHit, DirectProgram, FileContext, NodeIdentity,
    SourceBytes,
};
use rustc_hash::{FxHashMap, FxHashSet};
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_stream::schema::{RawComment, SyntaxValue};
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::{Count, Flag, KindBits};
use ryo_plan::compare_plan::types::{CompareCellType, ExtractExpr};
use ryo_plan::pattern_plan::types::{MatchExtent, PolicyScope};
use std::rc::Rc;

/// High-water retain capacity for reusable extraction cell buffers.
const EXTRACT_CELLS_RETAIN_CAP: usize = 32;

/// Outcome of evaluating one Stage-1 extraction column.
enum ExtractCellOutcome {
    /// Column value was absent or undefined; skip this row.
    Absent,
    /// Column produced one typed `CompareCell`.
    Cell(CompareCell),
}

/// Candidate surviving extraction row coupled with its projected hit metadata.
pub(super) struct AcceptedExtractRow<N> {
    /// Clause ordinal that produced this row.
    pub(super) clause: ClauseId,
    /// Projected finding span/identity for exclusion and earliest-span filtering.
    pub(super) published: PublishedHit<N>,
    /// Fully evaluated `FactRow` carrying bindings, materialized facts, and ancestor kinds.
    pub(super) row: FactRow<N>,
}

/// Accumulated extraction state mirroring ordinary `OutState` policy, exclusion, and directive tracking.
pub(super) struct ExtractOutState<N> {
    /// Unconditionally or policy-approved surviving rows awaiting exclusion/earliest filtering.
    pub(super) accepted: Vec<AcceptedExtractRow<N>>,
    /// Comment-governed surviving rows awaiting directive suppression filtering.
    pub(super) governed_hits: Vec<GovernedHit<N>>,
    /// Parallel `FactRow`s aligned 1:1 with `governed_hits`.
    pub(super) governed_rows: Vec<FactRow<N>>,
    /// Comment-directive audit clauses awaiting unused/duplicate directive evaluation.
    pub(super) audits: Vec<AcceptedExtractRow<N>>,
    /// Excluded `(HitKey, EvalSpanKey)` entries recorded by `Exclude`/`ExcludeSpan` clauses.
    pub(super) excluded: FxHashSet<ExcludedKey>,
    /// Earliest observed span per `HitKey` for `MatchExtent::First`.
    pub(super) earliest: FxHashMap<HitKey, EvalSpanKey>,
    /// Lazily populated per-file scoped attribute directives.
    pub(super) scoped_directives: ScopedDirectivesCache,
}

impl<N> ExtractOutState<N> {
    /// Construct an empty per-file extraction state accumulator.
    pub(super) fn new() -> Self {
        Self {
            accepted: Vec::new(),
            governed_hits: Vec::new(),
            governed_rows: Vec::new(),
            audits: Vec::new(),
            excluded: FxHashSet::default(),
            earliest: FxHashMap::default(),
            scoped_directives: ScopedDirectivesCache::Unloaded,
        }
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
            let allowed = !self.excluded.contains(&ExcludedKey {
                hit: hit_key,
                span: span_key,
            }) && self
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

    /// Resolve comment directives and audit-comment clauses via the canonical shared `directives` evaluator.
    fn finalize_with_audit<T>(
        &mut self,
        tree: &T,
        program: &DirectProgram,
        source: SourceBytes<'_>,
        comments: &[RawComment],
        line_starts: &mut Vec<Count>,
    ) -> Result<(), WalkError>
    where
        T: SyntaxTreeServicePort<Node = N>,
        N: Copy,
    {
        let audits = std::mem::take(&mut self.audits);
        let governed_hits = std::mem::take(&mut self.governed_hits);
        let governed_rows = std::mem::take(&mut self.governed_rows);
        let audit_clauses: Vec<ClauseId> = audits.iter().map(|item| item.clause).collect();
        let outcome = directives::evaluate_governed_and_audits(
            &TreeLineSource(tree),
            program,
            source,
            comments,
            line_starts,
            &governed_hits,
            &audit_clauses,
        )?;
        for ((gov, row), keep) in governed_hits
            .into_iter()
            .zip(governed_rows)
            .zip(outcome.keep_governed)
        {
            if keep == Flag::Raised {
                self.accepted.push(AcceptedExtractRow {
                    clause: gov.clause,
                    published: gov.published,
                    row,
                });
            }
        }
        let mut seen_audit = FxHashSet::default();
        for (audit_idx, span) in outcome.audit_spans {
            let Some(audit_item) = audits.get(audit_idx.0) else {
                continue;
            };
            if !seen_audit.insert((audit_item.published.hit.rule, span)) {
                continue;
            }
            self.accepted
                .push(build_audit_extract_row(audit_item, span));
        }
        Ok(())
    }

    /// Apply comment-directive suppression, audit comments, exclusions, earliest-span filtering, and project `ExtractedRow`s.
    pub(super) fn finalize_and_project<T>(
        mut self,
        tree: &T,
        program: &DirectProgram,
        input: ExtractFinalizeInput<'_>,
        mut line_starts: Vec<Count>,
        out: &mut Vec<ExtractedRow>,
    ) -> Result<(), WalkError>
    where
        T: SyntaxTreeServicePort<Node = N>,
        N: Copy,
    {
        self.prune_governed_exclusions();
        if !self.audits.is_empty() {
            let comments = tree.comments();
            self.finalize_with_audit(tree, program, input.source, comments, &mut line_starts)?;
        } else if !self.governed_hits.is_empty() {
            let comments = tree.comments();
            let mask = directives::governed_surviving_mask(
                &TreeLineSource(tree),
                program,
                input.source,
                comments,
                &mut line_starts,
                &self.governed_hits,
            )?;
            for ((gov, row), keep) in self
                .governed_hits
                .into_iter()
                .zip(self.governed_rows)
                .zip(mask)
            {
                if keep == Flag::Raised {
                    self.accepted.push(AcceptedExtractRow {
                        clause: gov.clause,
                        published: gov.published,
                        row,
                    });
                }
            }
        } else {
            // Neither audits nor comment-governed rows require directive scanning.
        }

        let mut projector = ExtractProjector {
            tree,
            file: input.file,
            source: input.source,
            line_starts: &mut line_starts,
            out,
            scratch: StreamEvalScratch::new(),
            cells: Vec::with_capacity(8),
        };
        for mut item in self.accepted {
            let hit = item.published.hit;
            let hit_key = HitKey {
                rule: hit.rule,
                id: hit.id,
            };
            let span_key = EvalSpanKey {
                start: hit.start,
                end: hit.end,
            };
            if self.excluded.contains(&ExcludedKey {
                hit: hit_key,
                span: span_key,
            }) {
                continue;
            }
            if self
                .earliest
                .get(&hit_key)
                .is_some_and(|&earliest| earliest != span_key)
            {
                continue;
            }
            let clause = program
                .body
                .clauses
                .get(item.clause.0)
                .ok_or(WalkError::Library)?;
            let spec = input.specs.get(clause.rule.0).ok_or(WalkError::Library)?;
            projector.project_row(spec, &mut item.row, &clause.anc_count_queries)?;
        }
        Ok(())
    }
}

/// Borrowed file metadata, source bytes, and extraction specs for `ExtractOutState::finalize_and_project`.
#[derive(Clone, Copy)]
pub(super) struct ExtractFinalizeInput<'a> {
    /// Compiled Stage-1 extraction specs indexed by rule ordinal.
    pub(super) specs: &'a [CompiledExtractSpec],
    /// File path and attribute metadata.
    pub(super) file: FileContext<'a>,
    /// Raw UTF-8 source bytes.
    pub(super) source: SourceBytes<'a>,
}

/// Decision returned by `record_extract_candidate` when scoped attribute suppression must be checked.
pub(super) enum ExtractRecordAction<'a, N> {
    /// Row was already recorded, deferred to comment directives, excluded, or skipped.
    Done,
    /// Row requires scoped attribute directive evaluation before acceptance.
    CheckSuppress {
        /// Pre-split trimmed target diagnostic names.
        targets: &'a [Box<str>],
        /// Scope anchor (`Finding` or enclosing `Binding(slot)`).
        owner: PolicyScope,
        /// Candidate accepted row awaiting approval.
        cand: AcceptedExtractRow<N>,
    },
}

/// Classify one surviving `FactRow` against extent, exclusion, earliest, and policy state.
pub(super) fn record_extract_candidate<'a, N>(
    clause: &'a CompiledClause,
    cid: ClauseId,
    row: FactRow<N>,
    src: SourceBytes<'_>,
    line_starts: &[Count],
    out: &mut ExtractOutState<N>,
) -> ExtractRecordAction<'a, N>
where
    N: Copy,
{
    let ProjectedHit::Hit(published) = extent::project(clause, &row.bindings, src, line_starts)
    else {
        return ExtractRecordAction::Done;
    };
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
        MatchExtent::Exclude(_) | MatchExtent::ExcludeSpan(_)
    ) {
        out.excluded.extend([ExcludedKey { hit: hk, span: sk }]);
        return ExtractRecordAction::Done;
    }
    if clause.extent == MatchExtent::First {
        let entry = out.earliest.entry(hk).or_insert(sk);
        if sk < *entry {
            *entry = sk;
        }
    }
    match &clause.policy {
        CompiledPolicy::Unconditional => {
            out.accepted.push(AcceptedExtractRow {
                clause: cid,
                published,
                row,
            });
            ExtractRecordAction::Done
        }
        CompiledPolicy::Comments(_) => {
            out.governed_hits.push(GovernedHit {
                published,
                clause: cid,
            });
            out.governed_rows.push(row);
            ExtractRecordAction::Done
        }
        CompiledPolicy::AuditComments(_) => {
            out.audits.push(AcceptedExtractRow {
                clause: cid,
                published,
                row,
            });
            ExtractRecordAction::Done
        }
        CompiledPolicy::SuppressAttributes { targets, owner } => {
            ExtractRecordAction::CheckSuppress {
                targets,
                owner: *owner,
                cand: AcceptedExtractRow {
                    clause: cid,
                    published,
                    row,
                },
            }
        }
    }
}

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
    let bindings: Vec<BoundSlot<N>> = template
        .row
        .bindings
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
    let facts: Vec<FactEntry> = template.row.facts.iter().map(FactEntry::share).collect();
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

/// Reusable projector turning surviving Stage-1 `FactRow`s into `ExtractedRow`s with zero per-row scratch allocations.
struct ExtractProjector<'a, 't, 'o, T: SyntaxTreeServicePort> {
    /// Live syntax tree for lazy fact/operator reads.
    tree: &'t T,
    /// File metadata for `file` / `span` columns.
    file: FileContext<'t>,
    /// Raw UTF-8 source bytes.
    source: SourceBytes<'t>,
    /// Lazy line-start index buffer.
    line_starts: &'o mut Vec<Count>,
    /// Output vector receiving projected `ExtractedRow`s.
    out: &'o mut Vec<ExtractedRow>,
    /// Reusable operator/child-count evaluation scratch buffers.
    scratch: StreamEvalScratch<'a, T::Node>,
    /// Reusable cell accumulator for one projected row.
    cells: Vec<CompareCell>,
}

impl<'a, T> ExtractProjector<'a, '_, '_, T>
where
    T: SyntaxTreeServicePort,
{
    /// Evaluate one scalar `ExtractExpr::Scalar` column against bound slots, lazy facts, and child counts.
    fn eval_scalar(
        &mut self,
        col: &'a CompiledExtractColumn,
        expr: &'a ryo_plan::pattern_plan::types::MatchValue,
        row: &mut FactRow<T::Node>,
        anc_count_queries: &[AncCountQuery],
    ) -> Result<ExtractCellOutcome, WalkError> {
        for read in &col.reads {
            if row_eval::has_fact(&row.facts, read.slot, read.property) == Flag::Raised {
                continue;
            }
            let row_eval::BoundLookup::Found(bound) =
                row_eval::find_bound(&row.bindings, read.slot)
            else {
                return Ok(ExtractCellOutcome::Absent);
            };
            let val = match bound.node {
                DirectBoundNode::Node(node) => self.tree.fact(node, read.property)?,
                DirectBoundNode::Token { owner, token } => {
                    self.tree.token_fact(owner, token, read.property)?
                }
                DirectBoundNode::Leaf => SyntaxValue::Absent,
            };
            if matches!(val, SyntaxValue::Absent) {
                return Ok(ExtractCellOutcome::Absent);
            }
            row.facts.push(FactEntry {
                slot: read.slot,
                prop: read.property,
                val: Rc::new(val),
            });
        }
        self.scratch
            .collect_ops_for(self.tree, &[expr], &row.bindings);
        self.scratch
            .collect_child_counts_for(self.tree, &[expr], &row.bindings);
        let starts = if condition::needs_line_index(expr) == Flag::Raised {
            extent::ensure_lines(self.source, self.line_starts)
        } else {
            &[][..]
        };
        let ctx = EvalCtx {
            bindings: &row.bindings,
            source: self.source,
            file: self.file,
            line_starts: starts,
            facts: FactView::Shared(&row.facts),
            ops: &self.scratch.ops,
            anc_counts: &row.anc_counts,
            anc_count_queries,
            child_counts: &self.scratch.child_counts,
            window: Err(EvalReject::Undefined),
        };
        let mut rx_idx = Count(0_usize);
        let scalar = match condition::eval_scalar_owned(
            expr,
            &ctx,
            &col.regexes,
            &mut rx_idx,
            &mut self.scratch.cond_scratch,
        ) {
            Ok(val) => val,
            Err(EvalReject::Undefined | EvalReject::Mismatch) => {
                return Ok(ExtractCellOutcome::Absent);
            }
            Err(EvalReject::LibraryFault) => return Err(WalkError::Library),
        };
        let cell = match (col.cell_type, scalar) {
            (CompareCellType::Number, WinScalar::Number(num)) => CompareCell::Number(num.0),
            (CompareCellType::File, WinScalar::Bytes(bytes)) => {
                let text = String::from_utf8_lossy(bytes.as_ref());
                CompareCell::File(Box::from(text.as_ref()))
            }
            (CompareCellType::Text, WinScalar::Bytes(bytes)) => {
                let text = String::from_utf8_lossy(bytes.as_ref());
                CompareCell::Text(Box::from(text.as_ref()))
            }
            _ => return Ok(ExtractCellOutcome::Absent),
        };
        Ok(ExtractCellOutcome::Cell(cell))
    }

    /// Project one surviving Stage-1 match row into an `ExtractedRow` if every column evaluates cleanly.
    fn project_row(
        &mut self,
        spec: &'a CompiledExtractSpec,
        row: &mut FactRow<T::Node>,
        anc_count_queries: &[AncCountQuery],
    ) -> Result<(), WalkError> {
        self.cells.clear();
        if self.cells.capacity() > EXTRACT_CELLS_RETAIN_CAP {
            self.cells.shrink_to(EXTRACT_CELLS_RETAIN_CAP);
        }
        for col in &spec.columns {
            let outcome = match &col.expr {
                ExtractExpr::SlotSpan(slot) => match row_eval::find_bound(&row.bindings, *slot) {
                    row_eval::BoundLookup::Found(bound) => {
                        ExtractCellOutcome::Cell(CompareCell::Span {
                            file: Box::from(self.file.path.0),
                            start: bound.start,
                            end: bound.end,
                        })
                    }
                    row_eval::BoundLookup::Absent => ExtractCellOutcome::Absent,
                },
                ExtractExpr::HullSpan(start_slot, end_slot) => {
                    match (
                        row_eval::find_bound(&row.bindings, *start_slot),
                        row_eval::find_bound(&row.bindings, *end_slot),
                    ) {
                        (
                            row_eval::BoundLookup::Found(first),
                            row_eval::BoundLookup::Found(second),
                        ) => ExtractCellOutcome::Cell(CompareCell::Span {
                            file: Box::from(self.file.path.0),
                            start: first.start.min(second.start),
                            end: first.end.max(second.end),
                        }),
                        _ => ExtractCellOutcome::Absent,
                    }
                }
                ExtractExpr::Scalar(expr) => self.eval_scalar(col, expr, row, anc_count_queries)?,
            };
            match outcome {
                ExtractCellOutcome::Absent => return Ok(()),
                ExtractCellOutcome::Cell(cell) => self.cells.push(cell),
            }
        }
        let cells: Box<[CompareCell]> = self.cells.drain(..).collect();
        self.out.push(ExtractedRow {
            relation_index: spec.relation_index,
            row: CompareRow { cells },
        });
        Ok(())
    }
}
