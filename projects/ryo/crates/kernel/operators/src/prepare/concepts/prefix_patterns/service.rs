//! Core multi-hop tree-pattern state construction, conjunct lowering, and connectivity helpers.
use super::interface::PrefixPatternsServicePort;
use super::schema::ResolvedInputChain;
use super::schema::{Conjunct, PatternSelection};
use crate::compare::types::{Comparator, LiteralWord, Scalar};
use crate::operator_catalog::collections::operators::select::types::Multiplicity;
use crate::operator_catalog::concepts::select_execution::schema::Conjuncts;
use crate::operator_catalog::types::OperatorCall;
use crate::prepare::concepts::prefix::schema::Chains;
use crate::prepare::concepts::prefix::schema::TreeProjection;
use crate::prepare::concepts::prefix::schema::{
    ChainLink, ChainState, KindConstraint, PrefixColMap, PrefixCompiler, RegState,
};
use crate::prepare::concepts::prefix::types::Lowering;
use crate::prepare::concepts::prefix::types::{
    CheckPolarity, ExistentialCheck, PatternChildOrdinal, PatternCountLit, PatternGuard,
    PrefixDedup, PrefixMaterializeMode, PrefixOutCol, PrefixPhysicalCol, PrefixReg, ProbeStep,
};
use crate::prepare::concepts::prefix::types::{FieldCondition, FieldConstraint, NodeCheck};
use crate::prepare::concepts::prefix_fields::service as prefix_fields;
use crate::prepare::concepts::prefix_predicates::interface::PrefixPredicatesServicePort;
use crate::prepare::types::{BoundGraph, BoundNode, BoundSource, Producer, StepScope, TreeForm};
use crate::steps::types::NodeAddress;
use crate::steps::types::{PlanNodeId, SourceOrdinal};
use instrumentation::Instruments;
use ryo_symbols::intern::types::Dictionary;
use ryo_symbols::lookup::interface::LookupServicePort;
use ryo_symbols::lookup::types::TextLookup;
use ryo_table::table::types::CellKind;
use ryo_tree::tree_read::types::Presence;

/// Flip a comparison operator when its operands are swapped (`a < b` <-> `b > a`).
pub(crate) const fn flip_cmp(op: Comparator) -> Comparator {
    match op {
        Comparator::Less => Comparator::Greater,
        Comparator::LessOrEqual => Comparator::GreaterOrEqual,
        Comparator::Greater => Comparator::Less,
        Comparator::GreaterOrEqual => Comparator::LessOrEqual,
        other @ (Comparator::Equal | Comparator::NotEqual) => other,
    }
}

/// Result of scanning a scalar expression for a unique `Kind`/`Text` register reference.
enum SingleRegRef {
    /// Expression referenced zero symbol columns (pure literals).
    None,
    /// Expression referenced exactly one register.
    One(PrefixReg),
}

/// Inspect a scalar expression to find the unique `PrefixReg` referenced by its `Kind`/`Text` columns.
fn single_referenced_reg(scalar: &Scalar, cols: PrefixColMap<'_>) -> Option<SingleRegRef> {
    fn visit(scalar: &Scalar, cols: PrefixColMap<'_>, found: &mut Option<PrefixReg>) -> Presence {
        match scalar {
            Scalar::Column(_, _, CellKind::Symbol) => {
                match PrefixOutCol::try_from((scalar, cols)).ok() {
                    Some(PrefixOutCol::Tree(
                        reg,
                        PrefixPhysicalCol::Kind | PrefixPhysicalCol::Text,
                    )) => {
                        if let Some(prev) = found {
                            if *prev != reg {
                                return Presence::Absent;
                            }
                        } else {
                            *found = Some(reg);
                        }
                        Presence::Present
                    }
                    _ => Presence::Absent,
                }
            }
            Scalar::Value(..) => Presence::Present,
            Scalar::And(lhs, rhs) | Scalar::Or(lhs, rhs) | Scalar::Compare(_, lhs, rhs) => {
                if visit(lhs, cols, found) == Presence::Present
                    && visit(rhs, cols, found) == Presence::Present
                {
                    Presence::Present
                } else {
                    Presence::Absent
                }
            }
            Scalar::Not(inner) | Scalar::Test(_, inner, _) | Scalar::MemberSet(inner, ..) => {
                visit(inner, cols, found)
            }
            Scalar::Member(left, items, _) => {
                if visit(left, cols, found) == Presence::Present
                    && items
                        .iter()
                        .all(|item| visit(item, cols, found) == Presence::Present)
                {
                    Presence::Present
                } else {
                    Presence::Absent
                }
            }
            Scalar::Column(..) | Scalar::RejectedPattern(..) | Scalar::Call(..) => Presence::Absent,
        }
    }
    let mut found = None;
    (visit(scalar, cols, &mut found) == Presence::Present)
        .then(|| found.map_or(SingleRegRef::None, SingleRegRef::One))
}

