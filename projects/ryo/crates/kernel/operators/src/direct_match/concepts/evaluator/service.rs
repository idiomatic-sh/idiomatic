//! Compact post-structural condition evaluator, extents, policies, and comment directives.

use self::window::GroupWinResult;
use super::constants::POINT_EXCLUSIONS;
use super::interface::{EvaluatorServicePort, EvaluatorSessionServicePort};
use super::types::{
    EvalCtx, EvalReject, EvalSpanKey, ExcludedKey, FactEntry, FactRow, HitKey, OpEntry, OutState,
    PolicyCache, RecordAction, WinKey,
};
use crate::direct_match::concepts::flow_reachability::interface::FlowReachabilityServicePort;
use crate::direct_match::schema::{
    BoundSlot, ClauseId, CompiledClause, CompiledCondition, CompiledOrGroup, DirectBoundNode,
    DirectHit, DirectProgram, FileContext, SlotAncKinds, SourceBytes, StructuralHit,
};
use instrumentation::{Instruments, PointName};
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::policy::interface::PolicyServicePort;
use ryo_language::walk::concepts::syntax_stream::schema::{
    Disposition, ScopedAnnotation, SuppressionRequest, SyntaxValue,
};
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::walk::concepts::syntax_tree::schema::{AnnotationKind, NodeOperator};
use ryo_language::{ByteSpan, Flag, SyntaxProperty};
use ryo_plan::pattern_plan::types::{MatchExtent, MatchValue, PolicyRequest, PolicyScope};
use ryo_ryoql::pattern::types::PathQuery;
use ryo_table::table::types::Count;
use std::collections::BTreeMap;
use std::mem;

mod condition;
mod directives;
mod directives_parse;
mod extent;
mod scalars;
mod window;
mod window_eval;

/// Granular evaluator measurement points.
enum EvaluatorPoint {
    /// Post-structural condition, window, extent, and policy evaluation.
    Evaluate,
    /// Post-structural Phase-2 exclusion evaluation on surviving emit hits.
    EvaluateExclusions,
}

impl From<EvaluatorPoint> for PointName {
    fn from(point: EvaluatorPoint) -> Self {
        match point {
            EvaluatorPoint::Evaluate => module_path!().into(),
            EvaluatorPoint::EvaluateExclusions => POINT_EXCLUSIONS.into(),
        }
    }
}

/// Outcome of advancing one condition row before flow-path queries.
enum RowStep<'c, N> {
    Keep(FactRow<N>),
    PathQuery {
        row: FactRow<N>,
        slot: Count,
        property: SyntaxProperty,
        entry_node: N,
        val: SyntaxValue,
        span: ByteSpan,
        query: &'c PathQuery,
    },
    Done,
}

pub(super) struct EvaluatorService<'a, Pol, G, I> {
    policy: &'a Pol,
    reachability: G,
    instruments: I,
}

impl<'a, Pol: PolicyServicePort, G: FlowReachabilityServicePort, I: Instruments>
    EvaluatorService<'a, Pol, G, I>
{
    pub(super) const fn new(policy: &'a Pol, reachability: G, instruments: I) -> Self {
        Self {
            policy,
            reachability,
            instruments,
        }
    }

    fn policy_disposition<N>(
        &self,
        req: &PolicyRequest,
        bindings: &[BoundSlot<N>],
        cand: DirectHit,
        src: SourceBytes<'_>,
        anns: &[ScopedAnnotation],
        cache: &mut PolicyCache<Pol::Facts>,
    ) -> Result<Disposition, WalkError> {
        let shared = match cache {
            PolicyCache::Ready(facts) => facts,
            PolicyCache::Empty => {
                let mut prep = Pol::Facts::default();
                self.policy.prepare(ByteSlice::from(src.0), anns, &mut prep);
                *cache = PolicyCache::Ready(prep);
                match cache {
                    PolicyCache::Ready(facts) => facts,
                    PolicyCache::Empty => return Err(WalkError::Library),
                }
            }
        };
        let span = match req.owner {
            PolicyScope::Binding(idx) => {
                let o = bindings
                    .iter()
                    .find(|b| b.slot == idx)
                    .ok_or(WalkError::Library)?;
                ByteSpan {
                    start: o.start,
                    end: o.end,
                }
            }
            PolicyScope::Finding => ByteSpan {
                start: cand.start,
                end: cand.end,
            },
        };
        Ok(self.policy.decide(
            shared,
            SuppressionRequest {
                kind: req.kind,
                argument: req.argument.as_ref().into(),
                span,
            },
        ))
    }
}

