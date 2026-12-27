//! Stage-1 summary row projection and canonical finalization helpers for `EvaluatorSessionServicePort::extract`.

use super::super::types::{
    EvalCtx, EvalReject, EvalSpanKey, ExcludedKey, FactEntry, FactRow, GovernedHit, HitKey,
    OpEntry, PolicyCache, ProjectedHit, PublishedHit, Scalar,
};
use super::{condition, directives, extent, row_eval, window_eval};
use crate::compare::schema::{
    CompareCell, CompareRow, CompiledExtractColumn, CompiledExtractSpec, ExtractedRow,
};
use crate::direct_match::schema::internal::{
    AncCountQuery, CompiledPolicy, DirectBoundNode, SlotAncCount,
};
use crate::direct_match::schema::{
    BoundSlot, ClauseId, CompiledClause, DirectHit, DirectProgram, FileContext, NodeIdentity,
    SourceBytes,
};
use rustc_hash::{FxHashMap, FxHashSet};
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_stream::schema::{RawComment, SyntaxValue};
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::walk::concepts::syntax_tree::schema::NodeOperator;
use ryo_language::{Count, Flag, KindBits};
use ryo_plan::compare_plan::types::{CompareCellType, ExtractExpr};
use ryo_plan::pattern_plan::types::{MatchExtent, PolicyRequest};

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
pub(super) struct ExtractOutState<N, F> {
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
    /// Lazily populated byte offsets of physical line starts.
    pub(super) line_starts: Vec<Count>,
    /// Lazily populated per-file policy suppression facts.
    pub(super) policy_facts: PolicyCache<F>,
}

impl<N, F> ExtractOutState<N, F> {
    /// Construct an empty per-file extraction state accumulator.
    pub(super) fn new() -> Self {
        Self {
            accepted: Vec::new(),
            governed_hits: Vec::new(),
            governed_rows: Vec::new(),
            audits: Vec::new(),
            excluded: FxHashSet::default(),
            earliest: FxHashMap::default(),
            line_starts: Vec::new(),
            policy_facts: PolicyCache::Empty,
        }
    }
}

/// Decision returned by `record_extract_candidate` when policy suppression must be checked.
pub(super) enum ExtractRecordAction<'a, N> {
    /// Row was already recorded, deferred to comment directives, excluded, or skipped.
    Done,
    /// Row requires host `PolicyServicePort` suppression check before acceptance.
    CheckSuppress {
        /// Policy request from the clause.
        req: &'a PolicyRequest,
        /// Candidate accepted row awaiting approval.
        cand: AcceptedExtractRow<N>,
    },
}

/// Classify one surviving `FactRow` against extent, exclusion, earliest, and policy state.
pub(super) fn record_extract_candidate<'a, N, F>(
    clause: &'a CompiledClause,
    cid: ClauseId,
    row: FactRow<N>,
    src: SourceBytes<'_>,
    out: &mut ExtractOutState<N, F>,
) -> ExtractRecordAction<'a, N>
where
    N: Copy,
{
    let ProjectedHit::Hit(published) =
        extent::project(clause, &row.bindings, src, &mut out.line_starts)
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
        CompiledPolicy::Suppress(req) => ExtractRecordAction::CheckSuppress {
            req,
            cand: AcceptedExtractRow {
                clause: cid,
                published,
                row,
            },
        },
    }
}

/// Filter `governed_hits` and `governed_rows` against `excluded` and `earliest` before directive auditing.
fn prune_governed_exclusions<N, F>(state: &mut ExtractOutState<N, F>) {
    if state.excluded.is_empty() && state.earliest.is_empty() {
        return;
    }
    let mut kept_hits = Vec::with_capacity(state.governed_hits.len());
    let mut kept_rows = Vec::with_capacity(state.governed_rows.len());
    for (gov, row) in state
        .governed_hits
        .drain(..)
        .zip(state.governed_rows.drain(..))
    {
        let hit = gov.published.hit;
        let hit_key = HitKey {
            rule: hit.rule,
            id: hit.id,
        };
        let span_key = EvalSpanKey {
            start: hit.start,
            end: hit.end,
        };
        let allowed = !state.excluded.contains(&ExcludedKey {
            hit: hit_key,
            span: span_key,
        }) && state
            .earliest
            .get(&hit_key)
            .is_none_or(|&earliest| earliest == span_key);
        if allowed {
            kept_hits.push(gov);
            kept_rows.push(row);
        }
    }
    state.governed_hits = kept_hits;
    state.governed_rows = kept_rows;
}