/// Try applying a structural comparison (`File == File`, `Id ==/!= Id`, `Ordinal <op> Ordinal/Lit`).
fn apply_structural_compare(
    chain: &mut ChainState,
    op: Comparator,
    left: &Scalar,
    right: &Scalar,
    cols: PrefixColMap<'_>,
) -> Option<()> {
    let l_col = PrefixOutCol::try_from((left, cols)).ok();
    let r_col = PrefixOutCol::try_from((right, cols)).ok();
    if let (Some(lc), Some(rc)) = (l_col, r_col) {
        match (lc, rc, op) {
            (
                PrefixOutCol::Tree(_, PrefixPhysicalCol::File),
                PrefixOutCol::Tree(_, PrefixPhysicalCol::File),
                Comparator::Equal,
            ) => return Some(()),
            (
                PrefixOutCol::Tree(ra, PrefixPhysicalCol::Id),
                PrefixOutCol::Tree(rb, PrefixPhysicalCol::Id),
                Comparator::Equal,
            ) if ra == rb => return Some(()),
            (
                PrefixOutCol::Tree(ra, PrefixPhysicalCol::Id),
                PrefixOutCol::Tree(rb, PrefixPhysicalCol::Id),
                Comparator::NotEqual,
            ) => {
                if ra == rb {
                    return None;
                }
                let guard = PatternGuard::RegNe(ra.min(rb), ra.max(rb));
                if !chain.guards.contains(&guard) {
                    chain.guards.push(guard);
                }
                return Some(());
            }
            (
                PrefixOutCol::Tree(ra, PrefixPhysicalCol::Ordinal),
                PrefixOutCol::Tree(rb, PrefixPhysicalCol::Ordinal),
                cmp_op,
            ) => {
                let guard = PatternGuard::OrdinalCmp(ra, rb, cmp_op);
                if !chain.guards.contains(&guard) {
                    chain.guards.push(guard);
                }
                return Some(());
            }
            _ => {}
        }
    }
    if let (
        Some(PrefixOutCol::Tree(reg, PrefixPhysicalCol::Ordinal)),
        Scalar::Value(CellKind::Number, word),
    ) = (l_col, right)
    {
        let Ok(lit) = u32::try_from(u64::from(*word)) else {
            return None;
        };
        chain
            .guards
            .push(PatternGuard::OrdinalLit(reg, op, PatternChildOrdinal(lit)));
        return Some(());
    }
    if let (
        Scalar::Value(CellKind::Number, word),
        Some(PrefixOutCol::Tree(reg, PrefixPhysicalCol::Ordinal)),
    ) = (left, r_col)
    {
        let Ok(lit) = u32::try_from(u64::from(*word)) else {
            return None;
        };
        chain.guards.push(PatternGuard::OrdinalLit(
            reg,
            flip_cmp(op),
            PatternChildOrdinal(lit),
        ));
        return Some(());
    }
    let (reg, idx, norm_op, raw) = match (l_col, right, left, r_col) {
        (Some(PrefixOutCol::ChildCount(reg, idx)), Scalar::Value(CellKind::Number, word), _, _) => {
            (reg, idx, op, u64::from(*word))
        }
        (_, _, Scalar::Value(CellKind::Number, word), Some(PrefixOutCol::ChildCount(reg, idx))) => {
            (reg, idx, flip_cmp(op), u64::from(*word))
        }
        _ => return None,
    };
    if raw == u64::MAX {
        return None;
    }
    chain.guards.push(PatternGuard::ChildCountLit(
        reg,
        idx,
        norm_op,
        PatternCountLit(raw.cast_signed()),
    ));
    Some(())
}

