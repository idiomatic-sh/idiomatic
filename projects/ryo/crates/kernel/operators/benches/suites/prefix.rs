//! Compile structural prefixes and verify each production lowering.
use super::operator_catalog;
use super::operator_catalog::{PrefixInput, SyntaxQuery};
use super::prefix_pass::activate_prefix;
use crate::builder::{Context, Inputs, Work};
use crate::fixtures::Oracle;
use crate::fixtures::Services;
use crate::tables::{Store, TestTable};
use crate::{builder, fixtures};
use instrumentation::Off;
use ryo_operators::kernel_prepare::interface::KernelPrepareServicePort;
use ryo_operators::operator_catalog::types::{AntijoinArguments, AxisArguments};
use ryo_operators::operator_catalog::types::{ExtendArguments, OperatorCall};
use ryo_operators::prepare::concepts::logical_program::interface::LogicalProgramServicePort;
use ryo_operators::prepare::concepts::prefix::schema::NodeBindings;
use ryo_operators::prepare::concepts::prefix::schema::RegState;
use ryo_operators::prepare::concepts::prefix::schema::{BuiltPattern, ChainState, PrefixCompiler};
use ryo_operators::prepare::concepts::prefix::schema::{Chains, Unions};
use ryo_operators::prepare::concepts::prefix::types::ExistentialCheck;
use ryo_operators::prepare::concepts::prefix::types::Lowering;
use ryo_operators::prepare::concepts::prefix::types::PrefixPhysicalCol;
use ryo_operators::prepare::concepts::prefix::types::SyntaxPrefixProgram;
use ryo_operators::prepare::concepts::prefix::types::{AntijoinRegPair, CheckPolarity, PrefixReg};
use ryo_operators::prepare::concepts::prefix::types::{PrefixNodeBinding, PrefixOutCol};
use ryo_operators::prepare::concepts::prefix_anchors::interface::PrefixAnchorsServicePort;
use ryo_operators::prepare::concepts::prefix_compilation::interface::PrefixCompilationServicePort;
use ryo_operators::prepare::concepts::prefix_expand::interface::PrefixExpandServicePort;
use ryo_operators::prepare::concepts::prefix_joins::schema::PairSelectCtx;
use ryo_operators::prepare::concepts::prefix_patterns::interface::PrefixPatternsServicePort;
use ryo_operators::prepare::concepts::prefix_patterns::schema::ResolvedInputChain;
use ryo_operators::prepare::concepts::prefix_patterns::schema::{Conjunct, PatternSelection};
use ryo_operators::prepare::concepts::prefix_probes::interface::PrefixProbesServicePort;
use ryo_operators::prepare::concepts::prefix_probes::schema::SiblingPredicates;
use ryo_operators::prepare::concepts::prefix_probes::schema::SiblingSide;
use ryo_operators::prepare::concepts::prefix_semijoins::interface::PrefixSemijoinsServicePort;
use ryo_operators::prepare::concepts::prefix_semijoins::schema::ProbedJoinSpec;
use ryo_operators::prepare::concepts::{
    prefix::schema::{PrefixColMap, StepResult},
    prefix_anchors, prefix_compilation, prefix_expand, prefix_fields, prefix_joins,
    prefix_joins::interface::PrefixJoinsServicePort,
    prefix_patterns, prefix_predicates, prefix_probes, prefix_semijoins,
};
use ryo_operators::prepare::types::LogicalProgram;
use ryo_operators::prepare::types::{BoundGraph, BoundNode};
use ryo_operators::run::interface::RunServicePort;
use ryo_operators::steps::types::PlanNodeId;
use ryo_operators::{
    operator_catalog::errors::OperatorFault, prepare::interface::PrepareServicePort as _,
    prepare::types::LogicalNode, prepare::types::PlanInput, prepare::types::PlanInputList,
    prepare::types::StepScope, prepare::types::TreeForm, prepare::types::TreeInput,
    run::types::NativeExtent, run::types::NodeTable,
};
use ryo_relations::catalog::types::Relation;
use ryo_replay::{
    Capture, ComponentKit, OperationId, OracleChecks, Preparation, RecordingKit, ReplayCase,
    ReplayError,
};
use ryo_symbols::intern::interface::InternServicePort;
use ryo_symbols::intern::types::Dictionary;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::CellKind;
use ryo_table::table::types::CellWord;
use ryo_tree::tree_read::interface::TreeReadServicePort;
use ryo_tree::tree_read::types::Presence;
use std::collections::BTreeMap;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicUsize, Ordering};

