//! Compact post-structural condition evaluator, extents, policies, and comment directives.

mod condition;
mod directives;
mod extent;
mod policy;

use super::interface::{EvaluatorServicePort, EvaluatorSessionServicePort};
use crate::direct_match::concepts::flow_reachability::interface::FlowReachabilityServicePort;
use crate::direct_match::schema::{
    BoundSlot, ClauseId, CompiledClause, CompiledCondition, CompiledOrGroup, CompiledPolicy,
    DirectBoundNode, DirectHit, DirectProgram, NodeIdentity, RuleOrdinal, StructuralHit,
};
use condition::{
    EvalCtx, EvalReject, FactEntry, FactRow, ensure_lines, eval_cond, eval_win, has_win, is_col,
    needs_lines, render_item,
};
use directives::finalize_hits;
use extent::project;
use instrumentation::{Instruments, PointName};
use policy::policy_disposition;
use rustc_hash::{FxHashMap, FxHashSet};
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::policy::interface::PolicyServicePort;
use ryo_language::walk::concepts::syntax_stream::schema::{Disposition, SyntaxValue};
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::walk::concepts::syntax_tree::schema::NodeOperator;
use ryo_language::{ByteSpan, Flag, KindBits, NameText, Offset, SyntaxProperty};
use ryo_plan::pattern_plan::types::{MatchExtent, MatchValue};
use ryo_table::table::types::Count;
use std::cell::OnceCell;
use std::collections::BTreeMap;

pub(super) type SpanKey = (Offset, Offset);
pub(super) type HitKey = (RuleOrdinal, NodeIdentity);
type WinKey = (ClauseId, NodeIdentity, SpanKey);

pub(super) struct EvaluatorService<I, G> {
    instruments: I,
    reachability: G,
}

impl<I, G> EvaluatorService<I, G> {
    pub(super) const fn new(instruments: I, reachability: G) -> Self {
        Self {
            instruments,
            reachability,
        }
    }
}

pub(super) struct EvaluatorSession<'a, I, G, T, Pol> {
    service: &'a EvaluatorService<I, G>,
    tree: &'a T,
    policy: &'a Pol,
}

impl<I: Instruments, G: FlowReachabilityServicePort + Send + Sync> EvaluatorServicePort
    for EvaluatorService<I, G>
{
    fn file_guards_hold(
        &self,
        guards: &[CompiledCondition],
        ogs: &[CompiledOrGroup],
        file: NameText<'_>,
    ) -> Flag {
        let no_op = |(): ()| NodeOperator::Absent;
        let ok = |g: &CompiledCondition| {
            eval_cond(
                g,
                &EvalCtx {
                    bindings: &[],
                    source: &[],
                    file,
                    line_starts: &[],
                    facts: &[],
                    window: Err(EvalReject::Undefined),
                },
                &no_op,
            )
            .is_ok()
        };
        if guards.iter().all(ok) && ogs.iter().all(|og| og.0.iter().any(|br| br.iter().all(ok))) {
            Flag::Raised
        } else {
            Flag::Lowered
        }
    }

    type Session<'a, T: SyntaxTreeServicePort + 'a, Pol: PolicyServicePort + 'a>
        = EvaluatorSession<'a, I, G, T, Pol>
    where
        Self: 'a;

    fn open<'a, T: SyntaxTreeServicePort + 'a, Pol: PolicyServicePort + 'a>(
        &'a self,
        tree: &'a T,
        policy: &'a Pol,
    ) -> Self::Session<'a, T, Pol> {
        EvaluatorSession {
            service: self,
            tree,
            policy,
        }
    }
}

impl<
    I: Instruments,
    G: FlowReachabilityServicePort,
    T: SyntaxTreeServicePort,
    Pol: PolicyServicePort,
> EvaluatorSessionServicePort<T::Node> for EvaluatorSession<'_, I, G, T, Pol>
{
    fn evaluate(
        &self,
        program: &DirectProgram,
        file: NameText<'_>,
        source: &[u8],
        hits: Vec<StructuralHit<T::Node>>,
    ) -> Result<Vec<DirectHit>, WalkError> {
        self.service
            .instruments
            .measure(PointName::from(module_path!()), || {
                self.eval_hits(program, file, source, hits)
            })
    }
}