/// Selected syntax patterns for prefix compilation.
#[derive(Clone)]
pub(super) struct PrefixPatternsService<I, W, C> {
    /// Record prefix decisions.
    instruments: I,
    /// Resolve literal words.
    words: W,
    /// Worker-selected scalar lowering and interning.
    predicates: C,
}
impl<I: Instruments, W: LookupServicePort, C: PrefixPredicatesServicePort>
    PrefixPatternsService<I, W, C>
{
    /// Install the caller's selection.
    pub(super) const fn new(instruments: I, words: W, predicates: C) -> Self {
        Self {
            instruments,
            words,
            predicates,
        }
    }
}
impl<I: Instruments, W: LookupServicePort, C: PrefixPredicatesServicePort> PrefixPatternsServicePort
    for PrefixPatternsService<I, W, C>
{
    /// Compile one single-source `Select` step on top of a pure single-node `Elements` chain.
    fn compile_single_reg_select(
        &self,
        prev: &ChainState,
        PatternSelection(selection): PatternSelection<'_>,
        symbols: &Dictionary,
        compiler: &mut PrefixCompiler,
    ) -> Lowering<ChainState> {
        let result = (|| {
            if selection.admission.is_some() {
                return None;
            }
            let trivial_true = matches!(
                selection.condition,
                Scalar::Value(CellKind::Flag, word) if u64::from(word) == 1
            );
            if prev.mode != PrefixMaterializeMode::Direct
                && !(selection.multiplicity == Multiplicity::Distinct && trivial_true)
            {
                return None;
            }
            if prev.dedup == PrefixDedup::Distinct && selection.multiplicity == Multiplicity::All {
                return None;
            }
            let reg = prev.regs.first()?;
            let mut output_cols = Vec::with_capacity(selection.values.len());
            for value in &selection.values {
                match value {
                    Scalar::Column(source, col, _) if usize::from(*source) == 0 => {
                        let Ok(idx) = usize::try_from(u32::from(*col)) else {
                            return None;
                        };
                        output_cols.push(*prev.output_cols.get(idx)?);
                    }
                    Scalar::Value(kind, word) => {
                        output_cols.push(PrefixOutCol::Const(*kind, *word));
                    }
                    Scalar::Column(..)
                    | Scalar::Compare(..)
                    | Scalar::And(..)
                    | Scalar::Or(..)
                    | Scalar::Not(_)
                    | Scalar::Member(..)
                    | Scalar::MemberSet(..)
                    | Scalar::Test(..)
                    | Scalar::RejectedPattern(..)
                    | Scalar::Call(..) => return None,
                }
            }
            let step_expr = Option::from(self.predicates.compile_register(
                &selection.condition,
                PrefixReg(0),
                PrefixColMap::Single(&prev.output_cols),
                symbols,
                compiler,
                reg.reads_base_text,
            ))?;
            let expr = reg.expr.clone() & step_expr;
            if reg.reads_base_text == Presence::Present {
                let prev_kinds = KindConstraint::from((&reg.expr, Presence::Present));
                if matches!(prev_kinds, KindConstraint::Only(_))
                    && KindConstraint::from((&expr, Presence::Present)) != prev_kinds
                {
                    return None;
                }
            }
            let has_finite_kinds = matches!(
                KindConstraint::from((&expr,reg.reads_base_text)),
                KindConstraint::Only(ks) if !ks.is_empty()
            );
            let has_id = output_cols
                .iter()
                .any(|col| matches!(col, PrefixOutCol::Tree(PrefixReg(0), PrefixPhysicalCol::Id)));
            let dedup = if selection.multiplicity == Multiplicity::Distinct && !has_id {
                PrefixDedup::Distinct
            } else {
                PrefixDedup::None
            };
            Some(ChainState {
                elements_rel: prev.elements_rel,
                edges_rel: None,
                regs: vec![RegState {
                    expr,
                    field: FieldCondition::default(),
                    must_have_parent: Presence::Absent,
                    reads_base_text: reg.reads_base_text,
                    unfiltered_text_source: if has_finite_kinds {
                        Presence::Absent
                    } else {
                        reg.reads_base_text
                    },
                }],
                links: Vec::new(),
                guards: Vec::new(),
                checks: Vec::new(),
                child_counts: Vec::new(),
                upstream_text_kinds: Vec::new(),
                upstream_text_fields: Vec::new(),
                rhs_text_kinds: Vec::new(),
                rhs_text_fields: Vec::new(),
                upstream_all_spans: Presence::Absent,
                rhs_all_spans: Presence::Absent,
                output_cols: output_cols.into_boxed_slice(),
                dedup,
                mode: PrefixMaterializeMode::Direct,
            })
        })();
        result.map_or(Lowering::Declined, Lowering::Compiled)
    }
    /// Apply one flattened conjunct onto `chain` using zero-allocation [`PrefixColMap`] resolution.
    fn apply_one_conjunct(
        &self,
        chain: &mut ChainState,
        Conjunct(conjunct): Conjunct<'_>,
        cols: PrefixColMap<'_>,
        symbols: &Dictionary,
        compiler: &mut PrefixCompiler,
    ) -> Lowering<()> {
        let result = (|| {
            match conjunct {
                Scalar::Value(CellKind::Flag, word) => match u64::from(*word) {
                    1 => return Some(()),
                    _ => return None,
                },
                Scalar::Compare(op, left, right) => {
                    if apply_structural_compare(chain, *op, left, right, cols).is_some() {
                        return Some(());
                    }
                }
                Scalar::Column(..)
                | Scalar::Value(..)
                | Scalar::And(..)
                | Scalar::Or(..)
                | Scalar::Not(_)
                | Scalar::Member(..)
                | Scalar::MemberSet(..)
                | Scalar::Test(..)
                | Scalar::RejectedPattern(..)
                | Scalar::Call(..) => {}
            }

            let empty_word = match self.words.find(symbols, [].as_slice().into()) {
                TextLookup::Found(id) => Some(LiteralWord(u64::from(u32::from(id)))),
                TextLookup::Missing => None,
            };
            if let Some(rf) = prefix_fields::compile_field_scalar(conjunct, cols, empty_word) {
                let slot = chain.regs.get_mut(usize::from(rf.reg.0))?;
                slot.field = slot.field.clone() & rf.cond;
                if FieldConstraint::from(&slot.field) == FieldConstraint::Never {
                    return None;
                }
                return Some(());
            }

            if let Some(SingleRegRef::One(reg)) = single_referenced_reg(conjunct, cols) {
                let slot = chain.regs.get_mut(usize::from(reg.0))?;
                let step_expr = Option::from(self.predicates.compile_register(
                    conjunct,
                    reg,
                    cols,
                    symbols,
                    compiler,
                    slot.reads_base_text,
                ))?;
                let merged_expr = slot.expr.clone() & step_expr;
                if slot.reads_base_text == Presence::Present {
                    let prev_kinds = KindConstraint::from((&slot.expr, Presence::Present));
                    if matches!(prev_kinds, KindConstraint::Only(_))
                        && KindConstraint::from((&merged_expr, Presence::Present)) != prev_kinds
                    {
                        return None;
                    }
                }
                slot.expr = merged_expr;
                return Some(());
            }

            None
        })();
        result.map_or(Lowering::Declined, Lowering::Compiled)
    }

    /// Apply all conjuncts of a single-source `Select` condition onto a multi-register [`ChainState`].
    fn compile_multi_reg_select(
        &self,
        prev: &ChainState,
        PatternSelection(selection): PatternSelection<'_>,
        symbols: &Dictionary,
        compiler: &mut PrefixCompiler,
    ) -> Lowering<ChainState> {
        let result = (|| {
            if selection.admission.is_some() {
                return None;
            }
            let trivial_true = matches!(selection.condition, Scalar::Value(CellKind::Flag, word) if u64::from(word) == 1);
            if prev.mode != PrefixMaterializeMode::Direct
                && !(selection.multiplicity == Multiplicity::Distinct && trivial_true)
            {
                return None;
            }
            if prev.dedup == PrefixDedup::Distinct && selection.multiplicity == Multiplicity::All {
                return None;
            }
            let mut next = prev.clone();
            next.mode = PrefixMaterializeMode::Direct;
            let Conjuncts(conjuncts) = Conjuncts::from(&selection.condition);
            let has_filter = conjuncts
                .iter()
                .any(|conjunct| !matches!(conjunct, Scalar::Value(..)));
            if has_filter {
                prefix_fields::promote_rhs_to_upstream(&mut next);
            }
            let col_map = PrefixColMap::Single(&prev.output_cols);
            for conjunct in conjuncts {
                let () = Option::from(self.apply_one_conjunct(
                    &mut next,
                    Conjunct(conjunct),
                    col_map,
                    symbols,
                    compiler,
                ))?;
            }
            for (prev_reg, next_reg) in prev.regs.iter().zip(&mut next.regs) {
                if prev_reg.unfiltered_text_source == Presence::Present
                    && matches!(
                        KindConstraint::from((&next_reg.expr,Presence::Present)),
                        KindConstraint::Only(ks) if !ks.is_empty()
                    )
                {
                    next.upstream_all_spans = Presence::Present;
                    next_reg.unfiltered_text_source = Presence::Absent;
                }
            }
            let mut output_cols = Vec::with_capacity(selection.values.len());
            for value in &selection.values {
                match value {
                    Scalar::Column(source, col, _) if usize::from(*source) == 0 => {
                        let Ok(idx) = usize::try_from(u32::from(*col)) else {
                            return None;
                        };
                        output_cols.push(*prev.output_cols.get(idx)?);
                    }
                    Scalar::Value(kind, word) => {
                        output_cols.push(PrefixOutCol::Const(*kind, *word));
                    }
                    Scalar::Column(..)
                    | Scalar::Compare(..)
                    | Scalar::And(..)
                    | Scalar::Or(..)
                    | Scalar::Not(_)
                    | Scalar::Member(..)
                    | Scalar::MemberSet(..)
                    | Scalar::Test(..)
                    | Scalar::RejectedPattern(..)
                    | Scalar::Call(..) => return None,
                }
            }
            next.output_cols = output_cols.into_boxed_slice();
            finalize_multiplicity(&mut next, selection.multiplicity, prev.dedup);
            Some(next)
        })();
        result.map_or(Lowering::Declined, Lowering::Compiled)
    }
    fn resolve_pair_inputs(
        &self,
        graph: &BoundGraph,
        bound: &BoundNode,
        Chains(chains): Chains<'_>,
    ) -> Lowering<[ResolvedInputChain; 2]> {
        let kit = &self.instruments;
        let point = concat!(module_path!(), stringify!(::resolve_pair_inputs)).into();
        let start = kit.enter(point);
        let resolve = |index: SourceOrdinal| resolve_input_chain(graph, bound, index, chains);
        let result =
            resolve(0.into()).and_then(|left| resolve(1.into()).map(|right| [left, right]));
        let outcome = if result.is_some() {
            stringify!(Resolved)
        } else {
            stringify!(Declined)
        };
        kit.outcome(point, outcome.into());
        kit.leave(start, &[]);
        result.map_or(Lowering::Declined, Lowering::Compiled)
    }
}
/// Set `chain.dedup` and fold unprojected leaf registers into `Exists` checks when `Distinct`.
pub(crate) fn finalize_multiplicity(
    chain: &mut ChainState,
    multiplicity: Multiplicity,
    prev_dedup: PrefixDedup,
) {
    if multiplicity == Multiplicity::Distinct {
        fold_unprojected_leaves_to_exists(chain);
        chain.dedup = PrefixDedup::from((&*chain, prev_dedup));
    } else {
        chain.dedup = PrefixDedup::None;
    }
}