impl<Pol: PolicyServicePort, G: FlowReachabilityServicePort, I: Instruments> EvaluatorServicePort
    for EvaluatorService<'_, Pol, G, I>
{
    type Session<'a, T: SyntaxTreeServicePort + 'a>
        = EvaluatorReader<'a, Self, T>
    where
        Self: 'a;

    fn file_guards_hold(
        &self,
        guards: &[CompiledCondition],
        ogs: &[CompiledOrGroup],
        file: FileContext<'_>,
    ) -> Flag {
        let ctx = EvalCtx::<()> {
            bindings: &[],
            source: SourceBytes(&[]),
            file,
            line_starts: &[],
            facts: &[],
            ops: &[],
            anc_kinds: &[],
            child_counts: &[],
            window: Err(EvalReject::Undefined),
        };
        let all_guards = guards
            .iter()
            .all(|g| condition::eval_file_cond(g, &ctx).is_ok());
        let all_ogs = ogs.iter().all(|og| {
            og.0.iter()
                .any(|br| br.iter().all(|g| condition::eval_file_cond(g, &ctx).is_ok()))
        });
        if all_guards && all_ogs {
            Flag::Raised
        } else {
            Flag::Lowered
        }
    }
}

/// Per-file bound evaluator reader borrowing the owning evaluator service and one live syntax tree.
pub(super) struct EvaluatorReader<'a, Owner, T> {
    owner: &'a Owner,
    tree: &'a T,
}

impl<'a, Owner, T> EvaluatorReader<'a, Owner, T> {
    pub(super) fn with(owner: &'a Owner, tree: &'a T) -> Self {
        Self { owner, tree }
    }
}

impl<'a, Owner, T> From<(&'a Owner, &'a T)> for EvaluatorReader<'a, Owner, T> {
    fn from((owner, tree): (&'a Owner, &'a T)) -> Self {
        Self::with(owner, tree)
    }
}