pub(super) struct OutState<F> {
    pub(super) published: Vec<DirectHit>,
    pub(super) governed: Vec<(DirectHit, ClauseId)>,
    pub(super) excluded: FxHashSet<(HitKey, SpanKey)>,
    pub(super) earliest: FxHashMap<HitKey, SpanKey>,
    pub(super) line_starts: Vec<Count>,
    pub(super) policy_facts: OnceCell<F>,
}

impl<F> Default for OutState<F> {
    fn default() -> Self {
        Self {
            published: Vec::new(),
            governed: Vec::new(),
            excluded: FxHashSet::default(),
            earliest: FxHashMap::default(),
            line_starts: Vec::new(),
            policy_facts: OnceCell::new(),
        }
    }
}

impl<
    I: Instruments,
    G: FlowReachabilityServicePort,
    T: SyntaxTreeServicePort,
    Pol: PolicyServicePort,
> EvaluatorSession<'_, I, G, T, Pol>
{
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

    fn eval_hits(
        &self,
        program: &DirectProgram,
        file: NameText<'_>,
        source: &[u8],
        mut hits: Vec<StructuralHit<T::Node>>,
    ) -> Result<Vec<DirectHit>, WalkError> {
        if hits.iter().any(|h| {
            program
                .clauses
                .get(h.clause.0)
                .is_some_and(|c| c.needs_cfg == Flag::Raised)
        }) {
            hits.sort_by_key(|h| {
                u8::from(
                    program
                        .clauses
                        .get(h.clause.0)
                        .is_none_or(|c| c.needs_cfg == Flag::Lowered),
                )
            });
        }
        let mut out = OutState::<Pol::Facts>::default();
        let mut groups: BTreeMap<WinKey, Vec<FactRow<T::Node>>> = BTreeMap::new();
        let (mut sf, mut rows, mut next) = (Vec::with_capacity(8), Vec::new(), Vec::new());
        for hit in hits {
            let clause = program
                .clauses
                .get(hit.clause.0)
                .ok_or(WalkError::Library)?;
            let simple = clause.has_window == Flag::Lowered
                && !clause.conditions.iter().any(|c| {
                    matches!(c.condition.right, MatchValue::Path(_))
                        || c.reads.iter().any(|r| is_col(r.property) == Flag::Raised)
                });
            if simple {
                sf.clear();
                let mut ok = Flag::Raised;
                for c in &clause.conditions {
                    if self.eval_simple(
                        c,
                        &hit.bindings,
                        &mut sf,
                        file,
                        source,
                        &mut out.line_starts,
                    )? == Flag::Lowered
                    {
                        ok = Flag::Lowered;
                        break;
                    }
                }
                if ok == Flag::Raised {
                    for og in &clause.or_groups {
                        if self.eval_or(
                            og,
                            &hit.bindings,
                            &mut sf,
                            file,
                            source,
                            &mut out.line_starts,
                        )? == Flag::Lowered
                        {
                            ok = Flag::Lowered;
                            break;
                        }
                    }
                }
                if ok == Flag::Raised {
                    self.record(clause, hit.clause, &hit.bindings, source, &mut out)?;
                }
                continue;
            }
            rows.clear();
            rows.push(FactRow {
                bindings: hit.bindings,
                facts: Vec::new(),
            });
            for c in &clause.conditions {
                if rows.is_empty() {
                    break;
                }
                next.clear();
                for r in rows.drain(..) {
                    self.step_cond(c, r, file, source, &mut out.line_starts, &mut next)?;
                }
                std::mem::swap(&mut rows, &mut next);
            }
            for og in &clause.or_groups {
                if rows.is_empty() {
                    break;
                }
                next.clear();
                for mut r in rows.drain(..) {
                    if self.eval_or(
                        og,
                        &r.bindings,
                        &mut r.facts,
                        file,
                        source,
                        &mut out.line_starts,
                    )? == Flag::Raised
                    {
                        next.push(r);
                    }
                }
                std::mem::swap(&mut rows, &mut next);
            }
            for r in rows.drain(..) {
                if clause.has_window == Flag::Raised {
                    let sl = match clause.extent {
                        MatchExtent::Keyed(s) | MatchExtent::Exclude(s) => s,
                        _ => Count(0),
                    };
                    if let Some(p) = r.bindings.iter().find(|s| s.slot == sl) {
                        groups
                            .entry((hit.clause, p.id, (p.start, p.end)))
                            .or_default()
                            .push(r);
                    }
                } else {
                    self.record(clause, hit.clause, &r.bindings, source, &mut out)?;
                }
            }
        }
        let op_fn = |n: T::Node| self.tree.operator(n);
        for (gk, group) in groups {
            let clause = program.clauses.get(gk.0.0).ok_or(WalkError::Library)?;
            let wins: Vec<_> = clause
                .conditions
                .iter()
                .filter_map(|c| {
                    if has_win(&c.condition.left) == Flag::Raised {
                        Some((c, eval_win(&c.condition.left, &group, source)))
                    } else if has_win(&c.condition.right) == Flag::Raised {
                        Some((c, eval_win(&c.condition.right, &group, source)))
                    } else {
                        None
                    }
                })
                .collect();
            let need_l = wins.iter().any(|(c, _)| {
                needs_lines(&c.condition.left) == Flag::Raised
                    || needs_lines(&c.condition.right) == Flag::Raised
            });
            for r in group {
                let starts = if need_l {
                    ensure_lines(source, &mut out.line_starts)
                } else {
                    &[][..]
                };
                if wins.iter().all(|(c, w)| {
                    eval_cond(
                        c,
                        &EvalCtx {
                            bindings: &r.bindings,
                            source,
                            file,
                            line_starts: starts,
                            facts: &r.facts,
                            window: *w,
                        },
                        &op_fn,
                    )
                    .is_ok()
                }) {
                    self.record(clause, gk.0, &r.bindings, source, &mut out)?;
                }
            }
        }
        finalize_hits(program, || self.tree.comments(), source, out)
    }

    fn eval_simple(
        &self,
        cond: &CompiledCondition,
        bindings: &[BoundSlot<T::Node>],
        facts: &mut Vec<FactEntry>,
        file: NameText<'_>,
        source: &[u8],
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
        let starts = if needs_lines(&cond.condition.left) == Flag::Lowered
            && needs_lines(&cond.condition.right) == Flag::Lowered
        {
            &[][..]
        } else {
            ensure_lines(source, ls)
        };
        let op_fn = |n: T::Node| self.tree.operator(n);
        Ok(
            if eval_cond(
                cond,
                &EvalCtx {
                    bindings,
                    source,
                    file,
                    line_starts: starts,
                    facts,
                    window: Err(EvalReject::Undefined),
                },
                &op_fn,
            )
            .is_ok()
            {
                Flag::Raised
            } else {
                Flag::Lowered
            },
        )
    }

    fn step_cond(
        &self,
        cond: &CompiledCondition,
        mut row: FactRow<T::Node>,
        file: NameText<'_>,
        source: &[u8],
        ls: &mut Vec<Count>,
        out: &mut Vec<FactRow<T::Node>>,
    ) -> Result<(), WalkError> {
        for r in &cond.reads {
            if row
                .facts
                .iter()
                .any(|f| f.slot == r.slot && f.prop == r.property)
            {
                continue;
            }
            let Some(b) = row.bindings.iter().find(|s| s.slot == r.slot).copied() else {
                return Ok(());
            };
            let val = self.read_fact(b, r.property)?;
            if let MatchValue::Path(query) = &cond.condition.right {
                let SyntaxValue::Number(en) = val else {
                    return Ok(());
                };
                let Ok(entry) = usize::try_from(i64::from(en)) else {
                    return Ok(());
                };
                let graph = self.tree.flow_graph()?;
                for sp in self.service.reachability.paths(
                    graph,
                    entry.into(),
                    query,
                    ByteSpan {
                        start: b.start,
                        end: b.end,
                    },
                )? {
                    let (mut nb, mut nf) = (row.bindings.clone(), row.facts.clone());
                    if let Some(t) = nb.iter_mut().find(|s| s.slot == r.slot) {
                        t.start = sp.start;
                        t.end = sp.end;
                    }
                    nf.push(FactEntry {
                        slot: r.slot,
                        prop: r.property,
                        val: SyntaxValue::Number(en),
                    });
                    out.push(FactRow {
                        bindings: nb,
                        facts: nf,
                    });
                }
                return Ok(());
            }
            if let SyntaxValue::Items(ref items) = val
                && is_col(r.property) == Flag::Raised
            {
                for item in items {
                    let (mut nb, mut nf) = (row.bindings.clone(), row.facts.clone());
                    if let Some(e) = nb.iter_mut().find(|s| s.slot == r.slot) {
                        if matches!(
                            r.property,
                            SyntaxProperty::BindingDeclaration | SyntaxProperty::BindingTarget
                        ) {
                            e.start = item.span.start;
                            e.end = item.span.end;
                            if r.property == SyntaxProperty::BindingDeclaration {
                                e.id = NodeIdentity {
                                    start: e.start,
                                    end: e.end,
                                    kind: KindBits(0),
                                };
                            }
                        } else {
                            e.start = Offset(
                                b.start
                                    .0
                                    .checked_add(item.span.start.0)
                                    .ok_or(WalkError::Library)?,
                            );
                            e.end = Offset(
                                b.start
                                    .0
                                    .checked_add(item.span.end.0)
                                    .ok_or(WalkError::Library)?,
                            );
                            if e.start > e.end || e.end > b.end {
                                return Err(WalkError::Library);
                            }
                        }
                    }
                    nf.push(FactEntry {
                        slot: r.slot,
                        prop: r.property,
                        val: SyntaxValue::Text(render_item(r.property, item)?.into()),
                    });
                    self.step_cond(
                        cond,
                        FactRow {
                            bindings: nb,
                            facts: nf,
                        },
                        file,
                        source,
                        ls,
                        out,
                    )?;
                }
                return Ok(());
            }
            row.facts.push(FactEntry {
                slot: r.slot,
                prop: r.property,
                val,
            });
        }
        if matches!(cond.condition.right, MatchValue::Path(_))
            || has_win(&cond.condition.left) == Flag::Raised
            || has_win(&cond.condition.right) == Flag::Raised
        {
            out.push(row);
            return Ok(());
        }
        let starts = if needs_lines(&cond.condition.left) == Flag::Lowered
            && needs_lines(&cond.condition.right) == Flag::Lowered
        {
            &[][..]
        } else {
            ensure_lines(source, ls)
        };
        let op_fn = |n: T::Node| self.tree.operator(n);
        if eval_cond(
            cond,
            &EvalCtx {
                bindings: &row.bindings,
                source,
                file,
                line_starts: starts,
                facts: &row.facts,
                window: Err(EvalReject::Undefined),
            },
            &op_fn,
        )
        .is_ok()
        {
            out.push(row);
        }
        Ok(())
    }

    fn eval_or(
        &self,
        og: &CompiledOrGroup,
        bindings: &[BoundSlot<T::Node>],
        facts: &mut Vec<FactEntry>,
        file: NameText<'_>,
        source: &[u8],
        ls: &mut Vec<Count>,
    ) -> Result<Flag, WalkError> {
        for br in &og.0 {
            let mut ok = Flag::Raised;
            for c in br {
                if self.eval_simple(c, bindings, facts, file, source, ls)? == Flag::Lowered {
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

    fn record(
        &self,
        clause: &CompiledClause,
        cid: ClauseId,
        bindings: &[BoundSlot<T::Node>],
        src: &[u8],
        out: &mut OutState<Pol::Facts>,
    ) -> Result<(), WalkError> {
        let Some(cand) = project(clause, bindings, src, &mut out.line_starts) else {
            return Ok(());
        };
        let (hk, sk) = ((cand.rule, cand.id), (cand.start, cand.end));
        if matches!(
            clause.extent,
            MatchExtent::Exclude(_) | MatchExtent::ExcludeSpan(_)
        ) {
            let _ = out.excluded.insert((hk, sk));
            return Ok(());
        }
        if clause.extent == MatchExtent::First {
            let e = out.earliest.entry(hk).or_insert(sk);
            if sk < *e {
                *e = sk;
            }
        }
        match &clause.policy {
            CompiledPolicy::Comments(_) => out.governed.push((cand, cid)),
            CompiledPolicy::Suppress(req) => {
                if policy_disposition(
                    self.tree,
                    self.policy,
                    req,
                    bindings,
                    cand,
                    src,
                    &out.policy_facts,
                )? == Disposition::Publish
                {
                    out.published.push(cand);
                }
            }
            CompiledPolicy::Unconditional => out.published.push(cand),
        }
        Ok(())
    }
}