/// Compile a captured prefix before activating any file-local matchers.
pub(super) fn compile_prefix<Tree, Words, K, D, G>(
    file_tree: (Tree, Services<K, D, G>),
    dictionaries: Words,
    input: &PrefixInput,
    kit: ComponentKit,
) -> Result<Work<Tree, Words, D>, OperatorFault>
where
    K: KernelPrepareServicePort,
    G: LogicalProgramServicePort,
    D: RunServicePort<Store>,
    Tree: TreeReadServicePort,
    Words: InternServicePort,
{
    let compiler = builder::prefix_compiler(dictionaries.clone(), kit.clone());
    compile_with(file_tree, dictionaries, input, kit, compiler, false)
}

/// Bind the captured graph with the selected prefix stages.
pub(super) fn compile_with<Tree, Words, K, D, G>(
    file_tree: (Tree, Services<K, D, G>),
    dictionaries: Words,
    input: &PrefixInput,
    kit: ComponentKit,
    compiler: impl PrefixCompilationServicePort + Sync,
    extend: bool,
) -> Result<Work<Tree, Words, D>, OperatorFault>
where
    K: KernelPrepareServicePort,
    G: LogicalProgramServicePort,
    D: RunServicePort<Store>,
    Tree: TreeReadServicePort,
    Words: InternServicePort,
{
    let (mut dictionary, grammar_kinds, grammar_fields) = input.grammar();
    let columns = [0.into(), 1.into(), 2.into(), 3.into(), 4.into()];
    let source = PlanInput::Tree(TreeInput {
        relation: 0.into(),
        catalog: Relation::SyntaxTree,
        slot: 0.into(),
        form: TreeForm::Elements,
        columns: &columns,
    });
    let edges = PlanInput::Tree(TreeInput {
        relation: 1.into(),
        catalog: Relation::SyntaxChild,
        slot: 1.into(),
        form: TreeForm::Edges,
        columns: &columns,
    });
    let shape = operator_catalog::prefix_shape(TreeForm::Elements);
    let mut steps = operator_catalog::prefix_steps(&input.query, source, edges);
    if extend {
        crate::prefix_query::extend_edge(&mut steps);
    }
    let builder = &file_tree.1.builder;
    let mut logical = LogicalProgram::default();
    builder.input(&mut logical, source, shape.clone());
    if matches!(
        input.query,
        SyntaxQuery::Union { .. } | SyntaxQuery::Edge { .. } | SyntaxQuery::Sibling { .. }
    ) {
        builder.input(
            &mut logical,
            edges,
            operator_catalog::prefix_shape(TreeForm::Edges),
        );
    }
    let node = steps
        .iter()
        .map(|(call, inputs)| {
            builder.node(
                &mut logical,
                LogicalNode {
                    call,
                    inputs: PlanInputList(inputs),
                    scope: StepScope::PerFile,
                },
            )
        })
        .last()
        .ok_or(OperatorFault::MissingInput)?;
    builder.emit(&mut logical, 0.into(), node, 0.into());
    let (
        tree,
        Services {
            kernels, worker, ..
        },
    ) = file_tree;
    let plan = builder::planner(
        kernels,
        dictionaries.clone(),
        builder::relation_catalog(kit.clone()),
        compiler,
        kit,
    )
    .prepare(&logical, grammar_kinds.vocabulary_words(), &mut dictionary)?;
    let text_policy = input.text_policy();
    Ok(Work {
        plan,
        worker,
        input: Inputs {
            tables: vec![TestTable::from_rows(&shape, &[])],
            hosted: Vec::new(),
            closed: false,
            file: 7.into(),
            fail_next_fill: false,
            tree,
            grammar_kinds,
            grammar_fields,
            text_policy,
            extent: NativeExtent::Own,
        },
        context: Context {
            dictionaries,
            dictionary,
            bytes: input.source.as_bytes().to_vec(),
            rendered: BTreeMap::new(),
        },
        node,
    })
}

