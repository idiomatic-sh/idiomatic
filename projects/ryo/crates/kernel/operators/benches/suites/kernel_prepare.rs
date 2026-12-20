//! Check selected kernel recipes and the planner stages that consume them.
use crate::run_factory;
use divan::Bencher;
use ops::compare::types::{Comparator, Scalar};
use ops::operator_catalog::collections::operators::select::types::Candidates as CandidatePlan;
use ops::operator_catalog::concepts::select_execution::interface::SelectExecutionServicePort as _;
use ryo_operators::operator_catalog::concepts::operator_bindings;
use std::hint;

use ryo_operators::operator_catalog::types::ExtendArguments;
use ryo_operators::operator_catalog::types::{AntijoinArguments, AxisArguments};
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
use ryo_operators::prepare::types::{BoundGraph, BoundNode};

use ryo_replay::ComponentKit;
use ryo_symbols::intern::interface::InternServicePort;

use crate::fixtures;
use crate::fixtures::Oracle;
use instrumentation::{Instruments as _, Off};
use ops::compare::types::PlanExpression;
use ops::operands::types::StepInputs;
use ops::operator_catalog::concepts::operator_bindings::interface::OperatorBindingsServicePort;
use ops::operator_catalog::concepts::operator_bindings::types::SelectedRecipe;
use ops::operator_catalog::types::SelectArguments;
use ops::prepare::concepts::demands::interface::DemandsServicePort;
use ops::prepare::concepts::graph_binding::interface::GraphBindingServicePort;
use ops::prepare::concepts::logical_program::interface::LogicalProgramServicePort;
use ops::prepare::concepts::stop_meta::interface::StopMetaServicePort;
use ops::prepare::concepts::subgraph::interface::SubgraphServicePort;
use ops::prepare::interface::PrepareServicePort;
use ops::prepare::types::StepSummary;
use ops::prepare::types::{LogicalProgram, PreparedProgram, StepScope};
use ops::steps::types::PlanNodeId;
use ryo_operators as ops;
use ryo_operators::kernel_prepare::interface::KernelPrepareServicePort;
use ryo_operators::{
    operator_catalog::errors::OperatorFault, operator_catalog::types::OperatorCall,
};
use ryo_replay::{
    Capture, OperationId, OracleChecks, Preparation, RecordingKit, ReplayCase, ReplayError,
};
use ryo_table::table::types::CellKind;
use ryo_table::table::types::CellWord;
use ryo_tree::tree_read::types::Presence;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicUsize, Ordering};

use ops::prepare::types::AdmissionFaults;
use ops::prepare::types::StepTests;
use ryo_operators::prepare::concepts::prefix::types::PrefixOutputColumns;
use ryo_symbols::intern::types::Dictionary;
use ryo_symbols::lookup::types::FrozenDictionary;
use ryo_table::table::schema::Shape;

/// Replay a projection through the worker's replacement route.
pub(crate) struct ReplacementReplay;

impl<K: KernelPrepareServicePort + 'static> ReplayCase<RecordingKit, K> for ReplacementReplay {
    const OPERATION: OperationId = OperationId::new("kernel_prepare.shape");
    type Prepared = (K, OperatorCall, Shape);
    type Expected = Oracle;
    type Output<'a> = Result<Shape, OperatorFault>;

    fn prepare(
        capture: &Capture,
        kit: K,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let data = fixtures::invocation(
            capture,
            true,
            <Self as ReplayCase<RecordingKit, K>>::OPERATION,
        )?;
        let [source] = data.shapes.try_into().map_err(|shapes: Vec<Shape>| {
            ReplayError::new(format!(
                "expected one projection source, got {}",
                shapes.len()
            ))
        })?;
        Ok(Preparation {
            prepared: (kit, data.call, source),
            expected: data.oracle,
        })
    }

    fn run((service, call, source): &mut Self::Prepared) -> Self::Output<'_> {
        service.shape_of(call, &[source])
    }

    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        fixtures::verify_shape(expected, actual, checks);
    }
}

