//! Wave C3d prefix fusion compilation for `Extend`, child-count `GroupCount`, and `Union`.

use crate::compare::types::LiteralWord;
use crate::compare::types::{Comparator, PlanConstant, PlanNumber};
use crate::kernels::concepts::recipe::types::BoundOperation;
use crate::operands::types::{CountedRows, OptionalColumn};
use crate::operator_catalog::types::ExtendArguments;
use crate::prepare::concepts::demands::service::plan_index;
use crate::prepare::concepts::prefix::constants::MAX_UNION_BRANCHES;
use crate::prepare::concepts::prefix::schema::{
    ChainLink, ChainState, CompiledExpr, KindConstraint, MatcherKey, PredKey, PrefixCompiler,
    StepResult,
};
use crate::prepare::concepts::prefix::types::{
    BytePredicate, ChildCountIdx, ChildCountSpec, ChildOrdinalGuard, MatcherPlan, PatternCountLit,
    PatternGuard, PrefixAtom, PrefixCondition, PrefixDedup, PrefixMatcher, PrefixMatcherId,
    PrefixMaterializeMode, PrefixNodeBinding, PrefixOutCol, PrefixPatternBytes, PrefixPhysicalCol,
    PrefixReg, PrefixTextId, UnionBranch,
};
use crate::prepare::concepts::prefix_anchors::interface::PrefixAnchorsServicePort as _;
use crate::prepare::concepts::prefix_fields::service::{
    build_node_check, is_pure_single_node, is_selective_seed_condition, promote_rhs_to_upstream,
};
use crate::prepare::concepts::prefix_patterns::service::output_determines_all_regs;
use crate::prepare::concepts::prefix_predicates::interface::PrefixPredicatesServicePort as _;
use crate::prepare::concepts::prefix_predicates::service::{
    and_expr, condition_needs, extract_kinds, intern_predicate,
};
use crate::prepare::types::{BoundNode, Producer};
use crate::steps::types::RelationInput;

use ryo_symbols::lookup::types::TextLookup;
use ryo_table::table::{
    schema::{ColumnNumber, Shape},
    types::{CellKind, CellWord},
};
use ryo_tree::tree_read::types::Presence;

/// Intern or reuse a constant UTF-8 text literal in `compiler.texts` for lazy materialization.
pub(crate) fn intern_text(
    compiler: &mut PrefixCompiler,
    bytes: ryo_symbols::lookup::types::TextBytes<'_>,
) -> Option<PrefixTextId> {
    let key = PrefixPatternBytes(<&[u8]>::from(bytes).into());
    if let Some(&existing) = compiler.text_index.get(&key) {
        return Some(existing);
    }
    let Ok(raw) = u32::try_from(compiler.texts.len()) else {
        return None;
    };
    let id = PrefixTextId(raw);
    compiler.texts.push(key.clone());
    let _old = compiler.text_index.insert(key, id);
    Some(id)
}

/// Extract parent-bound key columns and validate parent `Id` presence for child-count `GroupCount`.
fn collect_group_count_keys(
    prev: &ChainState,
    source_shape: &Shape,
    keys: &[ryo_table::table::types::ColumnName],
    parent_reg: PrefixReg,
) -> Option<Vec<PrefixOutCol>> {
    let mut output_cols = Vec::with_capacity(keys.len() + 1);
    let mut has_parent_id = false;
    for key_name in keys {
        let Ok(ord) =
            crate::operator_catalog::concepts::columns::service::ordinal(source_shape, key_name)
        else {
            return None;
        };
        let Ok(idx) = usize::try_from(u32::from(ord)) else {
            return None;
        };
        match *prev.output_cols.get(idx)? {
            PrefixOutCol::Tree(reg, phys) if reg == parent_reg => {
                if phys == PrefixPhysicalCol::Id {
                    has_parent_id = true;
                }
                output_cols.push(PrefixOutCol::Tree(PrefixReg(0), phys));
            }
            other @ (PrefixOutCol::Const(..) | PrefixOutCol::ConstText(_)) => {
                output_cols.push(other);
            }
            PrefixOutCol::Tree(..) | PrefixOutCol::ChildCount(..) => return None,
        }
    }
    if !has_parent_id {
        return None;
    }
    output_cols.push(PrefixOutCol::ChildCount(PrefixReg(0), ChildCountIdx(0)));
    Some(output_cols)
}

