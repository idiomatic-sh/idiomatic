//! Compile eligible single-node and multi-hop syntax prefix DAGs from `BoundGraph` into a flat program.

use super::schema::{
    ChainState, CompiledExpr, KindConstraint, MatcherKey, PrefixCompiler, RegState, StepResult,
};
use super::types::{
    BytePredicate, MatcherPlan, PrefixAtom, PrefixCondition, PrefixDedup, PrefixMatcher,
    PrefixMatcherId, PrefixMaterializeMode, PrefixNodeBinding, PrefixOutCol, PrefixPhysicalCol,
    PrefixReg, SyntaxPrefixProgram,
};
use crate::compare::types::LiteralWord;
use crate::kernels::concepts::recipe::types::BoundOperation;
use crate::operands::types::{CountMark, ProbeMark};
use crate::operator_catalog::collections::operators::select::types::{Multiplicity, Selection};
use crate::operator_catalog::types::OperatorCall;
use crate::prepare::concepts::demands::service::plan_index;
use crate::prepare::concepts::prefix_anchors::interface::PrefixDispatch;
use crate::prepare::concepts::prefix_expand::interface::PrefixExpansion;
use crate::prepare::concepts::prefix_expand::interface::UnionRegistration;
use crate::prepare::concepts::prefix_expand::service::{
    compile_antijoin_union, compile_union, compile_union_select_with,
};
use crate::prepare::concepts::prefix_fields::service::{field_always, field_is_always};
use crate::prepare::concepts::prefix_joins::{interface::PairCompilation, schema::PairSelectCtx};
use crate::prepare::concepts::prefix_patterns::service::{
    compile_multi_reg_select, edges_source_chain,
};
use crate::prepare::concepts::prefix_predicates::interface::KindBinding;
use crate::prepare::concepts::prefix_predicates::service::{
    and_expr, compile_scalar, condition_needs, extract_kinds,
};
use crate::prepare::concepts::prefix_probes::service::{compile_antijoin, compile_axis};
use crate::prepare::types::{
    BoundGraph, BoundNode, BoundSource, FaultRisk, Producer, StepScope, TreeForm,
};
use crate::steps::types::RelationInput;
use ryo_table::table::{
    schema::{ColumnNumber, Shape},
    types::CellWord,
};
use ryo_tree::tree_read::types::Presence;
use ryo_symbols::lookup::{interface::LookupServicePort as _, types::TextLookup};

/// Whether `chain` is a pure Wave C3b single-register `Elements` chain with no multi-hop structure.
fn is_pure_single_node(chain: &ChainState) -> Presence {
    let pure = chain.regs.len() == 1
        && chain.elements_rel.is_some()
        && chain.edges_rel.is_none()
        && chain.links.is_empty()
        && chain.guards.is_empty()
        && chain.checks.is_empty()
        && chain.child_counts.is_empty()
        && chain.upstream_text_kinds.is_empty()
        && chain.upstream_text_fields.is_empty()
        && chain.rhs_text_kinds.is_empty()
        && chain.rhs_text_fields.is_empty()
        && chain.upstream_all_spans == Presence::Absent
        && chain.rhs_all_spans == Presence::Absent
        && chain.regs.first().is_some_and(|reg| {
            field_is_always(&reg.field) == Presence::Present
                && reg.must_have_parent == Presence::Absent
        })
        && chain.output_cols.iter().all(|col| {
            !matches!(
                col,
                PrefixOutCol::Tree(_, PrefixPhysicalCol::Ordinal | PrefixPhysicalCol::Field)
                    | PrefixOutCol::ChildCount(..)
            )
        });
    if pure {
        Presence::Present
    } else {
        Presence::Absent
    }
}

/// Map a physical column ordinal (`0..=4`) of `TreeForm::Elements` to [`PrefixPhysicalCol`].
fn physical_col(ordinal: ColumnNumber) -> Option<PrefixPhysicalCol> {
    match u32::from(ordinal) {
        0 => Some(PrefixPhysicalCol::Id),
        1 => Some(PrefixPhysicalCol::Kind),
        2 => Some(PrefixPhysicalCol::Text),
        3 => Some(PrefixPhysicalCol::File),
        4 => Some(PrefixPhysicalCol::Span),
        _ => None,
    }
}