/// Remap register indices in `chain` when removing register `removed`.
fn remove_reg(chain: &mut ChainState, removed: PrefixReg) {
    let rem_idx = usize::from(removed.0);
    drop(chain.regs.remove(rem_idx));
    let remap = |reg: PrefixReg| -> PrefixReg {
        if reg.0 > removed.0 {
            PrefixReg(reg.0 - 1)
        } else {
            reg
        }
    };
    for link in &mut chain.links {
        match link {
            ChainLink::ParentChild { parent, child } => {
                *parent = remap(*parent);
                *child = remap(*child);
            }
            ChainLink::Axis { from, related, .. } => {
                *from = remap(*from);
                *related = remap(*related);
            }
        }
    }
    for guard in &mut chain.guards {
        match guard {
            PatternGuard::RegNe(lhs, rhs) | PatternGuard::OrdinalCmp(lhs, rhs, _) => {
                *lhs = remap(*lhs);
                *rhs = remap(*rhs);
            }
            PatternGuard::OrdinalLit(reg, ..) | PatternGuard::ChildCountLit(reg, ..) => {
                *reg = remap(*reg);
            }
        }
    }
    for check in &mut chain.checks {
        check.host = remap(check.host);
    }
    for col in &mut chain.output_cols {
        match col {
            PrefixOutCol::Tree(reg, _) | PrefixOutCol::ChildCount(reg, _) => *reg = remap(*reg),
            PrefixOutCol::Const(..) | PrefixOutCol::ConstText(_) => {}
        }
    }
}