/// Guard split produced while folding a direct child-count `GroupCount` step.
struct SplitGroupCountGuards {
    /// Guards attached to the parent register (remapped to register 0).
    parent_guards: Vec<PatternGuard>,
    /// Ordinal guards required on each counted child.
    child_ordinals: Vec<ChildOrdinalGuard>,
}

/// Partition `prev.guards` into parent ordinal guards and child ordinal guards for `GroupCount`.
fn split_group_count_guards(
    guards: &[PatternGuard],
    parent_reg: PrefixReg,
    child_reg: PrefixReg,
) -> Option<SplitGroupCountGuards> {
    let mut parent_guards: Vec<PatternGuard> = Vec::new();
    let mut child_ordinals: Vec<ChildOrdinalGuard> = Vec::new();
    for guard in guards {
        match *guard {
            PatternGuard::OrdinalLit(reg, op, lit) if reg == parent_reg => {
                parent_guards.push(PatternGuard::OrdinalLit(PrefixReg(0), op, lit));
            }
            PatternGuard::OrdinalLit(reg, op, lit) if reg == child_reg => {
                child_ordinals.push(ChildOrdinalGuard { op, ordinal: lit });
            }
            PatternGuard::RegNe(..)
            | PatternGuard::OrdinalCmp(..)
            | PatternGuard::OrdinalLit(..)
            | PatternGuard::ChildCountLit(..) => return None,
        }
    }
    Some(SplitGroupCountGuards {
        parent_guards,
        child_ordinals,
    })
}

/// Compile a direct child-count `GroupCount` over a 2-register `ParentChild(parent, child)` chain.
fn compile_group_count(prev: &ChainState, bound: &BoundNode) -> Option<ChainState> {
    let crate::operator_catalog::types::OperatorCall::GroupCount(args) = &bound.call else {
        return None;
    };
    if prev.mode != PrefixMaterializeMode::Direct
        || prev.dedup != PrefixDedup::None
        || !prev.child_counts.is_empty()
        || prev.regs.len() != 2
    {
        return None;
    }
    let [ChainLink::ParentChild { parent, child }] = prev.links.as_slice() else {
        return None;
    };
    let (parent_reg, child_reg) = (*parent, *child);
    let source_shape = bound.source_shapes.first()?;
    if let CountedRows::Distinct(name) = &args.distinct {
        let Ok(ord) =
            crate::operator_catalog::concepts::columns::service::ordinal(source_shape, name)
        else {
            return None;
        };
        let Ok(idx) = usize::try_from(u32::from(ord)) else {
            return None;
        };
        if !matches!(
            prev.output_cols.get(idx),
            Some(PrefixOutCol::Tree(reg, PrefixPhysicalCol::Id)) if *reg == child_reg
        ) {
            return None;
        }
    }
    let SplitGroupCountGuards {
        mut parent_guards,
        child_ordinals,
    } = split_group_count_guards(&prev.guards, parent_reg, child_reg)?;
    let mut parent_checks = Vec::with_capacity(prev.checks.len());
    for check in &prev.checks {
        if check.host != parent_reg {
            return None;
        }
        let mut remapped = check.clone();
        remapped.host = PrefixReg(0);
        parent_checks.push(remapped);
    }
    let output_cols = collect_group_count_keys(prev, source_shape, &args.keys, parent_reg)?;
    let parent_state = prev.regs.get(usize::from(parent_reg.0))?.clone();
    let child_state = prev.regs.get(usize::from(child_reg.0))?;
    let child_check = build_node_check(child_state)?;
    let mut upstream = prev.clone();
    promote_rhs_to_upstream(&mut upstream);
    let mut upstream_text_kinds = upstream.upstream_text_kinds;
    let upstream_text_fields = upstream.upstream_text_fields;
    let mut upstream_all_spans = upstream.upstream_all_spans;
    if child_state.reads_base_text == Presence::Present {
        if child_state.unfiltered_text_source == Presence::Present
            || child_check.required_kinds.is_empty()
        {
            upstream_all_spans = Presence::Present;
        } else {
            upstream_text_kinds.extend_from_slice(&child_check.required_kinds);
        }
    }
    parent_guards.push(PatternGuard::ChildCountLit(
        PrefixReg(0),
        ChildCountIdx(0),
        Comparator::GreaterOrEqual,
        PatternCountLit(1),
    ));
    Some(ChainState {
        elements_rel: prev.elements_rel,
        edges_rel: prev.edges_rel,
        regs: vec![parent_state],
        links: Vec::new(),
        guards: parent_guards,
        checks: parent_checks,
        child_counts: vec![ChildCountSpec {
            child_check,
            child_ordinals: child_ordinals.into_boxed_slice(),
        }],
        upstream_text_kinds,
        upstream_text_fields,
        rhs_text_kinds: Vec::new(),
        rhs_text_fields: Vec::new(),
        upstream_all_spans,
        rhs_all_spans: Presence::Absent,
        output_cols: output_cols.into_boxed_slice(),
        dedup: PrefixDedup::None,
        mode: PrefixMaterializeMode::Direct,
    })
}