/// Decode one captured file and its independently recorded node IDs.
pub(super) fn prefix_fixture(
    capture: &Capture,
    operation: OperationId,
) -> Result<(PrefixInput, Oracle), ReplayError> {
    if capture.operation_count(operation)? != 1 {
        return Err(fixtures::err("expected a single prefix program"));
    }
    let input: PrefixInput =
        serde_json::from_slice(capture.file("input.capture")?).map_err(fixtures::err)?;
    let dimensions = match input.query {
        SyntaxQuery::Single { .. } => (4, 3),
        SyntaxQuery::Union { .. } | SyntaxQuery::Edge { .. } | SyntaxQuery::Sibling { .. } => {
            (7, 2)
        }
    };
    if (input.kinds.len(), input.tokens.len()) != dimensions {
        return Err(fixtures::err("captured grammar or token count differs"));
    }
    let expected = fixtures::validate_oracle(
        serde_json::from_slice(capture.file("expected.capture")?).map_err(fixtures::err)?,
    )?;
    Ok((input, expected))
}

/// Select the planner or worker entry that owns a syntax operation.
pub(crate) trait PrefixTarget {
    /// Manifest operation.
    const OPERATION: OperationId;
    /// Single priced service entry.
    const POINT: &'static str;
}

/// Observe one compilation without adding counters to the historical timings.
pub(crate) struct StagesReplay;
impl<
    Bind: FnOnce(ComponentKit, &Tree, Words) -> Services<K, D, G>,
    K: KernelPrepareServicePort + 'static,
    G: LogicalProgramServicePort + 'static,
    D: RunServicePort<Store> + 'static,
    Tree: TreeReadServicePort,
    Words: InternServicePort,
> ReplayCase<RecordingKit, (RecordingKit, Words, (Tree, Bind))> for StagesReplay
{
    const OPERATION: OperationId = OperationId::new("prepare.structural-prefix");
    type Prepared = (
        PrefixInput,
        ComponentKit,
        Words,
        Option<(Tree, Services<K, D, G>)>,
    );
    type Expected = Oracle;
    type Output<'a> = (Result<NodeTable<TestTable>, OperatorFault>, Counts);
    fn prepare(
        capture: &Capture,
        (kit, words, (mut file, bind)): (RecordingKit, Words, (Tree, Bind)),
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let (input, expected) = prefix_fixture(
            capture,
            <Self as ReplayCase<RecordingKit, (RecordingKit, Words, (Tree, Bind))>>::OPERATION,
        )?;
        input.populate(&mut file);
        let kit =
            kit.at_point("ryo_operators::prepare::concepts::prefix::service::compile_program");
        let services = bind(kit.clone(), &file, words.clone());
        Ok(Preparation {
            prepared: (input, kit, words, Some((file, services))),
            expected,
        })
    }
    fn run((input, kit, words, slot): &mut Self::Prepared) -> Self::Output<'_> {
        let counts = Counts::default();
        let result = (|| {
            let file = slot.take().ok_or(OperatorFault::NotRun)?;
            let compiler = observed_compiler(kit.clone(), words.clone(), &counts);
            let mut work = compile_with(file, words.clone(), input, kit.clone(), compiler, true)?;
            activate_prefix(&mut work);
            builder::execute(&mut work)
        })();
        (result, counts)
    }
    fn verify<'a>(expected: &Oracle, (actual, counts): Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        counts.verify(checks);
        fixtures::verify(expected, actual, checks);
    }
}

