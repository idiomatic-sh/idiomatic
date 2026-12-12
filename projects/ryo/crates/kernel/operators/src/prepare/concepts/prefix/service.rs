//! Compile eligible single-node and multi-hop syntax prefix DAGs from `BoundGraph` into a flat program.

use super::schema::{
    ChainState, CompiledExpr, KindConstraint, MatcherKey, PredKey, PrefixCompiler, RegState,
};
use super::types::{
    BytePredicate, MatcherPlan, PrefixAtom, PrefixCondition, PrefixDedup, PrefixMatcher,
    PrefixMatcherId, PrefixMaterializeMode, PrefixNodeBinding, PrefixOutCol, PrefixPhysicalCol,
    PrefixReg, SyntaxPrefixProgram,
};
use crate::compare::types::LiteralWord;
use crate::kernels::concepts::recipe::types::BoundOperation;
use crate::operator_catalog::collections::operators::select::types::{Multiplicity, Selection};
use crate::operator_catalog::collections::operators::source_matches::item::SourceMatchesArguments;
use crate::operator_catalog::concepts::arguments::types::{CountMark, OptionalColumn, ProbeMark};
use crate::operator_catalog::types::OperatorCall;
use crate::prepare::concepts::demands::service::plan_index;
use crate::prepare::concepts::prefix_anchors::service::{
    build_kind_dispatch, build_pattern_dispatch, build_tree_pattern, compute_fingerprint,
};
use crate::prepare::concepts::prefix_fields::service::{field_always, field_is_always};
use crate::prepare::concepts::prefix_joins::service::compile_select_pair;
use crate::prepare::concepts::prefix_patterns::service::{
    compile_multi_reg_select, edges_source_chain, output_determines_all_regs,
};
use crate::prepare::concepts::prefix_predicates::service::{
    and_expr, compile_scalar, condition_needs, extract_kinds, intern_predicate, simplify_for_kinds,
};
use crate::prepare::concepts::prefix_probes::service::{compile_antijoin, compile_axis};
use crate::prepare::types::{
    BoundGraph, BoundNode, BoundSource, FaultRisk, Producer, RelationInput, StepScope, TreeForm,
};
use ryo_symbols::Lookup;
use ryo_table::{CellWord, ColumnNumber, Shape};
use ryo_tree::Presence;