/// Align one branch's `output_cols` to the `Union` node's physical column order via `mapping`.
/// Forces `PrefixDedup::Distinct` unless the branch is provably row-unique (`output_determines_all_regs`),
/// so single-branch union materialization never leaks duplicates from bag-valued `Select(All)` branches.
fn align_union_branch(branch: &ChainState, mapping: Option<&[ColumnNumber]>) -> Option<ChainState> {
    if branch.mode != PrefixMaterializeMode::Direct {
        return None;
    }
    let mut next = branch.clone();
    if let Some(cols) = mapping {
        let mut aligned = Vec::with_capacity(cols.len());
        for &ord in cols {
            let Ok(idx) = usize::try_from(u32::from(ord)) else {
                return None;
            };
            aligned.push(*branch.output_cols.get(idx)?);
        }
        next.output_cols = aligned.into_boxed_slice();
    }
    next.dedup = if branch.dedup == PrefixDedup::None
        && output_determines_all_regs(&next) == Presence::Present
    {
        PrefixDedup::None
    } else {
        PrefixDedup::Distinct
    };
    Some(next)
}

/// Compile an N-ary `Union` whose inputs are all fused `Direct` single chains or fused unions.
pub(crate) fn compile_union(
    bound: &BoundNode,
    chains: &[Option<ChainState>],
    unions: &[Option<Vec<ChainState>>],
) -> Option<Vec<ChainState>> {
    if bound.producers.len() < 2 {
        return None;
    }
    let step = bound.binding.as_ref()?;
    let BoundOperation::Columns(column_mappings) = &step.as_ref().as_ref().data else {
        return None;
    };
    let out_cols = bound.shape.as_ref();
    let width = out_cols.len();
    let mut flattened: Vec<ChainState> = Vec::new();
    for (ord, prod) in bound.producers.iter().enumerate() {
        let Producer::Node(src_id) = prod else {
            return None;
        };
        let src_shape = bound.source_shapes.get(ord)?;
        let src_cols = src_shape.as_ref();
        let mapping = if ord == 0 {
            if src_cols.len() != width
                || src_cols
                    .iter()
                    .zip(out_cols)
                    .any(|(lhs, rhs)| lhs.kind != rhs.kind)
            {
                return None;
            }
            None
        } else {
            let start = ord.checked_sub(1)?.checked_mul(width)?;
            let end = start.checked_add(width)?;
            let slice = column_mappings.get(start..end)?;
            for (&src_ord, out_field) in slice.iter().zip(out_cols) {
                let Ok(src_idx) = usize::try_from(u32::from(src_ord)) else {
                    return None;
                };
                if src_cols.get(src_idx)?.kind != out_field.kind {
                    return None;
                }
            }
            Some(slice)
        };
        let src_idx = plan_index(*src_id).0;
        if let Some(single) = chains.get(src_idx).and_then(Option::as_ref) {
            if single.output_cols.len() != src_cols.len() {
                return None;
            }
            flattened.push(align_union_branch(single, mapping)?);
        } else {
            let sub_branches = unions.get(src_idx).and_then(Option::as_ref)?;
            for sub in sub_branches {
                if sub.output_cols.len() != src_cols.len() {
                    return None;
                }
                flattened.push(align_union_branch(sub, mapping)?);
            }
        }
        if flattened.len() > MAX_UNION_BRANCHES {
            return None;
        }
    }
    if flattened.len() < 2 {
        return None;
    }
    Some(flattened)
}