/// Per-run counts of admitted stages, independent of the produced rows.
#[derive(Default)]
pub(crate) struct Counts {
    /// Isolated structural pair with all four compiled witness checks.
    pub(super) edge: OnceLock<ChainState>,
    /// Successful calls to `compile_program`.
    compile_program: AtomicUsize,
    /// Calls to the injected pair compiler.
    compile_select_pair: AtomicUsize,
    /// Both entry points returned the authored columns and witnesses.
    verified_pairs: AtomicUsize,
    /// Successful calls to `finalize_program`.
    finalize_program: AtomicUsize,
    /// Successful calls to `compile_unary_step`.
    compile_unary_step: AtomicUsize,
    /// Successful calls to `register_union_matcher`.
    register_union_matcher: AtomicUsize,
    /// Successful calls to `compile_multi_reg_select`.
    compile_multi_reg_select: AtomicUsize,
    /// Successful calls to `compile_axis`.
    compile_axis: AtomicUsize,
    /// Successful calls to `compile_antijoin`.
    compile_antijoin: AtomicUsize,
    /// Successful calls to `compile_antijoin_union`.
    compile_antijoin_union: AtomicUsize,
    /// Successful calls to `compile_probed_semijoin`.
    compile_probed_semijoin: AtomicUsize,
    /// Successful calls to `refresh_unfiltered_text`.
    refresh_unfiltered_text: AtomicUsize,
    /// Successful calls to `resolve_pair_inputs`.
    resolve_pair_inputs: AtomicUsize,
    /// One positive parent check and one negative check for each union branch.
    existential_checks: AtomicUsize,
    /// Successful calls to `resolve_antijoin_pair`.
    resolve_antijoin_pair: AtomicUsize,

    /// Number of literal extensions preserving the expected type and value.
    literal: AtomicUsize,
}
impl Counts {
    /// Check the authored graph, including both branches of the union exclusion.
    fn verify(&self, checks: &mut OracleChecks) {
        let mut mismatches = Vec::new();
        for (label, count, expected) in [
            ("compile_program", &self.compile_program, 1),
            ("compile_select_pair", &self.compile_select_pair, 2),
            ("verified_pairs", &self.verified_pairs, 2),
            ("finalize_program", &self.finalize_program, 1),
            ("compile_unary_step", &self.compile_unary_step, 1),
            ("register_union_matcher", &self.register_union_matcher, 1),
            (
                "compile_multi_reg_select",
                &self.compile_multi_reg_select,
                1,
            ),
            ("compile_axis", &self.compile_axis, 1),
            ("compile_antijoin", &self.compile_antijoin, 1),
            ("compile_antijoin_union", &self.compile_antijoin_union, 1),
            ("compile_probed_semijoin", &self.compile_probed_semijoin, 1),
            ("refresh_unfiltered_text", &self.refresh_unfiltered_text, 2),
            ("resolve_pair_inputs", &self.resolve_pair_inputs, 2),
            ("resolve_antijoin_pair", &self.resolve_antijoin_pair, 2),
            ("existential_checks", &self.existential_checks, 3),
            ("literal", &self.literal, 1),
        ] {
            let actual = count.load(Ordering::Relaxed);
            if actual != expected {
                mismatches.push(format!("{label}: expected {expected}, got {actual}"));
            }
        }
        checks.check(
            "compiled-stages",
            if mismatches.is_empty() {
                Ok(())
            } else {
                Err(fixtures::err(mismatches.join(", ")))
            },
        );
    }
}
/// Count successful lowerings, preserving the compiler's decision and output.
fn observed<T>(count: &AtomicUsize, result: Lowering<T>) -> Lowering<T> {
    if matches!(result, Lowering::Compiled(_)) {
        let _previous = count.fetch_add(1, Ordering::Relaxed);
    }
    result
}