impl<Owner, T: SyntaxTreeServicePort> EvaluatorReader<'_, Owner, T> {
    fn read_fact(
        &self,
        b: BoundSlot<T::Node>,
        p: SyntaxProperty,
    ) -> Result<SyntaxValue, WalkError> {
        match b.node {
            DirectBoundNode::Node(n) => self.tree.fact(n, p),
            DirectBoundNode::Token { owner, token } => self.tree.token_fact(owner, token, p),
            DirectBoundNode::Leaf => Ok(SyntaxValue::Absent),
        }
    }

    fn collect_ops(
        &self,
        cond: &CompiledCondition,
        bindings: &[BoundSlot<T::Node>],
        out: &mut Vec<OpEntry>,
    ) {
        out.clear();
        let mut slots = Vec::new();
        condition::collect_op_slots(&cond.condition.left, &mut slots);
        condition::collect_op_slots(&cond.condition.right, &mut slots);
        for slot in slots {
            if let Some(b) = bindings.iter().find(|s| s.slot == slot)
                && let DirectBoundNode::Node(n) = b.node
                && let NodeOperator::Present { span, .. } = self.tree.operator(n)
            {
                out.push(OpEntry { slot, span });
            }
        }
    }

    fn collect_annotations(&self) -> Vec<ScopedAnnotation> {
        match self.tree.annotation_kind() {
            AnnotationKind::Absent => Vec::new(),
            AnnotationKind::Kind(ak) => {
                let (mut acc, root) = (Vec::new(), self.tree.root());
                let (mut st, mut kids) = (vec![(root, self.tree.node(root).span)], Vec::new());
                while let Some((n, owner)) = st.pop() {
                    kids.clear();
                    self.tree.children(n, &mut kids);
                    for &c in &kids {
                        let f = self.tree.node(c);
                        if f.kind == ak {
                            acc.push(ScopedAnnotation {
                                span: f.span,
                                owner,
                            });
                        }
                    }
                    for &c in kids.iter().rev() {
                        st.push((c, self.tree.node(c).span));
                    }
                }
                acc
            }
        }
    }

    fn eval_simple(
        &self,
        cond: &CompiledCondition,
        bindings: &[BoundSlot<T::Node>],
        anc_kinds: &[SlotAncKinds],
        facts: &mut Vec<FactEntry>,
        file: FileContext<'_>,
        source: SourceBytes<'_>,
        ls: &mut Vec<Count>,
    ) -> Result<Flag, WalkError> {
        for r in &cond.reads {
            if !facts
                .iter()
                .any(|f| f.slot == r.slot && f.prop == r.property)
            {
                let Some(b) = bindings.iter().find(|s| s.slot == r.slot).copied() else {
                    return Ok(Flag::Lowered);
                };
                let val = self.read_fact(b, r.property)?;
                if matches!(val, SyntaxValue::Absent) {
                    return Ok(Flag::Lowered);
                }
                facts.push(FactEntry {
                    slot: r.slot,
                    prop: r.property,
                    val,
                });
            }
        }
        let starts = if condition::needs_line_index(&cond.condition.left) == Flag::Lowered
            && condition::needs_line_index(&cond.condition.right) == Flag::Lowered
        {
            &[][..]
        } else {
            extent::ensure_lines(source, ls)
        };
        let mut ops = Vec::new();
        self.collect_ops(cond, bindings, &mut ops);
        let mut child_counts = Vec::new();
        self.collect_child_counts_for(
            &[&cond.condition.left, &cond.condition.right],
            bindings,
            &mut child_counts,
        );
        let ctx = EvalCtx {
            bindings,
            source,
            file,
            line_starts: starts,
            facts,
            ops: &ops,
            anc_kinds,
            child_counts: &child_counts,
            window: Err(EvalReject::Undefined),
        };
        Ok(if condition::eval_cond(cond, &ctx).is_ok() {
            Flag::Raised
        } else {
            Flag::Lowered
        })
    }

    fn eval_or(
        &self,
        og: &CompiledOrGroup,
        bindings: &[BoundSlot<T::Node>],
        anc_kinds: &[SlotAncKinds],
        facts: &mut Vec<FactEntry>,
        file: FileContext<'_>,
        source: SourceBytes<'_>,
        ls: &mut Vec<Count>,
    ) -> Result<Flag, WalkError> {
        for br in &og.0 {
            let mut ok = Flag::Raised;
            for c in br {
                if self.eval_simple(c, bindings, anc_kinds, facts, file, source, ls)?
                    == Flag::Lowered
                {
                    ok = Flag::Lowered;
                    break;
                }
            }
            if ok == Flag::Raised {
                return Ok(Flag::Raised);
            }
        }
        Ok(Flag::Lowered)
    }

    fn eval_simple_clause(
        &self,
        clause: &CompiledClause,
        bindings: &[BoundSlot<T::Node>],
        anc_kinds: &[SlotAncKinds],
        sf: &mut Vec<FactEntry>,
        file: FileContext<'_>,
        source: SourceBytes<'_>,
        ls: &mut Vec<Count>,
    ) -> Result<Flag, WalkError> {
        sf.clear();
        for c in &clause.conditions {
            if self.eval_simple(c, bindings, anc_kinds, sf, file, source, ls)? == Flag::Lowered {
                return Ok(Flag::Lowered);
            }
        }
        for og in &clause.or_groups {
            if self.eval_or(og, bindings, anc_kinds, sf, file, source, ls)? == Flag::Lowered {
                return Ok(Flag::Lowered);
            }
        }
        Ok(Flag::Raised)
    }

    fn step_row<'c>(
        &self,
        cond: &'c CompiledCondition,
        mut row: FactRow<T::Node>,
        file: FileContext<'_>,
        source: SourceBytes<'_>,
        ls: &mut Vec<Count>,
        work: &mut Vec<FactRow<T::Node>>,
    ) -> Result<RowStep<'c, T::Node>, WalkError> {
        for r in &cond.reads {
            if row
                .facts
                .iter()
                .any(|f| f.slot == r.slot && f.prop == r.property)
            {
                continue;
            }
            let Some(b) = row.bindings.iter().find(|s| s.slot == r.slot).copied() else {
                return Ok(RowStep::Done);
            };
            let val = self.read_fact(b, r.property)?;
            if let MatchValue::Path(query) = &cond.condition.right {
                if !matches!(val, SyntaxValue::Number(_)) {
                    return Ok(RowStep::Done);
                }
                let DirectBoundNode::Node(entry_node) = b.node else {
                    return Ok(RowStep::Done);
                };
                return Ok(RowStep::PathQuery {
                    row,
                    slot: r.slot,
                    property: r.property,
                    entry_node,
                    val,
                    span: ByteSpan {
                        start: b.start,
                        end: b.end,
                    },
                    query,
                });
            }
            if let SyntaxValue::Items(ref items) = val
                && condition::is_collection_prop(r.property) == Flag::Raised
            {
                scalars::expand_collection_items(&row, r.slot, r.property, b, items, work)?;
                return Ok(RowStep::Done);
            }
            row.facts.push(FactEntry {
                slot: r.slot,
                prop: r.property,
                val,
            });
        }
        if matches!(cond.condition.right, MatchValue::Path(_))
            || condition::has_window_expr(&cond.condition.left) == Flag::Raised
            || condition::has_window_expr(&cond.condition.right) == Flag::Raised
        {
            return Ok(RowStep::Keep(row));
        }
        let starts = if condition::needs_line_index(&cond.condition.left) == Flag::Lowered
            && condition::needs_line_index(&cond.condition.right) == Flag::Lowered
        {
            &[][..]
        } else {
            extent::ensure_lines(source, ls)
        };
        let mut ops = Vec::new();
        self.collect_ops(cond, &row.bindings, &mut ops);
        let mut child_counts = Vec::new();
        self.collect_child_counts_for(
            &[&cond.condition.left, &cond.condition.right],
            &row.bindings,
            &mut child_counts,
        );
        let ctx = EvalCtx {
            bindings: &row.bindings,
            source,
            file,
            line_starts: starts,
            facts: &row.facts,
            ops: &ops,
            anc_kinds: &row.anc_kinds,
            child_counts: &child_counts,
            window: Err(EvalReject::Undefined),
        };
        Ok(if condition::eval_cond(cond, &ctx).is_ok() {
            RowStep::Keep(row)
        } else {
            RowStep::Done
        })
    }

    fn eval_window_row(
        &self,
        wins: &[GroupWinResult<'_>],
        row: &FactRow<T::Node>,
        file: FileContext<'_>,
        source: SourceBytes<'_>,
        starts: &[Count],
    ) -> Flag {
        let mut ops = Vec::new();
        let mut child_counts = Vec::new();
        for w in wins {
            let ok = match w {
                GroupWinResult::Int(wv) => {
                    self.collect_ops(wv.cond, &row.bindings, &mut ops);
                    self.collect_child_counts_for(
                        &[&wv.cond.condition.left, &wv.cond.condition.right],
                        &row.bindings,
                        &mut child_counts,
                    );
                    let ctx = EvalCtx {
                        bindings: &row.bindings,
                        source,
                        file,
                        line_starts: starts,
                        facts: &row.facts,
                        ops: &ops,
                        anc_kinds: &row.anc_kinds,
                        child_counts: &child_counts,
                        window: wv.value,
                    };
                    condition::eval_cond(wv.cond, &ctx).is_ok()
                }
                GroupWinResult::Scalars { cond, values } => {
                    self.collect_ops(cond, &row.bindings, &mut ops);
                    self.collect_child_counts_for(
                        &[&cond.condition.left, &cond.condition.right],
                        &row.bindings,
                        &mut child_counts,
                    );
                    let ctx = EvalCtx {
                        bindings: &row.bindings,
                        source,
                        file,
                        line_starts: starts,
                        facts: &row.facts,
                        ops: &ops,
                        anc_kinds: &row.anc_kinds,
                        child_counts: &child_counts,
                        window: Err(EvalReject::Undefined),
                    };
                    condition::eval_cond_with_windows(cond, &ctx, values).is_ok()
                }
            };
            if !ok {
                return Flag::Lowered;
            }
        }
        Flag::Raised
    }

    fn preload_or_group_facts(
        &self,
        og: &CompiledOrGroup,
        row: &mut FactRow<T::Node>,
    ) -> Result<(), WalkError> {
        for br in &og.0 {
            for c in br {
                for r in &c.reads {
                    if row
                        .facts
                        .iter()
                        .any(|f| f.slot == r.slot && f.prop == r.property)
                    {
                        continue;
                    }
                    if let Some(b) = row.bindings.iter().find(|s| s.slot == r.slot).copied() {
                        let val = self.read_fact(b, r.property)?;
                        row.facts.push(FactEntry {
                            slot: r.slot,
                            prop: r.property,
                            val,
                        });
                    }
                }
            }
        }
        Ok(())
    }

    fn filter_or_groups(
        &self,
        clause: &CompiledClause,
        rows: &mut Vec<FactRow<T::Node>>,
        next: &mut Vec<FactRow<T::Node>>,
        file: FileContext<'_>,
        source: SourceBytes<'_>,
        ls: &mut Vec<Count>,
    ) -> Result<(), WalkError> {
        for og in &clause.or_groups {
            if rows.is_empty() {
                break;
            }
            if window::or_group_has_file_stream(og) == Flag::Raised {
                for r in rows.iter_mut() {
                    self.preload_or_group_facts(og, r)?;
                }
                continue;
            }
            next.clear();
            for mut r in rows.drain(..) {
                if self.eval_or(og, &r.bindings, &r.anc_kinds, &mut r.facts, file, source, ls)?
                    == Flag::Raised
                {
                    next.push(r);
                }
            }
            mem::swap(rows, next);
        }
        Ok(())
    }
}