/// Intern or reuse a deduplicated `SingleNode` [`PrefixMatcherId`].
fn intern_single_node_matcher(
    compiler: &mut PrefixCompiler,
    relation: RelationInput,
    required_kinds: Box<[LiteralWord]>,
    condition: PrefixCondition,
    reads_base_text: Presence,
) -> Option<PrefixMatcherId> {
    let key = MatcherKey::SingleNode {
        relation,
        required_kinds: required_kinds.clone(),
        condition: condition.clone(),
        reads_base_text,
    };
    if let Some(&existing) = compiler.matcher_index.get(&key) {
        return Some(existing);
    }
    let Ok(raw_id) = u32::try_from(compiler.matchers.len()) else {
        return None;
    };
    let id = PrefixMatcherId(raw_id);
    let needs = condition_needs(&condition);
    compiler.matchers.push(PrefixMatcher {
        relation,
        edges_relation: None,
        plan: MatcherPlan::SingleNode {
            required_kinds,
            condition,
            reads_base_text,
            needs_text: needs.text,
            needs_span: needs.span,
        },
    });
    let _old = compiler.matcher_index.insert(key, id);
    Some(id)
}

impl<
    Owner: crate::operator_catalog::concepts::observation::interface::ObservationServicePort
        + crate::compare::concepts::select_binding::interface::SelectBindingServicePort,