/// Each decorator shares this run's counters and forwards the original arguments.
#[derive(Clone)]
struct Observed<'a, S> {
    /// The implementation selected by the replay.
    inner: S,
    /// Only this replay contributes to these counts.
    counts: &'a Counts,
}
impl<S: PrefixCompilationServicePort> PrefixCompilationServicePort for Observed<'_, S> {
    fn compile_program(
        &self,
        graph: &BoundGraph,
        kind_words: &[CellWord],
        symbols: &Dictionary,
    ) -> SyntaxPrefixProgram {
        let _previous = self.counts.compile_program.fetch_add(1, Ordering::Relaxed);
        self.inner.compile_program(graph, kind_words, symbols)
    }
    fn compile_select_step(
        &self,
        context: &PairSelectCtx<'_>,
        unions: Unions<'_>,
        symbols: &Dictionary,
        compiler: &mut PrefixCompiler,
    ) -> Lowering<StepResult> {
        self.inner
            .compile_select_step(context, unions, symbols, compiler)
    }
}
impl<S: PrefixAnchorsServicePort> PrefixAnchorsServicePort for Observed<'_, S> {
    fn build_tree_pattern(&self, chain: &ChainState) -> Lowering<BuiltPattern> {
        self.inner.build_tree_pattern(chain)
    }
    fn finalize_program(
        &self,
        graph: &BoundGraph,
        kind_words: &[CellWord],
        compiler: PrefixCompiler,
        bindings: NodeBindings,
    ) -> SyntaxPrefixProgram {
        let _previous = self.counts.finalize_program.fetch_add(1, Ordering::Relaxed);
        self.inner
            .finalize_program(graph, kind_words, compiler, bindings)
    }
}
impl<S: PrefixExpandServicePort> PrefixExpandServicePort for Observed<'_, S> {
    fn register_chain_matcher(
        &self,
        chain: &ChainState,
        compiler: &mut PrefixCompiler,
    ) -> Lowering<PrefixNodeBinding> {
        self.inner.register_chain_matcher(chain, compiler)
    }
    fn register_union_matcher(
        &self,
        branches: &[ChainState],
        compiler: &mut PrefixCompiler,
    ) -> Lowering<PrefixNodeBinding> {
        observed(
            &self.counts.register_union_matcher,
            self.inner.register_union_matcher(branches, compiler),
        )
    }
    fn compile_extend_values(
        &self,
        args: &ExtendArguments,
        symbols: &Dictionary,
        compiler: &mut PrefixCompiler,
    ) -> Lowering<Vec<PrefixOutCol>> {
        self.inner.compile_extend_values(args, symbols, compiler)
    }
    fn compile_unary_step(
        &self,
        bound: &BoundNode,
        src_id: PlanNodeId,
        chains: Chains<'_>,
        unions: Unions<'_>,
        symbols: &Dictionary,
        compiler: &mut PrefixCompiler,
    ) -> Lowering<StepResult> {
        let lowered = self
            .inner
            .compile_unary_step(bound, src_id, chains, unions, symbols, compiler);
        if let OperatorCall::Extend(args) = bound.as_ref()
            && let Lowering::Compiled(StepResult::Single(chain)) = &lowered
            && let [
                PrefixOutCol::Tree(_, PrefixPhysicalCol::Id),
                PrefixOutCol::Tree(_, PrefixPhysicalCol::Field),
                PrefixOutCol::Const(CellKind::Number, word),
            ] = AsRef::<[PrefixOutCol]>::as_ref(&**chain)
            && u64::from(*word) == 7
            && let Lowering::Compiled(values) =
                self.compile_extend_values(args, symbols, &mut PrefixCompiler::default())
            && let [PrefixOutCol::Const(CellKind::Number, literal)] = values.as_slice()
            && u64::from(*literal) == 7
        {
            let _previous = self.counts.literal.fetch_add(1, Ordering::Relaxed);
        }
        observed(&self.counts.compile_unary_step, lowered)
    }
}
impl<S: PrefixPatternsServicePort> PrefixPatternsServicePort for Observed<'_, S> {
    fn compile_single_reg_select(
        &self,
        prev: &ChainState,
        selection: PatternSelection<'_>,
        symbols: &Dictionary,
        compiler: &mut PrefixCompiler,
    ) -> Lowering<ChainState> {
        self.inner
            .compile_single_reg_select(prev, selection, symbols, compiler)
    }
    fn resolve_pair_inputs(
        &self,
        graph: &BoundGraph,
        bound: &BoundNode,
        chains: Chains<'_>,
    ) -> Lowering<[ResolvedInputChain; 2]> {
        observed(
            &self.counts.resolve_pair_inputs,
            self.inner.resolve_pair_inputs(graph, bound, chains),
        )
    }
    fn apply_one_conjunct(
        &self,
        chain: &mut ChainState,
        conjunct: Conjunct<'_>,
        cols: PrefixColMap<'_>,
        symbols: &Dictionary,
        compiler: &mut PrefixCompiler,
    ) -> Lowering<()> {
        self.inner
            .apply_one_conjunct(chain, conjunct, cols, symbols, compiler)
    }
    fn compile_multi_reg_select(
        &self,
        prev: &ChainState,
        selection: PatternSelection<'_>,
        symbols: &Dictionary,
        compiler: &mut PrefixCompiler,
    ) -> Lowering<ChainState> {
        observed(
            &self.counts.compile_multi_reg_select,
            self.inner
                .compile_multi_reg_select(prev, selection, symbols, compiler),
        )
    }
}
impl<S: PrefixProbesServicePort> PrefixProbesServicePort for Observed<'_, S> {
    fn bind_sibling(
        &self,
        kept: SiblingSide<'_>,
        probed: SiblingSide<'_>,
        cross: SiblingPredicates<'_>,
    ) -> Lowering<ExistentialCheck> {
        self.inner.bind_sibling(kept, probed, cross)
    }
    fn chain_to_existential_check(
        &self,
        rhs: &ChainState,
        anchor: PrefixReg,
        host: PrefixReg,
        polarity: CheckPolarity,
    ) -> Lowering<ExistentialCheck> {
        observed(
            &self.counts.existential_checks,
            self.inner
                .chain_to_existential_check(rhs, anchor, host, polarity),
        )
    }
    fn resolve_antijoin_pair(
        &self,
        left: &ChainState,
        right: &ChainState,
        left_shape: &Shape,
        right_shape: &Shape,
        args: &AntijoinArguments,
    ) -> Lowering<AntijoinRegPair> {
        observed(
            &self.counts.resolve_antijoin_pair,
            self.inner
                .resolve_antijoin_pair(left, right, left_shape, right_shape, args),
        )
    }
    fn compile_antijoin(
        &self,
        graph: &BoundGraph,
        bound: &BoundNode,
        args: &AntijoinArguments,
        chains: Chains<'_>,
    ) -> Lowering<ChainState> {
        observed(
            &self.counts.compile_antijoin,
            self.inner.compile_antijoin(graph, bound, args, chains),
        )
    }
    fn compile_axis(
        &self,
        graph: &BoundGraph,
        bound: &BoundNode,
        args: &AxisArguments,
        chains: Chains<'_>,
    ) -> Lowering<ChainState> {
        observed(
            &self.counts.compile_axis,
            self.inner.compile_axis(graph, bound, args, chains),
        )
    }
}
impl<S: PrefixSemijoinsServicePort> PrefixSemijoinsServicePort for Observed<'_, S> {
    fn compile_probed_semijoin(
        &self,
        spec: &ProbedJoinSpec<'_>,
        symbols: &Dictionary,
        compiler: &mut PrefixCompiler,
    ) -> Lowering<ChainState> {
        observed(
            &self.counts.compile_probed_semijoin,
            self.inner.compile_probed_semijoin(spec, symbols, compiler),
        )
    }
    fn unify_single_reg_probed(
        &self,
        next: &mut ChainState,
        probed_copy: &ChainState,
        host_reg: PrefixReg,
        probed_direct: Presence,
    ) -> Lowering<()> {
        self.inner
            .unify_single_reg_probed(next, probed_copy, host_reg, probed_direct)
    }
    fn refresh_unfiltered_text(&self, reg: &mut RegState) {
        let _previous = self
            .counts
            .refresh_unfiltered_text
            .fetch_add(1, Ordering::Relaxed);
        self.inner.refresh_unfiltered_text(reg);
    }
    fn compile_antijoin_union(
        &self,
        graph: &BoundGraph,
        bound: &BoundNode,
        args: &AntijoinArguments,
        chains: Chains<'_>,
        right_branches: &[ChainState],
    ) -> Lowering<ChainState> {
        observed(
            &self.counts.compile_antijoin_union,
            self.inner
                .compile_antijoin_union(graph, bound, args, chains, right_branches),
        )
    }
}