impl<
    Pol: PolicyServicePort,
    G: FlowReachabilityServicePort,
    I: Instruments,
    T: SyntaxTreeServicePort,
> EvaluatorSessionServicePort<T::Node> for EvaluatorReader<'_, EvaluatorService<'_, Pol, G, I>, T>
{
    fn evaluate(
        &self,
        program: &DirectProgram,
        file: FileContext<'_>,
        source: SourceBytes<'_>,
        mut hits: Vec<StructuralHit<T::Node>>,
    ) -> Result<Vec<DirectHit>, WalkError> {
        self.owner
            .instruments
            .measure(EvaluatorPoint::Evaluate.into(), || {
                window::sort_cfg_hits_first(&program.clauses, &mut hits);
                let mut out: OutState<T::Node, Pol::Facts> = extent::empty_out();
                let mut stream_clauses: BTreeMap<ClauseId, Vec<FactRow<T::Node>>> = BTreeMap::new();
                let mut groups: BTreeMap<WinKey, Vec<FactRow<T::Node>>> = BTreeMap::new();
                let (mut sf, mut rows, mut next, mut work) =
                    (Vec::with_capacity(8), Vec::new(), Vec::new(), Vec::new());
                for hit in hits {
                    let clause = program.clauses.get(hit.clause.0).ok_or(WalkError::Library)?;
                    if window::is_simple_clause(clause) == Flag::Raised {
                        if self.eval_simple_clause(clause, &hit.bindings, &hit.anc_kinds, &mut sf, file, source, &mut out.line_starts)? == Flag::Lowered {
                            continue;
                        }
                        if let RecordAction::CheckSuppress { req, cand } = extent::record_projected(clause, hit.clause, &hit.bindings, source, &mut out) {
                            let anns = if matches!(out.policy_facts, PolicyCache::Empty) { self.collect_annotations() } else { Vec::new() };
                            if self.owner.policy_disposition(req, &hit.bindings, cand.hit, source, &anns, &mut out.policy_facts)? == Disposition::Publish {
                                out.published.push(cand);
                            }
                        }
                        continue;
                    }
                    rows.clear();
                    rows.push(FactRow { bindings: hit.bindings, facts: Vec::new(), anc_kinds: hit.anc_kinds });
                    for c in &clause.conditions {
                        if rows.is_empty() { break; }
                        next.clear();
                        work.clear();
                        work.extend(rows.drain(..).rev());
                        while let Some(row) = work.pop() {
                            match self.step_row(c, row, file, source, &mut out.line_starts, &mut work)? {
                                RowStep::Done => {}
                                RowStep::Keep(ready) => next.push(ready),
                                RowStep::PathQuery { row, slot, property, entry_node, val, span, query } => {
                                    let region = self.tree.flow_region(entry_node)?;
                                    let spans = self.owner.reachability.paths(&region.graph, region.entry, query, span)?;
                                    scalars::push_path_rows(&row, slot, property, val, spans, &mut next);
                                }
                            }
                        }
                        mem::swap(&mut rows, &mut next);
                    }
                    self.filter_or_groups(clause, &mut rows, &mut next, file, source, &mut out.line_starts)?;
                    for r in rows.drain(..) {
                        if window::clause_has_file_stream(clause) == Flag::Raised {
                            stream_clauses.entry(hit.clause).or_default().push(r);
                            continue;
                        }
                        if clause.has_window == Flag::Raised {
                            let sl = match clause.extent { MatchExtent::Keyed(s) | MatchExtent::Exclude(s) => s, _ => Count(0) };
                            if let Some(p) = r.bindings.iter().find(|s| s.slot == sl) {
                                groups.entry(WinKey { clause: hit.clause, id: p.id, span: EvalSpanKey { start: p.start, end: p.end } }).or_default().push(r);
                            }
                            continue;
                        }
                        if let RecordAction::CheckSuppress { req, cand } = extent::record_projected(clause, hit.clause, &r.bindings, source, &mut out) {
                            let anns = if matches!(out.policy_facts, PolicyCache::Empty) { self.collect_annotations() } else { Vec::new() };
                            if self.owner.policy_disposition(req, &r.bindings, cand.hit, source, &anns, &mut out.policy_facts)? == Disposition::Publish {
                                out.published.push(cand);
                            }
                        }
                    }
                }
                for (cid, stream_rows) in stream_clauses {
                    let clause = program.clauses.get(cid.0).ok_or(WalkError::Library)?;
                    let kept = self.filter_file_stream_rows(clause, stream_rows, file, source, &mut out.line_starts);
                    let has_group = window::clause_has_group_win(clause) == Flag::Raised;
                    for r in kept {
                        if has_group {
                            let sl = match clause.extent { MatchExtent::Keyed(s) | MatchExtent::Exclude(s) => s, _ => Count(0) };
                            if let Some(p) = r.bindings.iter().find(|s| s.slot == sl) {
                                groups.entry(WinKey { clause: cid, id: p.id, span: EvalSpanKey { start: p.start, end: p.end } }).or_default().push(r);
                            }
                            continue;
                        }
                        if let RecordAction::CheckSuppress { req, cand } = extent::record_projected(clause, cid, &r.bindings, source, &mut out) {
                            let anns = if matches!(out.policy_facts, PolicyCache::Empty) { self.collect_annotations() } else { Vec::new() };
                            if self.owner.policy_disposition(req, &r.bindings, cand.hit, source, &anns, &mut out.policy_facts)? == Disposition::Publish {
                                out.published.push(cand);
                            }
                        }
                    }
                }
                for (gk, group) in groups {
                    let clause = program.clauses.get(gk.clause.0).ok_or(WalkError::Library)?;
                    let wins = self.compute_group_wins(clause, &group, file, source, &mut out.line_starts);
                    let need_l = wins.iter().any(|w| {
                        let cond = match w {
                            GroupWinResult::Int(wv) => wv.cond,
                            GroupWinResult::Scalars { cond, .. } => cond,
                        };
                        condition::needs_line_index(&cond.condition.left) == Flag::Raised
                            || condition::needs_line_index(&cond.condition.right) == Flag::Raised
                    });
                    for r in group {
                        let starts = if need_l { extent::ensure_lines(source, &mut out.line_starts) } else { &[][..] };
                        if self.eval_window_row(&wins, &r, file, source, starts) == Flag::Lowered {
                            continue;
                        }
                        if let RecordAction::CheckSuppress { req, cand } = extent::record_projected(clause, gk.clause, &r.bindings, source, &mut out) {
                            let anns = if matches!(out.policy_facts, PolicyCache::Empty) { self.collect_annotations() } else { Vec::new() };
                            if self.owner.policy_disposition(req, &r.bindings, cand.hit, source, &anns, &mut out.policy_facts)? == Disposition::Publish {
                                out.published.push(cand);
                            }
                        }
                    }
                }
                let comments = if out.governed.is_empty() && out.audits.is_empty() {
                    &[][..]
                } else {
                    self.tree.comments()
                };
                self.finalize_hits(program, source, comments, out)
            })
    }

    fn apply_exclusions(
        &self,
        program: &DirectProgram,
        file: FileContext<'_>,
        source: SourceBytes<'_>,
        hits: Vec<StructuralHit<T::Node>>,
        published: &mut Vec<DirectHit>,
    ) -> Result<(), WalkError> {
        self.owner
            .instruments
            .measure(EvaluatorPoint::EvaluateExclusions.into(), || {
                let mut out: OutState<T::Node, Pol::Facts> = extent::empty_out();
                let (mut sf, mut rows, mut next, mut work) =
                    (Vec::with_capacity(8), Vec::new(), Vec::new(), Vec::new());
                for hit in hits {
                    let clause = program.clauses.get(hit.clause.0).ok_or(WalkError::Library)?;
                    if window::is_simple_clause(clause) == Flag::Raised {
                        if self.eval_simple_clause(clause, &hit.bindings, &hit.anc_kinds, &mut sf, file, source, &mut out.line_starts)? == Flag::Raised {
                            extent::record_excluded(clause, &hit.bindings, source, &mut out);
                        }
                        continue;
                    }
                    rows.clear();
                    rows.push(FactRow { bindings: hit.bindings, facts: Vec::new(), anc_kinds: hit.anc_kinds });
                    for c in &clause.conditions {
                        if rows.is_empty() { break; }
                        next.clear();
                        work.clear();
                        work.extend(rows.drain(..).rev());
                        while let Some(row) = work.pop() {
                            match self.step_row(c, row, file, source, &mut out.line_starts, &mut work)? {
                                RowStep::Done => {}
                                RowStep::Keep(ready) => next.push(ready),
                                RowStep::PathQuery { row, slot, property, entry_node, val, span, query } => {
                                    let region = self.tree.flow_region(entry_node)?;
                                    let spans = self.owner.reachability.paths(&region.graph, region.entry, query, span)?;
                                    scalars::push_path_rows(&row, slot, property, val, spans, &mut next);
                                }
                            }
                        }
                        mem::swap(&mut rows, &mut next);
                    }
                    self.filter_or_groups(clause, &mut rows, &mut next, file, source, &mut out.line_starts)?;
                    for r in rows.drain(..) {
                        extent::record_excluded(clause, &r.bindings, source, &mut out);
                    }
                }
                if !out.excluded.is_empty() {
                    published.retain(|h| {
                        !out.excluded.contains(&ExcludedKey {
                            hit: HitKey {
                                rule: h.rule,
                                id: h.id,
                            },
                            span: EvalSpanKey {
                                start: h.start,
                                end: h.end,
                            },
                        })
                    });
                }
                Ok(())
            })
    }
}