/// Whether `chain` is a pure Wave C3b single-register `Elements` chain with no multi-hop structure.
fn is_pure_single_node(chain: &ChainState) -> Presence {
    let pure = chain.regs.len() == 1
        && chain.elements_rel.is_some()
        && chain.edges_rel.is_none()
        && chain.links.is_empty()
        && chain.guards.is_empty()
        && chain.checks.is_empty()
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
    let width = ryo_table::table::service::columns(shape).len();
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
    symbols: &impl Lookup,
    compiler: &mut PrefixCompiler,
) -> Option<ChainState> {
    use crate::compare::types::Scalar;
    if selection.admission.is_some() || prev.mode != PrefixMaterializeMode::Direct {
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

/// Compile one span-safe `SourceMatches` step on top of `prev`.
fn compile_source_matches(
    prev: &ChainState,
    bound: &BoundNode,
    args: &SourceMatchesArguments,
    compiler: &mut PrefixCompiler,
) -> Option<ChainState> {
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
    if let OptionalColumn::Written(base_line) = &args.base_line {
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
    crate::prepare::concepts::prefix_fields::service::promote_rhs_to_upstream(&mut next);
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

/// Resolve the input chain for a single-source `Select` step and compile it.
fn compile_select_bound(
    bound: &BoundNode,
    selection: &Selection,
    chains: &[Option<ChainState>],
    symbols: &impl Lookup,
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

/// Attempt to advance a prefix [`ChainState`] across `bound`.
fn compile_bound_step(
    graph: &BoundGraph,
    bound: &BoundNode,
    chains: &[Option<ChainState>],
    symbols: &impl Lookup,
    compiler: &mut PrefixCompiler,
) -> Option<ChainState> {
    if bound.lifetime != StepScope::PerFile || bound.fault.is_some() {
        return None;
    }
    let clean = bound.profile.subgraph_may_fault == FaultRisk::Clean;
    match &bound.call {
        OperatorCall::Base(_) if clean => compile_base_step(bound),
        OperatorCall::Select(args) if clean && args.count == CountMark::Unmarked => {
            let BoundOperation::Select(selection) = &bound.binding.as_ref()?.as_ref().as_ref().data
            else {
                return None;
            };
            if args.sources.len() == 1
                && bound.producers.len() == 1
                && matches!(args.probe, ProbeMark::Unmarked | ProbeMark::Filtered(_))
            {
                compile_select_bound(bound, selection, chains, symbols, compiler)
            } else if args.sources.len() == 2 && bound.producers.len() == 2 {
                compile_select_pair(
                    &crate::prepare::concepts::prefix_joins::service::PairSelectCtx {
                        graph,
                        bound,
                        selection,
                        args,
                        chains,
                        tree_source_fn: tree_source_chain,
                    },
                    symbols,
                    compiler,
                )
            } else {
                None
            }
        }
        OperatorCall::Antijoin(args) if clean && bound.producers.len() == 2 => {
            compile_antijoin(graph, bound, args, chains, tree_source_chain)
        }
        OperatorCall::Axis(args) if clean && bound.producers.len() == 3 => {
            compile_axis(graph, bound, args, chains, tree_source_chain)
        }
        OperatorCall::SourceMatches(args)
            if let [Producer::Node(src_id)] = bound.producers.as_slice() =>
        {
            chains
                .get(plan_index(*src_id).0)
                .and_then(Option::as_ref)
                .and_then(|prev| compile_source_matches(prev, bound, args, compiler))
        }
        OperatorCall::Project(_)
            if let [Producer::Node(src_id)] = bound.producers.as_slice()
                && let Some(step) = &bound.binding
                && let BoundOperation::Columns(col_ordinals) = &step.as_ref().as_ref().data =>
        {
            chains
                .get(plan_index(*src_id).0)
                .and_then(Option::as_ref)
                .and_then(|prev| compile_project(prev, col_ordinals))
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
    chain: &ChainState,
    compiler: &mut PrefixCompiler,
) -> Option<PrefixNodeBinding> {
    if is_pure_single_node(chain) == Presence::Present {
        let relation = chain.elements_rel?;
        let reg = chain.regs.first()?;
        let KindConstraint::Only(required) = extract_kinds(&reg.expr, reg.reads_base_text) else {
            return None;
        };
        if required.is_empty() {
            return None;
        }
        let condition = simplify_for_kinds(reg.expr.clone(), &required)?;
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
    let mut built = build_tree_pattern(chain)?;
    for node in &mut built.pattern.nodes {
        if !node.required_kinds.is_empty() && !matches!(node.condition, PrefixCondition::Always) {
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

/// Compile all eligible per-file single-node and multi-hop syntax prefix DAGs in `graph`.
pub(crate) fn compile_program(
    graph: &BoundGraph,
    kind_words: &[CellWord],
    symbols: &impl Lookup,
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
    let mut node_to_binding: Vec<Option<PrefixNodeBinding>> = vec![None; count];
    let mut node_to_matcher: Vec<Option<PrefixMatcherId>> = vec![None; count];
    let mut compiler = PrefixCompiler::default();

    for (idx, bound) in graph.nodes.iter().enumerate() {
        let Some(chain) = compile_bound_step(graph, bound, &chains, symbols, &mut compiler) else {
            continue;
        };
        let is_base = matches!(bound.call, OperatorCall::Base(_));
        if let Some(binding) = register_chain_matcher(&chain, &mut compiler) {
            if let Some(slot) = node_to_matcher.get_mut(idx) {
                *slot = Some(binding.matcher);
            }
            if let Some(slot) = node_to_binding.get_mut(idx) {
                *slot = Some(binding);
            }
            if let Some(slot) = chains.get_mut(idx) {
                *slot = Some(chain);
            }
        } else if (is_base
            || chain.edges_rel.is_some()
            || chain
                .regs
                .iter()
                .all(|reg| reg.reads_base_text == Presence::Absent))
            && let Some(slot) = chains.get_mut(idx)
        {
            *slot = Some(chain);
        } else {
            // Unanchored non-edge text-reading chain stops here.
        }
    }

    if compiler.matchers.is_empty() {
        return SyntaxPrefixProgram::default();
    }

    let mut kind_offsets = Vec::new();
    let mut kind_entries = Vec::new();
    let (kind_words_snapshot, pattern_dispatch): (
        Box<[LiteralWord]>,
        super::types::PatternKindDispatch,
    ) = if !kind_words.is_empty() && !compiler.matchers.is_empty() {
        build_kind_dispatch(
            &compiler.matchers,
            kind_words,
            &mut kind_offsets,
            &mut kind_entries,
        );
        let pat_disp = build_pattern_dispatch(&compiler.matchers, kind_words);
        (
            kind_words
                .iter()
                .map(|word| LiteralWord(u64::from(*word)))
                .collect(),
            pat_disp,
        )
    } else {
        (Box::new([]), super::types::PatternKindDispatch::default())
    };
    let fingerprint = compute_fingerprint(
        graph,
        &compiler.pred_index,
        &compiler.matchers,
        &node_to_matcher,
    );
    SyntaxPrefixProgram {
        fingerprint,
        kind_words_snapshot,
        kind_offsets: kind_offsets.into_boxed_slice(),
        kind_entries: kind_entries.into_boxed_slice(),
        pattern_dispatch,
        predicates: compiler.predicates.into_boxed_slice(),
        matchers: compiler.matchers.into_boxed_slice(),
        node_to_binding: node_to_binding.into_boxed_slice(),
        node_to_matcher: node_to_matcher.into_boxed_slice(),
    }
}
