//! Check selected kernel recipes and the planner stages that consume them.
use crate::fixtures;
use crate::fixtures::Oracle;
use instrumentation::{Instruments as _, Off};
use ops::compare::types::PlanExpression;
use ops::kernel_prepare::interface::OperatorShapeServicePort;
use ops::operands::types::StepInputs;
use ops::operator_catalog::collections::operators::interface::OperatorBindings;
use ops::operator_catalog::types::OperatorItems;
use ops::operator_catalog::types::{SelectArguments, SelectedRecipe};
use ops::prepare::concepts::binding::interface::BindingServicePort;
use ops::prepare::concepts::demands::interface::DemandsServicePort;
use ops::prepare::concepts::logical_program::interface::LogicalProgramServicePort;
use ops::prepare::concepts::stop_meta::interface::StopMetaServicePort;
use ops::prepare::concepts::subgraph::interface::SubgraphServicePort;
use ops::prepare::interface::PrepareServicePort;
use ops::prepare::types::{LogicalProgram, PreparedProgram, StepScope};
use ops::prepare::types::{StepSummary, StepTest};
use ops::steps::types::PlanNodeId;
use rustc_hash::FxHashMap;
use ryo_operators as ops;
use ryo_operators::kernel_prepare::interface::KernelPrepareServicePort;
use ryo_operators::{
    operator_catalog::errors::OperatorFault, operator_catalog::types::OperatorCall,
};
use ryo_replay::{
    Capture, OperationId, OracleChecks, Preparation, RecordingKit, ReplayCase, ReplayError,
};
use ryo_symbols::intern::interface::InternServicePort as _;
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
impl OperatorBindings<OperatorCall> for Stage<OperatorItems> {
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
    let kernels = crate::builder::configured_kernels(
        Stage(OperatorItems, kit.clone()),
        ops::compare::concepts::binding::factory::new(Off, words.clone()),
        Off,
        ops::kernels::concepts::select::factory::new(Off),
        ops::kernels::concepts::select_uniqueness::factory::new(Off),
        crate::builder::execution(Off, words.clone()),
    );
    let planner = ops::prepare::factory::new(
        kernels,
        Stage(
            ops::prepare::concepts::binding::factory::new(
                crate::builder::relation_catalog(Off),
                Off,
            ),
            kit.clone(),
        ),
        Stage(
            ops::prepare::concepts::demands::factory::new(words.clone(), Off),
            kit.clone(),
        ),
        Stage(
            ops::prepare::concepts::stop_meta::factory::new(Off),
            kit.clone(),
        ),
        Stage(ops::prepare::concepts::subgraph::factory::new(Off), kit),
        crate::builder::prefix_compiler(words, Off),
        Off,
    );
    (
        planner,
        ops::prepare::concepts::logical_program::factory::new(Off),
        dictionary,
    )
}
impl<T: BindingServicePort> BindingServicePort for Stage<T> {
    fn build_graph(
        &self,
        shapes: &impl OperatorShapeServicePort<OperatorCall>,
        demands: &impl DemandsServicePort,
        logical: &LogicalProgram<'_>,
        symbols: &mut Dictionary,
    ) -> Result<PreparedProgram, OperatorFault> {
        self.1
            .measure_result("operators.plan.build_graph".into(), || {
                self.0.build_graph(shapes, demands, logical, symbols)
            })
    }
}
impl<T: DemandsServicePort> DemandsServicePort for Stage<T> {
    fn collect_demands(
        &self,
        graph: &mut PreparedProgram,
        logical: &LogicalProgram<'_>,
        admission_faults: &FxHashMap<PlanNodeId, OperatorFault>,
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
        output: &mut Vec<StepTest>,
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