/// Build the initial [`ChainState`] for a direct `BoundSource::Tree { form: Elements, .. }`.
pub(crate) fn tree_source_chain(
    relation: RelationInput,
    columns: &[ColumnNumber],
    shape: &Shape,
) -> Option<ChainState> {
    let width = shape.as_ref().len();
    let mut output_cols = Vec::with_capacity(width);
    let mut reads_base_text = Presence::Absent;
    if columns.is_empty() {
        for idx in 0..width {
            let Ok(raw_idx) = u32::try_from(idx) else {
                return None;
            };
            let col = physical_col(ColumnNumber::from(raw_idx))?;
            if col == PrefixPhysicalCol::Text {
                reads_base_text = Presence::Present;
            }
            output_cols.push(PrefixOutCol::Tree(PrefixReg(0), col));
        }
    } else {
        if columns.len() != width {
            return None;
        }
        for &ord in columns {
            let col = physical_col(ord)?;
            if col == PrefixPhysicalCol::Text {
                reads_base_text = Presence::Present;
            }
            output_cols.push(PrefixOutCol::Tree(PrefixReg(0), col));
        }
    }
    Some(ChainState {
        elements_rel: Some(relation),
        edges_rel: None,
        regs: vec![RegState {
            expr: CompiledExpr::True,
            field: field_always(),
            must_have_parent: Presence::Absent,
            reads_base_text,
            unfiltered_text_source: reads_base_text,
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
        dedup: PrefixDedup::None,
        mode: PrefixMaterializeMode::Direct,
    })
}

/// Compile one single-source `Select` step on top of a pure single-node `Elements` chain.
fn compile_single_node_select(
    prev: &ChainState,
    selection: &Selection,
    symbols: &ryo_symbols::intern::types::Dictionary,
    compiler: &mut PrefixCompiler,
) -> Option<ChainState> {
    use crate::compare::types::Scalar;
    if selection.admission.is_some() {
        return None;
    }
    let trivial_true = matches!(
        selection.condition,
        Scalar::Value(ryo_table::table::types::CellKind::Flag, word) if u64::from(word) == 1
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
            Scalar::Value(kind, word) => output_cols.push(PrefixOutCol::Const(*kind, *word)),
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
    let step_expr = compile_scalar(
        &selection.condition,
        &prev.output_cols,
        symbols,
        compiler,
        reg.reads_base_text,
    )?;
    let expr = and_expr(reg.expr.clone(), step_expr, Presence::Absent);
    if reg.reads_base_text == Presence::Present {
        let prev_kinds = extract_kinds(&reg.expr, Presence::Present);
        if matches!(prev_kinds, KindConstraint::Only(_))
            && extract_kinds(&expr, Presence::Present) != prev_kinds
        {
            return None;
        }
    }
    let has_finite_kinds = matches!(
        extract_kinds(&expr, reg.reads_base_text),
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
            field: field_always(),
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
}

/// Resolve the input chain for a single-source `Select` step and compile it.
fn compile_select_bound(
    bound: &BoundNode,
    selection: &Selection,
    chains: &[Option<ChainState>],
    symbols: &ryo_symbols::intern::types::Dictionary,
    compiler: &mut PrefixCompiler,
) -> Option<ChainState> {
    match (bound.producers.first(), bound.sources.first()) {
        (
            Some(Producer::Relation(rel)),
            Some(BoundSource::Tree {
                form: TreeForm::Elements,
                columns,
                ..
            }),
        ) => {
            let base = bound
                .source_shapes
                .first()
                .and_then(|shape| tree_source_chain(*rel, columns, shape))?;
            compile_single_node_select(&base, selection, symbols, compiler)
        }
        (
            Some(Producer::Relation(rel)),
            Some(BoundSource::Tree {
                form: TreeForm::Edges,
                columns,
                ..
            }),
        ) => {
            let base = bound
                .source_shapes
                .first()
                .and_then(|shape| edges_source_chain(*rel, columns, shape))?;
            compile_multi_reg_select(&base, selection, symbols, compiler)
        }
        (Some(Producer::Node(src_id)), _) => {
            let prev = chains.get(plan_index(*src_id).0).and_then(Option::as_ref)?;
            if is_pure_single_node(prev) == Presence::Present
                && let Some(single) = compile_single_node_select(prev, selection, symbols, compiler)
            {
                return Some(single);
            }
            compile_multi_reg_select(prev, selection, symbols, compiler)
        }
        _ => None,
    }
}

/// Compile a direct `OperatorCall::Base(_)` node over `TreeForm::Elements` or `TreeForm::Edges`.
fn compile_base_step(bound: &BoundNode) -> Option<ChainState> {
    let [Producer::Relation(rel)] = bound.producers.as_slice() else {
        return None;
    };
    match bound.sources.as_slice() {
        [
            BoundSource::Tree {
                form: TreeForm::Elements,
                columns,
                ..
            },
        ] => tree_source_chain(*rel, columns, &bound.shape),
        [
            BoundSource::Tree {
                form: TreeForm::Edges,
                columns,
                ..
            },
        ] => edges_source_chain(*rel, columns, &bound.shape),
        _ => None,
    }
}

/// Compile a single-source `Select` on an existing [`ChainState`].
fn compile_select_chain(
    prev: &ChainState,
    selection: &Selection,
    symbols: &ryo_symbols::intern::types::Dictionary,
    compiler: &mut PrefixCompiler,
) -> Option<ChainState> {
    if is_pure_single_node(prev) == Presence::Present
        && let Some(single) = compile_single_node_select(prev, selection, symbols, compiler)
    {
        return Some(single);
    }
    compile_multi_reg_select(prev, selection, symbols, compiler)
}

/// Box a single-chain step result.
fn single_step(chain: ChainState) -> StepResult {
    StepResult::Single(Box::new(chain))
}

/// Compile a `Select` bound node (single-source, union-backed, or two-source pair).
fn compile_select_step(
    owner: &impl PairCompilation,
    context: &PairSelectCtx<'_>,
    unions: &[Option<Vec<ChainState>>],
    symbols: &ryo_symbols::intern::types::Dictionary,
    compiler: &mut PrefixCompiler,
) -> Option<StepResult> {
    let bound = context.bound;
    let args = context.args;
    let selection = context.selection;
    let chains = context.chains;
    if bound.profile.subgraph_may_fault != FaultRisk::Clean {
        let trivial_distinct = selection.multiplicity == Multiplicity::Distinct
            && selection.admission.is_none()
            && matches!(
                selection.condition,
                crate::compare::types::Scalar::Value(ryo_table::table::types::CellKind::Flag, word)
                    if u64::from(word) == 1
            );
        if !(trivial_distinct
            && args.sources.len() == 1
            && matches!(args.probe, ProbeMark::Unmarked | ProbeMark::Filtered(_))
            && matches!(bound.producers.as_slice(), [Producer::Node(_)]))
        {
            return None;
        }
    }
    if args.sources.len() == 1
        && bound.producers.len() == 1
        && matches!(args.probe, ProbeMark::Unmarked | ProbeMark::Filtered(_))
    {
        if let [Producer::Node(src_id)] = bound.producers.as_slice()
            && let Some(branches) = unions.get(plan_index(*src_id).0).and_then(Option::as_ref)
        {
            return compile_union_select_with(
                branches,
                selection,
                symbols,
                compiler,
                compile_select_chain,
            )
            .map(StepResult::Union);
        }
        compile_select_bound(bound, selection, chains, symbols, compiler).map(single_step)
    } else if args.sources.len() == 2 && bound.producers.len() == 2 {
        owner
            .compile_select_pair(context, symbols, compiler)
            .map(single_step)
    } else {
        None
    }
}

/// Attempt to advance a prefix [`ChainState`] or fused `Union` across `bound`.
fn compile_bound_step(
    owner: &(impl PairCompilation + PrefixExpansion),
    graph: &BoundGraph,
    bound: &BoundNode,
    chains: &[Option<ChainState>],
    unions: &[Option<Vec<ChainState>>],
    symbols: &ryo_symbols::intern::types::Dictionary,
    compiler: &mut PrefixCompiler,
) -> Option<StepResult> {
    if bound.lifetime != StepScope::PerFile || bound.fault.is_some() {
        return None;
    }
    let clean = bound.profile.subgraph_may_fault == FaultRisk::Clean;
    match &bound.call {
        OperatorCall::Base(_) if clean => compile_base_step(bound).map(single_step),
        OperatorCall::Select(args) if args.count == CountMark::Unmarked => {
            let BoundOperation::Select(selection) = &bound.binding.as_ref()?.as_ref().as_ref().data
            else {
                return None;
            };
            compile_select_step(
                owner,
                &PairSelectCtx {
                    graph,
                    bound,
                    selection,
                    args,
                    chains,
                    tree_source_fn: tree_source_chain,
                },
                unions,
                symbols,
                compiler,
            )
        }
        OperatorCall::Antijoin(args) if clean && bound.producers.len() == 2 => {
            if let Some(Producer::Node(rhs_id)) = bound.producers.get(1)
                && let Some(branches) = unions.get(plan_index(*rhs_id).0).and_then(Option::as_ref)
            {
                return compile_antijoin_union(
                    graph,
                    bound,
                    args,
                    chains,
                    branches,
                    tree_source_chain,
                )
                .map(single_step);
            }
            compile_antijoin(graph, bound, args, chains, tree_source_chain).map(single_step)
        }
        OperatorCall::Axis(args) if clean && bound.producers.len() == 3 => {
            compile_axis(graph, bound, args, chains, tree_source_chain).map(single_step)
        }
        OperatorCall::SourceMatches(_)
        | OperatorCall::Project(_)
        | OperatorCall::Extend(_)
        | OperatorCall::GroupCount(_)
            if let [Producer::Node(src_id)] = bound.producers.as_slice() =>
        {
            owner.compile_unary_step(bound, *src_id, chains, unions, symbols, compiler)
        }
        OperatorCall::Union(_) if clean => {
            compile_union(bound, chains, unions).map(StepResult::Union)
        }
        OperatorCall::Base(_)
        | OperatorCall::Select(_)
        | OperatorCall::SourceMatches(_)
        | OperatorCall::Project(_)
        | OperatorCall::Antijoin(_)
        | OperatorCall::AsOf(_)
        | OperatorCall::Axis(_)
        | OperatorCall::Capture(_)
        | OperatorCall::Closure(_)
        | OperatorCall::Cycles(_)
        | OperatorCall::Difference(_)
        | OperatorCall::Extend(_)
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
        | OperatorCall::SpanBetween(_)
        | OperatorCall::SpanBounds(_)
        | OperatorCall::SubtreeClass(_)
        | OperatorCall::Union(_)
        | OperatorCall::Words(_)
        | OperatorCall::Worklist(_) => None,
    }
}

/// Whether `condition` contains a positive selective byte/span predicate worth seeding eagerly
/// as a shared `SingleNode` matcher (skipping negated `!=` / `not in` filters that match ~99%).
fn is_selective_seed_condition(
    condition: &PrefixCondition,
    predicates: &[BytePredicate],
) -> Presence {
    let selective = match condition {
        PrefixCondition::Always | PrefixCondition::Tree(_) => false,
        PrefixCondition::All(atoms) => atoms.iter().any(|atom| match *atom {
            PrefixAtom::SpanRegex(_) => true,
            PrefixAtom::Text(pid) => predicates
                .get(usize::try_from(pid.0).unwrap_or(usize::MAX))
                .is_some_and(|pred| {
                    matches!(
                        pred,
                        BytePredicate::Eq(_)
                            | BytePredicate::InSet(_)
                            | BytePredicate::StartsWith(_)
                            | BytePredicate::EndsWith(_)
                            | BytePredicate::Regex(_)
                            | BytePredicate::Glob(_)
                    )
                }),
            PrefixAtom::NotText(_)
            | PrefixAtom::KindEq(_)
            | PrefixAtom::KindNe(_)
            | PrefixAtom::KindIn(_)
            | PrefixAtom::KindNotIn(_) => false,
        }),
    };
    if selective {
        Presence::Present
    } else {
        Presence::Absent
    }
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

/// Intern a deduplicated [`PrefixMatcher`] for `chain` when it carries a finite kind anchor.
fn register_chain_matcher(
    owner: &(impl KindBinding + PrefixDispatch),
    chain: &ChainState,
    compiler: &mut PrefixCompiler,
) -> Option<PrefixNodeBinding> {
    if is_pure_single_node(chain) == Presence::Present {
        let relation = chain.elements_rel?;
        let reg = chain.regs.first()?;
        let KindConstraint::Only(required) = extract_kinds(&reg.expr, reg.reads_base_text) else {
            return None;
        };
        let condition = owner.bind_kinds(&reg.expr, &required)?;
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
    let mut built = owner.build_tree_pattern(chain)?;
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

/// Compile all eligible per-file single-node, multi-hop, and union syntax prefix DAGs in `graph`.
fn build_program(
    owner: &(
         impl PrefixDispatch
         + UnionRegistration
         + KindBinding
         + PairCompilation
         + crate::compare::concepts::binding::interface::LiteralBinding
     ),
    graph: &BoundGraph,
    kind_words: &[CellWord],
    symbols: &ryo_symbols::intern::types::Dictionary,
) -> SyntaxPrefixProgram {
    let has_tree_elements = graph.nodes.iter().any(|bound| {
        bound.sources.iter().any(|src| {
            matches!(
                src,
                BoundSource::Tree {
                    form: TreeForm::Elements,
                    ..
                }
            )
        })
    });
    if !has_tree_elements {
        return SyntaxPrefixProgram::default();
    }
    let count = graph.nodes.len();
    let mut chains: Vec<Option<ChainState>> = vec![None; count];
    let mut unions: Vec<Option<Vec<ChainState>>> = vec![None; count];
    let mut node_to_binding: Vec<Option<PrefixNodeBinding>> = vec![None; count];
    let mut node_to_matcher: Vec<Option<PrefixMatcherId>> = vec![None; count];

    let empty_word = match owner.literals().find(symbols, [].as_slice().into()) {
        TextLookup::Found(id) => Some(LiteralWord(u64::from(u32::from(id)))),
        TextLookup::Missing => None,
    };
    let mut compiler = PrefixCompiler {
        empty_word,
        ..PrefixCompiler::default()
    };

    for (idx, bound) in graph.nodes.iter().enumerate() {
        let Some(step) = compile_bound_step(
            owner,
            graph,
            bound,
            &chains,
            &unions,
            symbols,
            &mut compiler,
        ) else {
            continue;
        };
        match step {
            StepResult::Single(boxed) => {
                let chain = *boxed;
                if let Some(binding) = register_chain_matcher(owner, &chain, &mut compiler) {
                    if let (Some(ms), Some(bs), Some(cs)) = (
                        node_to_matcher.get_mut(idx),
                        node_to_binding.get_mut(idx),
                        chains.get_mut(idx),
                    ) {
                        *ms = Some(binding.matcher);
                        *bs = Some(binding);
                        *cs = Some(chain);
                    }
                } else if (matches!(bound.call, OperatorCall::Base(_))
                    || chain.edges_rel.is_some()
                    || chain
                        .regs
                        .iter()
                        .all(|reg| reg.reads_base_text == Presence::Absent))
                    && let Some(cs) = chains.get_mut(idx)
                {
                    *cs = Some(chain);
                } else {
                    // Unanchored non-edge text-reading chain stops here.
                }
            }
            StepResult::Union(branches) => {
                if let Some(binding) =
                    owner.register_union_matcher(&branches, &mut compiler, |chain, state| {
                        register_chain_matcher(owner, chain, state)
                    })
                    && let (Some(ms), Some(bs), Some(us)) = (
                        node_to_matcher.get_mut(idx),
                        node_to_binding.get_mut(idx),
                        unions.get_mut(idx),
                    )
                {
                    *ms = Some(binding.matcher);
                    *bs = Some(binding);
                    *us = Some(branches);
                }
            }
        }
    }

    if compiler.matchers.is_empty() {
        return SyntaxPrefixProgram::default();
    }
    owner.finalize_program(
        graph,
        kind_words,
        compiler,
        node_to_binding,
        node_to_matcher,
    )
}

impl<
    Owner: crate::operator_catalog::concepts::observation::interface::OperationInstruments
        + crate::compare::concepts::binding::interface::LiteralBinding,
> super::interface::PrefixCompilation for Owner
{
    fn compile_program(
        &self,
        graph: &BoundGraph,
        kind_words: &[CellWord],
        symbols: &ryo_symbols::intern::types::Dictionary,
    ) -> SyntaxPrefixProgram {
        use instrumentation::Instruments as _;
        let kit = self.operation_observer();
        let point = concat!(module_path!(), stringify!(::compile_program)).into();
        let start = kit.enter(point);
        let program = build_program(self, graph, kind_words, symbols);
        kit.leave(
            start,
            &[
                instrumentation::MeasurementCount {
                    name: crate::prepare::constants::ROWS_IN.into(),
                    value: u64::try_from(graph.nodes.len()).unwrap_or(u64::MAX).into(),
                },
                instrumentation::MeasurementCount {
                    name: crate::prepare::constants::ROWS_OUT.into(),
                    value: u64::try_from(program.matchers.len())
                        .unwrap_or(u64::MAX)
                        .into(),
                },
            ],
        );
        program
    }
}

use ryo_symbols::lookup::{interface::LookupServicePort as _, types::TextLookup};