> super::interface::PrefixExpandServicePort for Owner
{
    /// Intern a deduplicated [`PrefixMatcher`] for `chain` when it carries a finite kind anchor.
    fn register_chain_matcher(
        &self,
        chain: &ChainState,
        compiler: &mut PrefixCompiler,
    ) -> Option<PrefixNodeBinding> {
        if is_pure_single_node(chain) == Presence::Present {
            let relation = chain.elements_rel?;
            let reg = chain.regs.first()?;
            let KindConstraint::Only(required) = extract_kinds(&reg.expr, reg.reads_base_text)
            else {
                return None;
            };
            let condition = self.bind_kinds(&reg.expr, &required)?;
            let matcher = intern_single_node_matcher(
                compiler,
                relation,
                required.into_boxed_slice(),
                condition,
                reg.reads_base_text,
            )?;
            return Some(PrefixNodeBinding {
                matcher,
                output: chain.output_cols.clone(),
                dedup: chain.dedup,
                mode: chain.mode,
            });
        }

        let relation = chain.elements_rel?;
        let mut built = self.build_tree_pattern(chain)?;
        for node in &mut built.pattern.nodes {
            if !node.required_kinds.is_empty()
                && is_selective_seed_condition(&node.condition, &compiler.predicates)
                    == Presence::Present
            {
                node.seed = intern_single_node_matcher(
                    compiler,
                    relation,
                    node.required_kinds.clone(),
                    node.condition.clone(),
                    node.reads_base_text,
                );
            }
        }
        let pattern = Box::new(built.pattern);
        let key = MatcherKey::TreePattern {
            relation,
            edges_relation: chain.edges_rel,
            pattern: pattern.clone(),
        };
        let matcher = if let Some(&existing) = compiler.matcher_index.get(&key) {
            existing
        } else {
            let Ok(raw_id) = u32::try_from(compiler.matchers.len()) else {
                return None;
            };
            let id = PrefixMatcherId(raw_id);
            compiler.matchers.push(PrefixMatcher {
                relation,
                edges_relation: chain.edges_rel,
                plan: MatcherPlan::TreePattern(pattern),
            });
            let _old = compiler.matcher_index.insert(key, id);
            id
        };
        Some(PrefixNodeBinding {
            matcher,
            output: built.remapped_output,
            dedup: chain.dedup,
            mode: chain.mode,
        })
    }

    fn register_union_matcher(
        &self,
        branches: &[ChainState],
        compiler: &mut PrefixCompiler,
    ) -> Option<PrefixNodeBinding> {
        use instrumentation::Instruments as _;
        let kit = self.operation_observer();
        let point = concat!(module_path!(), stringify!(::register_union_matcher)).into();
        let start = kit.enter(point);
        let result = (|| {
            if branches.len() < 2 {
                return None;
            }
            let mut union_branches: Vec<UnionBranch> = Vec::with_capacity(branches.len());
            for branch in branches {
                if branch.mode != PrefixMaterializeMode::Direct {
                    return None;
                }
                let binding = self.register_chain_matcher(branch, compiler)?;
                if binding.mode != PrefixMaterializeMode::Direct {
                    return None;
                }
                let dedup = if binding.dedup == PrefixDedup::None
                    && output_determines_all_regs(branch) == Presence::Present
                {
                    PrefixDedup::None
                } else {
                    PrefixDedup::Distinct
                };
                union_branches.push(UnionBranch {
                    matcher: binding.matcher,
                    output: binding.output,
                    dedup,
                });
            }
            let Ok(first_idx) = usize::try_from(union_branches.first()?.matcher.0) else {
                return None;
            };
            let first_rel = compiler.matchers.get(first_idx)?.relation;
            let boxed = union_branches.into_boxed_slice();
            let key = MatcherKey::Union {
                branches: boxed.clone(),
            };
            let matcher = if let Some(&existing) = compiler.matcher_index.get(&key) {
                existing
            } else {
                let Ok(raw_id) = u32::try_from(compiler.matchers.len()) else {
                    return None;
                };
                let id = PrefixMatcherId(raw_id);
                compiler.matchers.push(PrefixMatcher {
                    relation: first_rel,
                    edges_relation: None,
                    plan: MatcherPlan::Union(boxed),
                });
                let _old = compiler.matcher_index.insert(key, id);
                id
            };
            Some(PrefixNodeBinding {
                matcher,
                output: Box::new([]),
                dedup: PrefixDedup::Distinct,
                mode: PrefixMaterializeMode::Direct,
            })
        })();
        let outcome = if result.is_some() {
            stringify!(Registered)
        } else {
            stringify!(Declined)
        };
        kit.outcome(point, outcome.into());
        kit.leave(start, &[]);
        result
    }
    fn compile_extend_values(
        &self,
        args: &ExtendArguments,
        symbols: &ryo_symbols::intern::types::Dictionary,
        compiler: &mut PrefixCompiler,
    ) -> Option<Vec<PrefixOutCol>> {
        let mut added = Vec::with_capacity(args.values.len());
        for entry in &args.values {
            match &entry.value {
                PlanConstant::Number(PlanNumber::Whole(n)) => {
                    added.push(PrefixOutCol::Const(
                        CellKind::Number,
                        CellWord::from(i64::from(*n).cast_unsigned()),
                    ));
                }
                PlanConstant::Text(text) => {
                    if let Ok(flag) = text.as_ref().parse::<bool>() {
                        added.push(PrefixOutCol::Const(
                            CellKind::Flag,
                            CellWord::from(u64::from(flag)),
                        ));
                    } else {
                        let bytes = text.as_ref().as_bytes();
                        match self.literals().find(symbols, bytes.into()) {
                            TextLookup::Found(id) => added.push(PrefixOutCol::Const(
                                CellKind::Symbol,
                                CellWord::from(u64::from(u32::from(id))),
                            )),
                            TextLookup::Missing => {
                                let text_id = intern_text(compiler, bytes.into())?;
                                added.push(PrefixOutCol::ConstText(text_id));
                            }
                        }
                    }
                }
                PlanConstant::Number(_)
                | PlanConstant::List(_)
                | PlanConstant::Map(_)
                | PlanConstant::Absent => return None,
            }
        }
        Some(added)
    }
    fn compile_extend(
        &self,
        prev: &ChainState,
        args: &ExtendArguments,
        symbols: &ryo_symbols::intern::types::Dictionary,
        compiler: &mut PrefixCompiler,
    ) -> Option<ChainState> {
        if prev.mode != PrefixMaterializeMode::Direct {
            return None;
        }
        let added = self.compile_extend_values(args, symbols, compiler)?;
        let mut next = prev.clone();
        let mut output_cols = Vec::with_capacity(prev.output_cols.len() + added.len());
        output_cols.extend_from_slice(&prev.output_cols);
        output_cols.extend(added);
        next.output_cols = output_cols.into_boxed_slice();
        Some(next)
    }
    fn compile_union_extend(
        &self,
        branches: &[ChainState],
        args: &ExtendArguments,
        symbols: &ryo_symbols::intern::types::Dictionary,
        compiler: &mut PrefixCompiler,
    ) -> Option<Vec<ChainState>> {
        let added = self.compile_extend_values(args, symbols, compiler)?;
        let mut out = Vec::with_capacity(branches.len());
        for branch in branches {
            if branch.mode != PrefixMaterializeMode::Direct {
                return None;
            }
            let mut next = branch.clone();
            let mut output_cols = Vec::with_capacity(branch.output_cols.len() + added.len());
            output_cols.extend_from_slice(&branch.output_cols);
            output_cols.extend_from_slice(&added);
            next.output_cols = output_cols.into_boxed_slice();
            out.push(next);
        }
        Some(out)
    }
    fn compile_unary_step(
        &self,
        bound: &BoundNode,
        src_id: crate::steps::types::PlanNodeId,
        chains: &[Option<ChainState>],
        unions: &[Option<Vec<ChainState>>],
        symbols: &ryo_symbols::intern::types::Dictionary,
        compiler: &mut PrefixCompiler,
    ) -> Option<StepResult> {
        use crate::operator_catalog::types::OperatorCall;
        use crate::prepare::types::FaultRisk;
        let src_idx = plan_index(src_id).0;
        match &bound.call {
            OperatorCall::SourceMatches(_) => chains
                .get(src_idx)
                .and_then(Option::as_ref)
                .and_then(|prev| compile_source_matches(prev, bound, compiler))
                .map(|chain| StepResult::Single(Box::new(chain))),
            OperatorCall::Project(_) => {
                let BoundOperation::Columns(col_ordinals) =
                    &bound.binding.as_ref()?.as_ref().as_ref().data
                else {
                    return None;
                };
                if let Some(branches) = unions.get(src_idx).and_then(Option::as_ref) {
                    let mut projected = Vec::with_capacity(branches.len());
                    for branch in branches {
                        projected.push(compile_project(branch, col_ordinals)?);
                    }
                    return Some(StepResult::Union(projected));
                }
                chains
                    .get(src_idx)
                    .and_then(Option::as_ref)
                    .and_then(|prev| compile_project(prev, col_ordinals))
                    .map(|chain| StepResult::Single(Box::new(chain)))
            }
            OperatorCall::Extend(args) => {
                if let Some(branches) = unions.get(src_idx).and_then(Option::as_ref) {
                    return self
                        .compile_union_extend(branches, args, symbols, compiler)
                        .map(StepResult::Union);
                }
                chains
                    .get(src_idx)
                    .and_then(Option::as_ref)
                    .and_then(|prev| self.compile_extend(prev, args, symbols, compiler))
                    .map(|chain| StepResult::Single(Box::new(chain)))
            }
            OperatorCall::GroupCount(_) if bound.profile.subgraph_may_fault == FaultRisk::Clean => {
                chains
                    .get(src_idx)
                    .and_then(Option::as_ref)
                    .and_then(|prev| compile_group_count(prev, bound))
                    .map(|chain| StepResult::Single(Box::new(chain)))
            }
            OperatorCall::Antijoin(_)
            | OperatorCall::AsOf(_)
            | OperatorCall::Axis(_)
            | OperatorCall::Base(_)
            | OperatorCall::Capture(_)
            | OperatorCall::Closure(_)
            | OperatorCall::Cycles(_)
            | OperatorCall::Difference(_)
            | OperatorCall::FitsRendered(_)
            | OperatorCall::Follow(_)
            | OperatorCall::GroupCount(_)
            | OperatorCall::GroupDigest(_)
            | OperatorCall::GroupMax(_)
            | OperatorCall::GroupMin(_)
            | OperatorCall::GroupOrdinal(_)
            | OperatorCall::Intersection(_)
            | OperatorCall::Order(_)
            | OperatorCall::OrderedDfs(_)
            | OperatorCall::OrderedMatch(_)
            | OperatorCall::Prefixes(_)
            | OperatorCall::Rank(_)
            | OperatorCall::RenderSyntax(_)
            | OperatorCall::Replace(_)
            | OperatorCall::Rows(_)
            | OperatorCall::Select(_)
            | OperatorCall::SpanBetween(_)
            | OperatorCall::SpanBounds(_)
            | OperatorCall::SubtreeClass(_)
            | OperatorCall::Union(_)
            | OperatorCall::Words(_)
            | OperatorCall::Worklist(_) => None,
        }
    }
}