/// Dispatch timings include nested calls, so the graph clock includes step description.
/// Inner services use `Off` to avoid recording the same dispatch twice.
#[derive(Clone)]
struct Stage<T>(T, RecordingKit);
impl<B: OperatorBindingsServicePort> OperatorBindingsServicePort for Stage<B> {
    fn sources(&self, call: &OperatorCall) -> StepInputs {
        self.0.sources(call)
    }
    fn shape_of(&self, call: &OperatorCall, inputs: &[&Shape]) -> Result<Shape, OperatorFault> {
        self.0.shape_of(call, inputs)
    }
    fn bind_item(
        &self,
        call: &OperatorCall,
        inputs: &[&Shape],
    ) -> Result<SelectedRecipe, OperatorFault> {
        self.1
            .measure_result("operators.plan.bind_item".into(), || {
                self.0.bind_item(call, inputs)
            })
    }
}
/// Track the planner's service calls for the emitted union, including its item binding.
pub(crate) fn observed_plan(
    kit: RecordingKit,
) -> (
    impl PrepareServicePort,
    impl LogicalProgramServicePort,
    Dictionary,
) {
    let (kit, words) = fixtures::bind_words(kit);
    let dictionary = words.layer(&FrozenDictionary::default());
    let kernels = run_factory::configured_kernels(
        Stage(operator_bindings::factory::new(kit.clone()), kit.clone()),
        ops::compare::concepts::binding::factory::new(Off, words.clone()),
        Off,
        ops::kernels::concepts::selection_access::factory::new(Off),
        ops::kernels::concepts::select_uniqueness::factory::new(Off),
        run_factory::execution(Off, words.clone()),
    );
    let planner = ops::prepare::factory::new(
        Stage(
            ops::prepare::concepts::graph_binding::factory::new(
                kernels,
                Stage(
                    ops::prepare::concepts::demands::factory::new(words.clone(), Off),
                    kit.clone(),
                ),
                run_factory::relation_catalog(Off),
                Off,
            ),
            kit.clone(),
        ),
        Stage(
            ops::prepare::concepts::stop_meta::factory::new(Off),
            kit.clone(),
        ),
        Stage(ops::prepare::concepts::subgraph::factory::new(Off), kit),
        run_factory::prefix_compiler(words, Off),
        Off,
    );
    (
        planner,
        ops::prepare::concepts::logical_program::factory::new(Off),
        dictionary,
    )
}
impl<T: GraphBindingServicePort> GraphBindingServicePort for Stage<T> {
    fn kernels(&self) -> &impl KernelPrepareServicePort {
        self.0.kernels()
    }
    fn demands(&self) -> &impl DemandsServicePort {
        self.0.demands()
    }
    fn build_graph(
        &self,
        logical: &LogicalProgram<'_>,
        symbols: &mut Dictionary,
    ) -> Result<PreparedProgram, OperatorFault> {
        self.1
            .measure_result("operators.plan.build_graph".into(), || {
                self.0.build_graph(logical, symbols)
            })
    }
}
impl<T: DemandsServicePort> DemandsServicePort for Stage<T> {
    fn collect_demands(
        &self,
        graph: &mut PreparedProgram,
        logical: &LogicalProgram<'_>,
        admission_faults: &AdmissionFaults,
    ) -> Result<(), OperatorFault> {
        self.1
            .measure_result("operators.plan.collect_demands".into(), || {
                self.0.collect_demands(graph, logical, admission_faults)
            })
    }
    // The union has no predicate. A select calls tests inside the production describe method.
    fn tests(
        &self,
        select: &SelectArguments,
        shapes: &[&Shape],
        expr: &PlanExpression,
        symbols: &mut Dictionary,
        output: &mut StepTests,
    ) {
        self.0.tests(select, shapes, expr, symbols, output);
    }
    fn describe(
        &self,
        call: &OperatorCall,
        inputs: &[&Shape],
        output: &Shape,
        scope: StepScope,
        symbols: &mut Dictionary,
    ) -> StepSummary {
        self.1.measure("operators.plan.describe".into(), || {
            self.0.describe(call, inputs, output, scope, symbols)
        })
    }
}
impl<T: StopMetaServicePort> StopMetaServicePort for Stage<T> {
    fn populate_stop_metadata(&self, graph: &mut PreparedProgram) {
        self.1
            .measure("operators.plan.populate_stop_metadata".into(), || {
                self.0.populate_stop_metadata(graph);
            });
    }
}
impl<T: SubgraphServicePort> SubgraphServicePort for Stage<T> {
    fn precompute_partition_subgraphs(&self, program: &mut PreparedProgram) {
        self.1.measure(
            "operators.plan.precompute_partition_subgraphs".into(),
            || self.0.precompute_partition_subgraphs(program),
        );
    }
}

/// Per-run counts of admitted stages, independent of the produced rows.
#[derive(Default)]
pub(crate) struct PrefixCounts {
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
impl PrefixCounts {
    /// Check the authored graph, including both branches of the union exclusion.
    pub(super) fn verify(&self, checks: &mut OracleChecks) {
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
    counts: &'a PrefixCounts,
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
    ) -> Lowering<PrefixOutputColumns> {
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
            && let [PrefixOutCol::Const(CellKind::Number, literal)] = *values.0.as_slice()
            && u64::from(literal) == 7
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
    counts: &'a PrefixCounts,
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
    counts: &PrefixCounts,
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
        isolated: run_factory::prefix_compiler(words.clone(), Off),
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

/// Measure the choice of a two-source equality probe independently of worker setup.
pub(crate) fn plan_candidates(bencher: Bencher<'_, '_>, size: u32) {
    let functions = ops::scalar_selection::factory::new(Off);
    let planner = ops::operator_catalog::concepts::select_execution::factory::new(Off);
    let (_, words) = fixtures::bind_words(RecordingKit::default());
    let symbols = words.layer(&FrozenDictionary::default());
    let condition = Scalar::Compare(
        Comparator::Equal,
        Box::new(Scalar::Column(1.into(), 2.into(), CellKind::Node)),
        Box::new(Scalar::Column(0.into(), 1.into(), CellKind::Node)),
    );
    assert_eq!(
        planner.plan_candidates((&condition, &functions).into(), 2.into(), &symbols),
        CandidatePlan::Pair {
            left: 1.into(),
            right: 2.into()
        },
        "two-source equality must bind the declared columns in input order"
    );
    bencher.bench_local(|| {
        fixtures::repeat(size, || {
            planner.plan_candidates(
                (hint::black_box(&condition), &functions).into(),
                2.into(),
                &symbols,
            )
        });
    });
}
