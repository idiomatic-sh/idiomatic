//! Compile eligible single-node and multi-hop syntax prefix DAGs from `BoundGraph` into a flat program.
use super::interface::PrefixCompilationServicePort;
use crate::compare::types::Scalar;
use crate::kernels::concepts::recipe::types::BoundOperation;
use crate::operands::types::{CountMark, ProbeMark};
use crate::operator_catalog::collections::operators::select::types::{Multiplicity, Selection};
use crate::operator_catalog::types::OperatorCall;
use crate::prepare::concepts::demands::service as demands;
use crate::prepare::concepts::prefix::constants::MAX_UNION_BRANCHES;
use crate::prepare::concepts::prefix::schema::{
    ChainState, KindConstraint, PrefixCompiler, RegState, StepResult,
};
use crate::prepare::concepts::prefix::schema::{Chains, NodeBindings, Unions};
use crate::prepare::concepts::prefix::types::FieldCondition;
use crate::prepare::concepts::prefix::types::Lowering;
use crate::prepare::concepts::prefix::types::{
    PrefixDedup, PrefixMatcherId, PrefixMaterializeMode, PrefixNodeBinding, PrefixOutCol,
    PrefixPhysicalCol, PrefixReg, SyntaxPrefixProgram,
};
use crate::prepare::concepts::prefix_anchors::interface::PrefixAnchorsServicePort;
use crate::prepare::concepts::prefix_expand::interface::PrefixExpandServicePort;
use crate::prepare::concepts::prefix_fields::service as prefix_fields;
use crate::prepare::concepts::prefix_joins::interface::PrefixJoinsServicePort;
use crate::prepare::concepts::prefix_joins::schema::PairSelectCtx;
use crate::prepare::concepts::prefix_patterns::interface::PrefixPatternsServicePort;
use crate::prepare::concepts::prefix_patterns::schema::PatternSelection;
use crate::prepare::concepts::prefix_patterns::service as prefix_patterns;
use crate::prepare::concepts::prefix_predicates::service as prefix_predicates;
use crate::prepare::concepts::prefix_probes::interface::PrefixProbesServicePort;
use crate::prepare::concepts::prefix_semijoins::interface::PrefixSemijoinsServicePort;
use crate::prepare::types::{
    BoundGraph, BoundNode, BoundSource, FaultRisk, Producer, StepScope, TreeForm,
};
use instrumentation::{Instruments, MeasurementCount};
use ryo_symbols::intern::types::Dictionary;
use ryo_table::table::schema::ColumnNumber;
use ryo_table::table::types::CellWord;
use ryo_tree::tree_read::types::Presence;

/// Compile one single-source `Select` step on top of a pure single-node `Elements` chain.
fn compile_single_node_select(
    prev: &ChainState,
    selection: &Selection,
    symbols: &Dictionary,
    compiler: &mut PrefixCompiler,
) -> Option<ChainState> {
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
    let step_expr = prefix_predicates::compile_scalar(
        &selection.condition,
        &prev.output_cols,
        symbols,
        compiler,
        reg.reads_base_text,
    )?;
    let expr = prefix_predicates::and_expr(reg.expr.clone(), step_expr, Presence::Absent);
    if reg.reads_base_text == Presence::Present {
        let prev_kinds = prefix_predicates::extract_kinds(&reg.expr, Presence::Present);
        if matches!(prev_kinds, KindConstraint::Only(_))
            && prefix_predicates::extract_kinds(&expr, Presence::Present) != prev_kinds
        {
            return None;
        }
    }
    let has_finite_kinds = matches!(
        prefix_predicates::extract_kinds(&expr, reg.reads_base_text),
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
        ] => prefix_fields::tree_source_chain(*rel, columns, &bound.shape),
        [
            BoundSource::Tree {
                form: TreeForm::Edges,
                columns,
                ..
            },
        ] => prefix_patterns::edges_source_chain(*rel, columns, &bound.shape),
        _ => None,
    }
}

/// Box a single-chain step result.
fn single_step(chain: ChainState) -> StepResult {
    StepResult::Single(Box::new(chain))
}

/// Align output columns to the union's physical order. Unless the projected columns
/// determine every register, deduplicate even a single branch to preserve set semantics.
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
        && prefix_patterns::output_determines_all_regs(&next) == Presence::Present
    {
        PrefixDedup::None
    } else {
        PrefixDedup::Distinct
    };
    Some(next)
}

