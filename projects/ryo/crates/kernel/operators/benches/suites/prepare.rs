//! Prepare shared typed nodes over immutable source shapes.
use divan::Bencher;
use instrumentation::Off;
use ryo_operators::{self as ops, KernelPrepare as _, Prepare as _};
use std::hint::black_box;

/// Construct the planner with the supplied kernels.
pub(crate) fn prepare_new(bencher: Bencher<'_, '_>, size: u32) {
    let kernels = crate::builder::kernels(Off);
    bencher.bench_local(|| {
        crate::suites::repeat(size, || {
            ops::PrepareService::new(black_box(kernels.clone()), Off)
        });
    });
}
/// Construct the kernel service with its comparison service.
pub(crate) fn kernels_new(bencher: Bencher<'_, '_>, size: u32) {
    let compare = ops::CompareService::new(Off);
    bencher.bench_local(|| {
        crate::suites::repeat(size, || {
            ops::KernelsService::new(black_box(compare.clone()), Off)
        });
    });
}
/// Install a preparation replacement for projection.
pub(crate) fn kernels_with(bencher: Bencher<'_, '_>, size: u32) {
    let kernels = crate::builder::kernels(Off);
    bencher.bench_local(|| {
        crate::suites::repeat(size, || {
            black_box(kernels.clone()).with(ops::OperatorName::Project, kernels.clone())
        });
    });
}
/// Install union preparation after an existing replacement.
pub(crate) fn swapped_with(bencher: Bencher<'_, '_>, size: u32) {
    let kernels = crate::builder::kernels(Off);
    let swapped = kernels
        .clone()
        .with(ops::OperatorName::Project, kernels.clone());
    bencher.bench_local(|| {
        crate::suites::repeat(size, || {
            ops::kernels::service::with(
                black_box(swapped.clone()),
                ops::OperatorName::Union,
                kernels.clone(),
            )
        });
    });
}
/// Prepare one graph containing the specified number of projection nodes.
pub(crate) fn prepare_program(bencher: Bencher<'_, '_>, size: u32) {
    let kernels = crate::builder::kernels(Off);
    let service = ops::PrepareService::new(kernels, Off);
    let call = ops::OperatorCall::Project(ops::ProjectArguments {
        from: 0.into(),
        columns: vec!["node".to_owned().into()],
    });
    let sources = [ops::PlanInput::Relation(0.into())];
    let mut graph = ops::prepare::service::logical_program();
    ops::prepare::service::input(&mut graph, sources[0], crate::test_operations::schema());
    for _ in 0..size {
        let _node = ops::prepare::service::node(
            &mut graph,
            ops::LogicalNode {
                call: &call,
                inputs: ops::PlanInputList(&sources),
                scope: ops::StepScope::PerFile,
            },
        );
    }
    let mut dictionary =
        ryo_symbols::intern::service::layer(&ryo_symbols::FrozenDictionary::default());
    bencher.bench_local(|| {
        crate::suites::checked(
            service.prepare(black_box(&graph), &[], &mut dictionary),
            "registered graph prepares",
        )
    });
}
/// Bind a single prepared projection repeatedly.
pub(crate) fn kernel_prepare(bencher: Bencher<'_, '_>, size: u32) {
    let kernels = crate::builder::kernels(Off);
    let service = ops::PrepareService::new(kernels.clone(), Off);
    let schema = crate::test_operations::schema();
    let call = ops::OperatorCall::Project(ops::ProjectArguments {
        from: 0.into(),
        columns: vec!["node".to_owned().into()],
    });
    let sources = [ops::PlanInput::Relation(0.into())];
    let mut graph = ops::prepare::service::logical_program();
    ops::prepare::service::input(&mut graph, sources[0], schema.clone());
    let id = ops::prepare::service::node(
        &mut graph,
        ops::LogicalNode {
            call: &call,
            inputs: ops::PlanInputList(&sources),
            scope: ops::StepScope::PerFile,
        },
    );
    let mut dictionary =
        ryo_symbols::intern::service::layer(&ryo_symbols::FrozenDictionary::default());
    let program = crate::suites::checked(
        service.prepare(&graph, &[], &mut dictionary),
        "projection prepares",
    );
    bencher.bench_local(|| {
        crate::suites::repeat(size, || {
            crate::suites::checked(
                kernels.prepare(black_box(&program), id, &[&schema], &[], &mut dictionary),
                "kernel binds",
            )
        });
    });
}

use instrumentation::Instruments;
use ryo_replay::{Capture, OperationId, OracleChecks, Preparation, ReplayCase, ReplayError};