/// Attempt to fold one unprojected leaf register into an `ExistentialCheck(Exists)`.
fn try_fold_one_leaf(chain: &mut ChainState, leaf: PrefixReg) -> Presence {
    let reg_idx = usize::from(leaf.0);
    let used_in_out = chain.output_cols.iter().any(|col| {
        matches!(
            col,
            PrefixOutCol::Tree(reg, _) | PrefixOutCol::ChildCount(reg, _) if *reg == leaf
        )
    });
    let used_in_guard = chain.guards.iter().any(|guard| match *guard {
        PatternGuard::RegNe(lhs, rhs) | PatternGuard::OrdinalCmp(lhs, rhs, _) => {
            lhs == leaf || rhs == leaf
        }
        PatternGuard::OrdinalLit(reg, ..) | PatternGuard::ChildCountLit(reg, ..) => reg == leaf,
    });
    let used_in_check = chain.checks.iter().any(|chk| chk.host == leaf);
    if used_in_out || used_in_guard || used_in_check {
        return Presence::Absent;
    }
    let incident: Vec<usize> = chain
        .links
        .iter()
        .enumerate()
        .filter_map(|(idx, link)| match link {
            ChainLink::ParentChild { parent, child } if *parent == leaf || *child == leaf => {
                Some(idx)
            }
            ChainLink::Axis { from, related, .. } if *from == leaf || *related == leaf => Some(idx),
            ChainLink::ParentChild { .. } | ChainLink::Axis { .. } => None,
        })
        .collect();
    let [link_idx] = incident.as_slice() else {
        return Presence::Absent;
    };
    let Some(leaf_reg) = chain.regs.get(reg_idx) else {
        return Presence::Absent;
    };
    let other_has_kind = chain.regs.iter().enumerate().any(|(idx, reg)| {
        idx != reg_idx
            && matches!(
                KindConstraint::from((&reg.expr,reg.reads_base_text)),
                KindConstraint::Only(ks) if !ks.is_empty()
            )
    });
    if !other_has_kind {
        return Presence::Absent;
    }
    let Some(target) = NodeCheck::try_from(leaf_reg).ok() else {
        return Presence::Absent;
    };
    let leaf_req_kinds =
        (leaf_reg.reads_base_text == Presence::Present).then(|| target.required_kinds.clone());
    let (host, step) = match chain.links.get(*link_idx) {
        Some(ChainLink::ParentChild { parent, child }) if *child == leaf => {
            (*parent, ProbeStep::ToChild { target })
        }
        Some(ChainLink::Axis {
            from,
            related,
            direction,
            domain,
            ..
        }) if *related == leaf => (
            *from,
            ProbeStep::Axis {
                direction: *direction,
                domain: domain.clone(),
                target,
            },
        ),
        _ => return Presence::Absent,
    };
    if let Some(kinds) = leaf_req_kinds {
        if kinds.is_empty() {
            chain.upstream_all_spans = Presence::Present;
        } else {
            chain.upstream_text_kinds.extend_from_slice(&kinds);
        }
    }
    drop(chain.links.remove(*link_idx));
    chain.checks.push(ExistentialCheck {
        host,
        polarity: CheckPolarity::Exists,
        host_cond: NodeCheck::default(),
        steps: Box::new([step]),
    });
    remove_reg(chain, leaf);
    Presence::Present
}