/// Materialize one audited directive finding row by cloning `template` and rewriting slot 0's span.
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
    let mut bindings = Vec::with_capacity(template.row.bindings.len());
    for &entry in &template.row.bindings {
        if entry.slot == Count(0_usize) {
            bindings.push(BoundSlot {
                slot: entry.slot,
                id: dir_id,
                start: span.start,
                end: span.end,
                field_index: entry.field_index,
                node: DirectBoundNode::Leaf,
                anc_ref: entry.anc_ref,
            });
        } else {
            bindings.push(entry);
        }
    }
    let mut facts = Vec::with_capacity(template.row.facts.len());
    facts.extend(template.row.facts.iter().cloned());
    let anc_counts = template.row.anc_counts.clone();
    let audit_row = FactRow {
        bindings,
        facts,
        anc_counts,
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
            anchor: DirectBoundNode::Leaf,
        },
        row: audit_row,
    }
}

/// Resolve comment directives and audit-comment clauses via the canonical shared `directives` evaluator.
fn finalize_extract_with_audit<T, F>(
    tree: &T,
    program: &DirectProgram,
    source: SourceBytes<'_>,
    comments: &[RawComment],
    state: &mut ExtractOutState<T::Node, F>,
) -> Result<(), WalkError>
where
    T: SyntaxTreeServicePort,
{
    let audits = std::mem::take(&mut state.audits);
    let governed_hits = std::mem::take(&mut state.governed_hits);
    let governed_rows = std::mem::take(&mut state.governed_rows);
    let audit_clauses: Vec<ClauseId> = audits.iter().map(|item| item.clause).collect();
    let outcome = directives::evaluate_governed_and_audits(
        tree,
        program,
        source,
        comments,
        &mut state.line_starts,
        &governed_hits,
        &audit_clauses,
    )?;
    for ((gov, row), keep) in governed_hits
        .into_iter()
        .zip(governed_rows)
        .zip(outcome.keep_governed)
    {
        if keep == Flag::Raised {
            state.accepted.push(AcceptedExtractRow {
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
        state
            .accepted
            .push(build_audit_extract_row(audit_item, span));
    }
    Ok(())
}

/// Apply comment-directive suppression, audit comments, exclusions, earliest-span filtering, and project `ExtractedRow`s.
pub(super) fn finalize_and_project_extract<T, F>(
    tree: &T,
    program: &DirectProgram,
    specs: &[CompiledExtractSpec],
    file: FileContext<'_>,
    source: SourceBytes<'_>,
    mut state: ExtractOutState<T::Node, F>,
    out: &mut Vec<ExtractedRow>,
) -> Result<(), WalkError>
where
    T: SyntaxTreeServicePort,
{
    prune_governed_exclusions(&mut state);
    if !state.audits.is_empty() {
        let comments = tree.comments();
        finalize_extract_with_audit(tree, program, source, comments, &mut state)?;
    } else if !state.governed_hits.is_empty() {
        let comments = tree.comments();
        let mask = directives::governed_surviving_mask(
            tree,
            program,
            source,
            comments,
            &mut state.line_starts,
            &state.governed_hits,
        )?;
        for ((gov, row), keep) in state
            .governed_hits
            .into_iter()
            .zip(state.governed_rows)
            .zip(mask)
        {
            if keep == Flag::Raised {
                state.accepted.push(AcceptedExtractRow {
                    clause: gov.clause,
                    published: gov.published,
                    row,
                });
            }
        }
    } else {
        // Neither audits nor comment-governed rows require directive scanning.
    }

    for mut item in state.accepted {
        let hit = item.published.hit;
        let hit_key = HitKey {
            rule: hit.rule,
            id: hit.id,
        };
        let span_key = EvalSpanKey {
            start: hit.start,
            end: hit.end,
        };
        if state.excluded.contains(&ExcludedKey {
            hit: hit_key,
            span: span_key,
        }) {
            continue;
        }
        if state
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
        let spec = specs.get(clause.rule.0).ok_or(WalkError::Library)?;
        let mut extract_env = ExtractRowEnv {
            tree,
            bindings: &item.row.bindings,
            anc_counts: &item.row.anc_counts,
            anc_count_queries: &clause.anc_count_queries,
            facts: &mut item.row.facts,
            file,
            source,
            line_starts: &mut state.line_starts,
        };
        project_extract_row(spec, &mut extract_env, out)?;
    }
    Ok(())
}

/// Borrowed per-row context for projecting one Stage-1 `CompiledExtractSpec`.
pub(super) struct ExtractRowEnv<'a, T: SyntaxTreeServicePort> {
    /// Live syntax tree for lazy fact/operator reads.
    pub(super) tree: &'a T,
    /// Bound capture slots for the surviving match row.
    pub(super) bindings: &'a [BoundSlot<T::Node>],
    /// Precomputed `ancestor_count` results per slot.
    pub(super) anc_counts: &'a [SlotAncCount],
    /// Clause-level deduplicated `ancestor_count(slot, kinds)` query descriptors.
    pub(super) anc_count_queries: &'a [AncCountQuery],
    /// Mutable lazy fact cache for this row.
    pub(super) facts: &'a mut Vec<FactEntry>,
    /// File metadata for `file` / `span` columns.
    pub(super) file: FileContext<'a>,
    /// Raw UTF-8 source bytes.
    pub(super) source: SourceBytes<'a>,
    /// Lazy line-start index buffer.
    pub(super) line_starts: &'a mut Vec<Count>,
}

/// Project one surviving Stage-1 match row into an `ExtractedRow` if every column evaluates cleanly.
pub(super) fn project_extract_row<T>(
    spec: &CompiledExtractSpec,
    env: &mut ExtractRowEnv<'_, T>,
    out: &mut Vec<ExtractedRow>,
) -> Result<(), WalkError>
where
    T: SyntaxTreeServicePort,
{
    let mut cells = Vec::with_capacity(spec.columns.len());
    for col in &spec.columns {
        match eval_extract_column(col, env)? {
            ExtractCellOutcome::Absent => return Ok(()),
            ExtractCellOutcome::Cell(cell) => cells.push(cell),
        }
    }
    out.push(ExtractedRow {
        relation_index: spec.relation_index,
        row: CompareRow {
            cells: cells.into_boxed_slice(),
        },
    });
    Ok(())
}

/// Evaluate one scalar `ExtractExpr::Scalar` column against bound slots, lazy facts, and child counts.
fn eval_extract_scalar<T>(
    col: &CompiledExtractColumn,
    expr: &ryo_plan::pattern_plan::types::MatchValue,
    env: &mut ExtractRowEnv<'_, T>,
) -> Result<ExtractCellOutcome, WalkError>
where
    T: SyntaxTreeServicePort,
{
    for read in &col.reads {
        if row_eval::has_fact(env.facts, read.slot, read.property) == Flag::Raised {
            continue;
        }
        let row_eval::BoundLookup::Found(bound) = row_eval::find_bound(env.bindings, read.slot)
        else {
            return Ok(ExtractCellOutcome::Absent);
        };
        let val = match bound.node {
            DirectBoundNode::Node(node) => env.tree.fact(node, read.property)?,
            DirectBoundNode::Token { owner, token } => {
                env.tree.token_fact(owner, token, read.property)?
            }
            DirectBoundNode::Leaf => SyntaxValue::Absent,
        };
        if matches!(val, SyntaxValue::Absent) {
            return Ok(ExtractCellOutcome::Absent);
        }
        env.facts.push(FactEntry {
            slot: read.slot,
            prop: read.property,
            val,
        });
    }
    let starts = if condition::needs_line_index(expr) == Flag::Raised {
        extent::ensure_lines(env.source, env.line_starts)
    } else {
        &[][..]
    };
    let mut op_slots = Vec::new();
    condition::collect_op_slots(expr, &mut op_slots);
    let mut ops = Vec::new();
    for slot in op_slots {
        if let row_eval::BoundLookup::Found(bound) = row_eval::find_bound(env.bindings, slot)
            && let DirectBoundNode::Node(node) = bound.node
            && let NodeOperator::Present { span, .. } = env.tree.operator(node)
        {
            ops.push(OpEntry { slot, span });
        }
    }
    let mut child_counts = Vec::new();
    window_eval::collect_child_counts_for(env.tree, &[expr], env.bindings, &mut child_counts);
    let ctx = EvalCtx {
        bindings: env.bindings,
        source: env.source,
        file: env.file,
        line_starts: starts,
        facts: env.facts,
        ops: &ops,
        anc_counts: env.anc_counts,
        anc_count_queries: env.anc_count_queries,
        child_counts: &child_counts,
        window: Err(EvalReject::Undefined),
    };
    let mut rx_idx = Count(0_usize);
    let scalar = match condition::eval_scalar_owned(expr, &ctx, &col.regexes, &mut rx_idx) {
        Ok(val) => val,
        Err(EvalReject::Undefined | EvalReject::Mismatch) => {
            return Ok(ExtractCellOutcome::Absent);
        }
        Err(EvalReject::LibraryFault) => return Err(WalkError::Library),
    };
    let cell = match (col.cell_type, scalar) {
        (CompareCellType::Number, Scalar::Number(num)) => CompareCell::Number(num.0),
        (CompareCellType::File, Scalar::Bytes(bytes)) => {
            let text = String::from_utf8_lossy(bytes.0.as_ref());
            CompareCell::File(Box::from(text.as_ref()))
        }
        (CompareCellType::Text, Scalar::Bytes(bytes)) => {
            let text = String::from_utf8_lossy(bytes.0.as_ref());
            CompareCell::Text(Box::from(text.as_ref()))
        }
        _ => return Ok(ExtractCellOutcome::Absent),
    };
    Ok(ExtractCellOutcome::Cell(cell))
}

/// Evaluate one compiled Stage-1 extraction column against bound slots and lazy facts.
fn eval_extract_column<T>(
    col: &CompiledExtractColumn,
    env: &mut ExtractRowEnv<'_, T>,
) -> Result<ExtractCellOutcome, WalkError>
where
    T: SyntaxTreeServicePort,
{
    match &col.expr {
        ExtractExpr::SlotSpan(slot) => {
            let Some(bound) = env.bindings.iter().find(|entry| entry.slot == *slot) else {
                return Ok(ExtractCellOutcome::Absent);
            };
            Ok(ExtractCellOutcome::Cell(CompareCell::Span {
                file: Box::from(env.file.path.0),
                start: bound.start,
                end: bound.end,
            }))
        }
        ExtractExpr::HullSpan(start_slot, end_slot) => {
            let Some(first) = env.bindings.iter().find(|entry| entry.slot == *start_slot) else {
                return Ok(ExtractCellOutcome::Absent);
            };
            let Some(second) = env.bindings.iter().find(|entry| entry.slot == *end_slot) else {
                return Ok(ExtractCellOutcome::Absent);
            };
            Ok(ExtractCellOutcome::Cell(CompareCell::Span {
                file: Box::from(env.file.path.0),
                start: first.start.min(second.start),
                end: first.end.max(second.end),
            }))
        }
        ExtractExpr::Scalar(expr) => eval_extract_scalar(col, expr, env),
    }
}