/// Bind the two original input layouts and check the union output independently.
pub(crate) struct PrepareReplay;
impl<I: Instruments> ReplayCase<I> for PrepareReplay {
    const OPERATION: OperationId = OperationId::new("prepare-union");
    type Prepared = (
        ops::PrepareService<ops::KernelsService<ops::CompareService<I>, I>, I>,
        ops::OperatorCall,
        Vec<ryo_table::Shape>,
        ryo_symbols::Dictionary,
    );
    type Expected = crate::suites::Oracle;
    type Output<'a>
        = Result<ryo_table::Shape, ops::OperatorFault>
    where
        Self::Prepared: 'a;
    fn prepare(
        capture: &Capture,
        kit: I,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let data = crate::suites::invocation(capture, false, <Self as ReplayCase<I>>::OPERATION)?;
        let service = ops::PrepareService::new(crate::builder::kernels(kit.clone()), kit);
        let dictionary =
            ryo_symbols::intern::service::layer(&ryo_symbols::FrozenDictionary::default());
        Ok(Preparation {
            prepared: (service, data.call, data.shapes, dictionary),
            expected: data.oracle,
        })
    }
    fn run((service, call, shapes, symbols): &mut Self::Prepared) -> Self::Output<'_> {
        let mut logical = ops::prepare::service::logical_program();
        let sources = shapes
            .iter()
            .enumerate()
            .map(|(i, shape)| {
                let source = ops::PlanInput::Supplied(i.into());
                ops::prepare::service::input(&mut logical, source, shape.clone());
                source
            })
            .collect::<Vec<_>>();
        let node = ops::prepare::service::node(
            &mut logical,
            ops::LogicalNode {
                call,
                inputs: ops::PlanInputList(&sources),
                scope: ops::StepScope::PerFile,
            },
        );
        service
            .prepare(&logical, &[], symbols)
            .map(|plan| ops::prepare::service::shape(&plan, node).clone())
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        crate::suites::verify_shape(expected, actual, checks);
    }
}

/// Captured call and production point selected for binding.
pub(crate) trait BindingTarget {
    /// Independently selectable operation.
    const OPERATION: OperationId;
    /// Entry recorded by the owning planner.
    const POINT: &'static str;
    /// Reconstruct the logical call and its historical table answer.
    fn invocation(capture: &Capture) -> Result<crate::suites::Invocation, ReplayError>;
}
/// Decode the captured project invocation and its independent row answer.
fn projection(
    capture: &Capture,
    operation: OperationId,
) -> Result<crate::suites::Invocation, ReplayError> {
    crate::suites::invocation(capture, true, operation)
}
/// Give each preparation entry its own operation, source point and invocation decoder.
macro_rules! target {
    ($case:ident,$op:literal,$point:literal,$restore:path) => {
        #[doc=concat!("Binding target for ",$op,".")]
        pub(crate) struct $case;
        impl BindingTarget for $case {
            const OPERATION: OperationId = OperationId::new($op);
            const POINT: &'static str = $point;
            fn invocation(capture: &Capture) -> Result<crate::suites::Invocation, ReplayError> {
                $restore(capture, Self::OPERATION)
            }
        }
    };
}
target!(
    Graph,
    "prepare.graph",
    "ryo_operators::prepare::concepts::binding::service::build_graph",
    projection
);
target!(
    Project,
    "kernel.bind-project",
    "operators.prepare.project",
    projection
);
target!(
    Selection,
    "kernel.plan-select",
    "ryo_operators::kernels::concepts::select::service::build_selection",
    crate::kernels::band_invocation
);
target!(
    Multiplicity,
    "kernel.multiplicity",
    "ryo_operators::kernels::concepts::select_uniqueness::service::select_multiplicity",
    crate::kernels::band_invocation
);
target!(
    Candidates,
    "kernel.plan-candidates",
    "ryo_operators::operator_catalog::concepts::select_execution::service::plan_candidates",
    crate::kernels::band_invocation
);

target!(
    Expressions,
    "compare.bind-select",
    "ryo_operators::compare::concepts::binding::service::bind_select_step",
    crate::kernels::band_invocation
);

/// Measure one preparation service and execute the resulting graph to check the recipe.
pub(crate) struct BindingReplay<T>(std::marker::PhantomData<T>);
impl<T: BindingTarget> ReplayCase<ryo_replay::RecordingKit> for BindingReplay<T> {
    const OPERATION: OperationId = T::OPERATION;
    type Prepared = (
        ops::OperatorCall,
        Vec<ryo_table::Shape>,
        Vec<crate::tables::TestTable>,
        ryo_replay::ComponentKit,
    );
    type Expected = crate::suites::Oracle;
    type Output<'a> = Result<ops::NodeTable<crate::tables::TestTable>, ops::OperatorFault>;
    fn prepare(
        capture: &Capture,
        kit: ryo_replay::RecordingKit,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let data = T::invocation(capture)?;
        let observer = kit.at_point(T::POINT);
        Ok(Preparation {
            prepared: (data.call, data.shapes, data.tables, observer),
            expected: data.oracle,
        })
    }
    fn run((call, shapes, tables, kit): &mut Self::Prepared) -> Self::Output<'_> {
        let sources = (0..shapes.len()).map(|ordinal| ops::PlanInput::Supplied(ordinal.into()));
        let mut work = crate::builder::restore(call, sources, shapes, tables.clone(), kit.clone())?;
        crate::builder::execute(&mut work)
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        crate::suites::verify(expected, actual, checks);
    }
}