/// Under `Multiplicity::Distinct`, fold any unprojected leaf register into an `ExistentialCheck(Exists)`.
fn fold_unprojected_leaves_to_exists(chain: &mut ChainState) {
    loop {
        if chain.regs.len() <= 1 {
            break;
        }
        let mut folded = false;
        for reg_idx in (0..chain.regs.len()).rev() {
            if let Ok(raw) = u8::try_from(reg_idx)
                && try_fold_one_leaf(chain, PrefixReg(raw)) == Presence::Present
            {
                folded = true;
                break;
            }
        }
        if !folded {
            break;
        }
    }
}

/// Whether `src_id` is a clean per-file `OperatorCall::Base` wrapping `TreeForm::Elements | Edges`.
fn is_base_tree_node(graph: &BoundGraph, src_id: PlanNodeId) -> Presence {
    let Some(up) = graph.nodes.get(NodeAddress::from(src_id).0) else {
        return Presence::Absent;
    };
    let direct = matches!(up.call, OperatorCall::Base(_))
        && up.fault.is_none()
        && up.lifetime == StepScope::PerFile
        && matches!(
            up.sources.as_slice(),
            [BoundSource::Tree {
                form: TreeForm::Elements | TreeForm::Edges,
                ..
            }]
        );
    if direct {
        Presence::Present
    } else {
        Presence::Absent
    }
}