/// Report whether `expr` contains a [`PrefixAtom::SpanRegex`] predicate.
fn expr_has_span_regex(expr: &CompiledExpr) -> Presence {
    let found = match expr {
        CompiledExpr::True | CompiledExpr::False => false,
        CompiledExpr::Atom(atom) => matches!(atom, PrefixAtom::SpanRegex(_)),
        CompiledExpr::Not(inner) => expr_has_span_regex(inner) == Presence::Present,
        CompiledExpr::And(items) | CompiledExpr::Or(items) => items
            .iter()
            .any(|item| expr_has_span_regex(item) == Presence::Present),
    };
    if found {
        Presence::Present
    } else {
        Presence::Absent
    }
}

/// Compile one span-safe `SourceMatches` step on top of `prev`.
fn compile_source_matches(
    prev: &ChainState,
    bound: &BoundNode,
    compiler: &mut PrefixCompiler,
) -> Option<ChainState> {
    let crate::operator_catalog::types::OperatorCall::SourceMatches(args) = &bound.call else {
        return None;
    };
    if prev.mode != PrefixMaterializeMode::Direct {
        return None;
    }
    if !matches!(args.capture, OptionalColumn::Unwritten)
        || !matches!(args.capture_output, OptionalColumn::Unwritten)
        || !matches!(args.capture_text_output, OptionalColumn::Unwritten)
        || !matches!(args.capture_line_output, OptionalColumn::Unwritten)
        || !args.capture_texts.is_empty()
    {
        return None;
    }
    let step = bound.binding.as_ref()?;
    let BoundOperation::Pattern(Ok(regex)) = &step.as_ref().as_ref().data else {
        return None;
    };
    let source_shape = bound.source_shapes.first()?;
    let Ok(span_ord) =
        crate::operator_catalog::concepts::columns::service::ordinal(source_shape, &args.span)
    else {
        return None;
    };
    let Ok(span_idx) = usize::try_from(u32::from(span_ord)) else {
        return None;
    };
    let Some(PrefixOutCol::Tree(span_reg, PrefixPhysicalCol::Span)) =
        prev.output_cols.get(span_idx).copied()
    else {
        return None;
    };
    if prev.regs.iter().enumerate().any(|(reg_idx, reg)| {
        reg_idx != usize::from(span_reg.0) && expr_has_span_regex(&reg.expr) == Presence::Present
    }) {
        return None;
    }
    if let OptionalColumn::Written(base_line) = &args.base_line {
        if !matches!(args.line_output, OptionalColumn::Unwritten) {
            return None;
        }
        let Ok(_ord) =
            crate::operator_catalog::concepts::columns::service::ordinal(source_shape, base_line)
        else {
            return None;
        };
    }
    let pred_id = intern_predicate(
        compiler,
        PredKey::Regex(regex.as_str().into()),
        BytePredicate::Regex(regex.clone()),
    )?;
    let mut next = prev.clone();
    promote_rhs_to_upstream(&mut next);
    let reg = next.regs.get_mut(usize::from(span_reg.0))?;
    reg.expr = and_expr(
        reg.expr.clone(),
        CompiledExpr::Atom(PrefixAtom::SpanRegex(pred_id)),
        Presence::Absent,
    );
    next.mode = PrefixMaterializeMode::Fallback;
    Some(next)
}

/// Compile one `Project` step on top of `prev` (including existential `SourceMatches`).
fn compile_project(prev: &ChainState, col_ordinals: &[ColumnNumber]) -> Option<ChainState> {
    let mut output_cols = Vec::with_capacity(col_ordinals.len());
    for &ord in col_ordinals {
        let Ok(idx) = usize::try_from(u32::from(ord)) else {
            return None;
        };
        output_cols.push(*prev.output_cols.get(idx)?);
    }
    let mut next = prev.clone();
    next.output_cols = output_cols.into_boxed_slice();
    next.dedup = if prev.dedup == PrefixDedup::None
        && output_determines_all_regs(&next) == Presence::Present
    {
        PrefixDedup::None
    } else {
        PrefixDedup::Distinct
    };
    next.mode = PrefixMaterializeMode::Direct;
    Some(next)
}

use ryo_symbols::lookup::interface::LookupServicePort as _;