/// Both pairs project the child's id and field. The final pair also requires the
/// parent and rejects one block plus both alternatives of the union.
fn matches_edge_pair(chain: &ChainState, index: usize) -> bool {
    let columns: &[PrefixOutCol] = chain.as_ref();
    let [
        PrefixOutCol::Tree(id, PrefixPhysicalCol::Id),
        PrefixOutCol::Tree(field, PrefixPhysicalCol::Field),
    ] = columns
    else {
        return false;
    };
    let checks: &[ExistentialCheck] = chain.as_ref();
    let expected: &[CheckPolarity] = match index {
        0 => &[],
        1 => &[
            CheckPolarity::NotExists,
            CheckPolarity::NotExists,
            CheckPolarity::NotExists,
            CheckPolarity::Exists,
        ],
        _ => return false,
    };
    id == field
        && checks
            .iter()
            .map(<(PrefixReg, CheckPolarity)>::from)
            .eq(expected.iter().map(|polarity| (*id, *polarity)))
}

/// Check isolated pair lowering against the real bound context, with fresh scratch.
/// The main compilation always uses its own join implementation and state.
struct PairTrial<'a, J, C> {
    /// Each successful join must also compile in isolation.
    counts: &'a Counts,
    /// Normal pair lowering for the graph.
    joins: J,
    /// A separate compiler for testing two-source steps without union inputs.
    isolated: C,
}
impl<J: PrefixJoinsServicePort, C: PrefixCompilationServicePort> PrefixJoinsServicePort
    for PairTrial<'_, J, C>
{
    fn compile_select_pair(
        &self,
        ctx: &PairSelectCtx<'_>,
        symbols: &Dictionary,
        compiler: &mut PrefixCompiler,
    ) -> Lowering<ChainState> {
        let step = self.isolated.compile_select_step(
            ctx,
            Unions::default(),
            symbols,
            &mut PrefixCompiler::default(),
        );
        let joined = self.joins.compile_select_pair(ctx, symbols, compiler);
        let index = self
            .counts
            .compile_select_pair
            .fetch_add(1, Ordering::Relaxed);
        if let Lowering::Compiled(StepResult::Single(chain)) = step
            && let Lowering::Compiled(actual) = &joined
            && matches_edge_pair(&chain, index)
            && matches_edge_pair(actual, index)
        {
            if index == 1 {
                let _edge = self.counts.edge.get_or_init(|| *chain);
            }
            let _previous = self.counts.verified_pairs.fetch_add(1, Ordering::Relaxed);
        }
        joined
    }
}