/// Compile an N-ary `Union` whose inputs are all fused `Direct` single chains or fused unions.
fn compile_union(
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
        let src_idx = demands::plan_index(*src_id).0;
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

/// Compile syntax prefixes for one bound program.
pub(super) struct PrefixCompilationService<I, P, A, B, S, J, E> {
    /// Recorder selected for this preparation.
    instruments: I,
    /// Resolve input chains and apply scalar conjuncts.
    patterns: P,
    /// Plan traversal anchors and finalize dispatch tables.
    anchors: A,
    /// Compile existential checks and axis constraints.
    probes: B,
    /// Attach a probed chain to its retained input.
    semijoins: S,
    /// Merge paired selections into a single chain.
    joins: J,
    /// Compile unary steps and register matchers.
    expand: E,
}

impl<
    I: Instruments,
    P: PrefixPatternsServicePort,
    A: PrefixAnchorsServicePort,
    B: PrefixProbesServicePort,
    S: PrefixSemijoinsServicePort,
    J: PrefixJoinsServicePort,
    E: PrefixExpandServicePort,
> PrefixCompilationService<I, P, A, B, S, J, E>
{
    /// Bind the worker dependencies for one compilation.
    pub(super) const fn new(
        instruments: I,
        patterns: P,
        anchors: A,
        probes: B,
        semijoins: S,
        joins: J,
        expand: E,
    ) -> Self {
        Self {
            instruments,
            patterns,
            anchors,
            probes,
            semijoins,
            joins,
            expand,
        }
    }
    /// Resolve the input chain for a single-source `Select` step and compile it.
    fn compile_select_bound(
        &self,
        bound: &BoundNode,
        selection: &Selection,
        chains: &[Option<ChainState>],
        symbols: &Dictionary,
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
                    .and_then(|shape| prefix_fields::tree_source_chain(*rel, columns, shape))?;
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
                    .and_then(|shape| prefix_patterns::edges_source_chain(*rel, columns, shape))?;
                Option::from(self.patterns.compile_multi_reg_select(
                    &base,
                    PatternSelection(selection),
                    symbols,
                    compiler,
                ))
            }
            (Some(Producer::Node(src_id)), _) => {
                let prev = chains
                    .get(demands::plan_index(*src_id).0)
                    .and_then(Option::as_ref)?;
                self.compile_select_chain(prev, selection, symbols, compiler)
            }
            _ => None,
        }
    }

    /// Compile a single-source `Select` on an existing [`ChainState`].
    fn compile_select_chain(
        &self,
        prev: &ChainState,
        selection: &Selection,
        symbols: &Dictionary,
        compiler: &mut PrefixCompiler,
    ) -> Option<ChainState> {
        if prefix_fields::is_pure_single_node(prev) == Presence::Present
            && let Some(single) = compile_single_node_select(prev, selection, symbols, compiler)
        {
            return Some(single);
        }
        Option::from(self.patterns.compile_multi_reg_select(
            prev,
            PatternSelection(selection),
            symbols,
            compiler,
        ))
    }

    /// Attempt to advance a prefix [`ChainState`] or fused `Union` across `bound`.
    fn compile_bound_step(
        &self,
        graph: &BoundGraph,
        bound: &BoundNode,
        chains: &[Option<ChainState>],
        unions: &[Option<Vec<ChainState>>],
        symbols: &Dictionary,
        compiler: &mut PrefixCompiler,
    ) -> Option<StepResult> {
        if bound.lifetime != StepScope::PerFile || bound.fault.is_some() {
            return None;
        }
        let clean = bound.profile.subgraph_may_fault == FaultRisk::Clean;
        match &bound.call {
            OperatorCall::Base(_) if clean => compile_base_step(bound).map(single_step),
            OperatorCall::Select(args) if args.count == CountMark::Unmarked => {
                let BoundOperation::Select(selection) =
                    &bound.binding.as_ref()?.as_ref().as_ref().data
                else {
                    return None;
                };
                let context = PairSelectCtx {
                    graph,
                    bound,
                    selection,
                    args,
                    chains,
                };
                Option::from(self.compile_select_step(&context, Unions(unions), symbols, compiler))
            }
            OperatorCall::Antijoin(args) if clean && bound.producers.len() == 2 => {
                if let Some(Producer::Node(rhs_id)) = bound.producers.get(1)
                    && let Some(branches) = unions
                        .get(demands::plan_index(*rhs_id).0)
                        .and_then(Option::as_ref)
                {
                    return Option::from(self.semijoins.compile_antijoin_union(
                        graph,
                        bound,
                        args,
                        Chains(chains),
                        branches,
                    ))
                    .map(single_step);
                }
                Option::from(
                    self.probes
                        .compile_antijoin(graph, bound, args, Chains(chains)),
                )
                .map(single_step)
            }
            OperatorCall::Axis(args) if clean && bound.producers.len() == 3 => {
                Option::from(self.probes.compile_axis(graph, bound, args, Chains(chains)))
                    .map(single_step)
            }
            OperatorCall::SourceMatches(_)
            | OperatorCall::Project(_)
            | OperatorCall::Extend(_)
            | OperatorCall::GroupCount(_)
                if let [Producer::Node(src_id)] = bound.producers.as_slice() =>
            {
                Option::from(self.expand.compile_unary_step(
                    bound,
                    *src_id,
                    Chains(chains),
                    Unions(unions),
                    symbols,
                    compiler,
                ))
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

    /// Compile all eligible per-file single-node, multi-hop, and union syntax prefix DAGs in `graph`.
    fn build_program(
        &self,
        graph: &BoundGraph,
        kind_words: &[CellWord],
        symbols: &Dictionary,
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

        let mut compiler = PrefixCompiler::default();
        for (idx, bound) in graph.nodes.iter().enumerate() {
            let Some(step) =
                self.compile_bound_step(graph, bound, &chains, &unions, symbols, &mut compiler)
            else {
                continue;
            };
            match step {
                StepResult::Single(boxed) => {
                    let chain = *boxed;
                    if let Lowering::Compiled(binding) =
                        self.expand.register_chain_matcher(&chain, &mut compiler)
                    {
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
                    if let Lowering::Compiled(binding) =
                        self.expand.register_union_matcher(&branches, &mut compiler)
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
        self.anchors.finalize_program(
            graph,
            kind_words,
            compiler,
            NodeBindings {
                node_to_binding,
                node_to_matcher,
            },
        )
    }
}

impl<
    I: Instruments,
    P: PrefixPatternsServicePort,
    A: PrefixAnchorsServicePort,
    B: PrefixProbesServicePort,
    S: PrefixSemijoinsServicePort,
    J: PrefixJoinsServicePort,
    E: PrefixExpandServicePort,
> PrefixCompilationServicePort for PrefixCompilationService<I, P, A, B, S, J, E>
{
    /// Compile a `Select` bound node (single-source, union-backed, or two-source pair).
    fn compile_select_step(
        &self,
        context: &PairSelectCtx<'_>,
        Unions(unions): Unions<'_>,
        symbols: &Dictionary,
        compiler: &mut PrefixCompiler,
    ) -> Lowering<StepResult> {
        let result = (|| {
            let bound = context.bound;
            let args = context.args;
            let selection = context.selection;
            let chains = context.chains;
            if bound.profile.subgraph_may_fault != FaultRisk::Clean {
                let trivial_distinct = selection.multiplicity == Multiplicity::Distinct
                    && selection.admission.is_none()
                    && matches!(
                        selection.condition,
                        Scalar::Value(ryo_table::table::types::CellKind::Flag, word)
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
                    && let Some(branches) = unions
                        .get(demands::plan_index(*src_id).0)
                        .and_then(Option::as_ref)
                {
                    // A union deduplicates before projection, so Select(All) cannot cross it.
                    if selection.multiplicity != Multiplicity::Distinct
                        || selection.admission.is_some()
                    {
                        return None;
                    }
                    let mut projected = Vec::with_capacity(branches.len());
                    for branch in branches {
                        projected
                            .push(self.compile_select_chain(branch, selection, symbols, compiler)?);
                    }
                    return Some(StepResult::Union(projected));
                }
                self.compile_select_bound(bound, selection, chains, symbols, compiler)
                    .map(single_step)
            } else if args.sources.len() == 2 && bound.producers.len() == 2 {
                Option::from(self.joins.compile_select_pair(context, symbols, compiler))
                    .map(single_step)
            } else {
                None
            }
        })();
        result.map_or(Lowering::Declined, Lowering::Compiled)
    }

    fn compile_program(
        &self,
        graph: &BoundGraph,
        kind_words: &[CellWord],
        symbols: &Dictionary,
    ) -> SyntaxPrefixProgram {
        let kit = &self.instruments;
        let point = super::constants::COMPILE_PROGRAM.into();
        let start = kit.enter(point);
        let program = self.build_program(graph, kind_words, symbols);
        kit.leave(
            start,
            &[
                MeasurementCount {
                    name: crate::prepare::constants::ROWS_IN.into(),
                    value: u64::try_from(graph.nodes.len()).unwrap_or(u64::MAX).into(),
                },
                MeasurementCount {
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