/// Resolve one input ordinal of `bound` to a [`ResolvedInputChain`].
/// Single-hop `Base(Tree(Elements | Edges))` nodes are treated as direct tree sources, matching
/// `native_keyed::resolve_tree_with_budget`.
pub(crate) fn resolve_input_chain(
    graph: &BoundGraph,
    bound: &BoundNode,
    ordinal: SourceOrdinal,
    chains: &[Option<ChainState>],
) -> Option<ResolvedInputChain> {
    let idx = usize::from(ordinal);
    let mut resolved = match (bound.producers.get(idx), bound.sources.get(idx)) {
        (Some(Producer::Relation(rel)), Some(BoundSource::Tree { form, columns, .. })) => {
            let shape = bound.source_shapes.get(idx)?;
            let chain = match form {
                TreeForm::Elements => {
                    ChainState::try_from(TreeProjection::Elements(*rel, columns, shape)).ok()?
                }
                TreeForm::Edges => {
                    ChainState::try_from(TreeProjection::Edges(*rel, columns, shape)).ok()?
                }
                TreeForm::Places | TreeForm::TokenLinks => return None,
            };
            ResolvedInputChain {
                chain,
                is_direct: Presence::Present,
            }
        }
        (Some(Producer::Node(src_id)), _) => {
            let prev = chains
                .get(NodeAddress::from(*src_id).0)
                .and_then(Option::as_ref)?;
            ResolvedInputChain {
                chain: prev.clone(),
                is_direct: is_base_tree_node(graph, *src_id),
            }
        }
        _ => return None,
    };
    // `native_keyed` declines keyed reads on `Elements` whenever `text` is projected, so any
    // unfiltered base-text source is pulled in full by the reference evaluator and is not direct.
    if resolved
        .chain
        .regs
        .iter()
        .any(|reg| reg.unfiltered_text_source == Presence::Present)
    {
        resolved.is_direct = Presence::Absent;
    }
    Some(resolved)
}