/// Compose the standard stages while observing successful branch selections.
pub(super) fn observed_compiler(
    kit: ComponentKit,
    words: impl InternServicePort,
    counts: &Counts,
) -> impl PrefixCompilationServicePort + Sync {
    let patterns = Observed {
        inner: prefix_patterns::factory::new(
            kit.clone(),
            words.clone(),
            prefix_predicates::factory::new(kit.clone()),
            prefix_fields::factory::new(kit.clone()),
        ),
        counts,
    };
    let anchors = Observed {
        inner: prefix_anchors::factory::new(kit.clone(), prefix_fields::factory::new(kit.clone())),
        counts,
    };
    let probes = Observed {
        inner: prefix_probes::factory::new(kit.clone()),
        counts,
    };
    let semijoins = Observed {
        inner: prefix_semijoins::factory::new(kit.clone(), patterns.clone(), probes.clone()),
        counts,
    };
    let joins = PairTrial {
        counts,
        joins: prefix_joins::factory::new(kit.clone(), patterns.clone(), semijoins.clone()),
        isolated: builder::prefix_compiler(words.clone(), Off),
    };
    let expand = Observed {
        inner: prefix_expand::factory::new(
            kit.clone(),
            words,
            prefix_predicates::factory::new(kit.clone()),
            anchors.clone(),
        ),
        counts,
    };
    Observed {
        inner: prefix_compilation::factory::new(
            kit, patterns, anchors, probes, semijoins, joins, expand,
        ),
        counts,
    }
}
