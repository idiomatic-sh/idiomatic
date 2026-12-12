//! Construct a worker driver with its installed kernel and stop services.
use instrumentation::Off;
/// Construct the complete file worker driver.
pub(crate) fn run_new(bencher: divan::Bencher<'_, '_>, size: u32) {
    let kernels = builder::kernels(Off);
    let stops = ryo_operators::StopsService::new(Off);
    bencher.bench_local(|| {
        crate::suites::repeat(size, || {
            ryo_operators::RunService::new(
                std::hint::black_box(kernels.clone()),
                stops.clone(),
                Off,
            )
        });
    });
}

/// Evaluate the actual projected file rows and release the previous frame.
pub(crate) fn run_project(bencher: divan::Bencher<'_, '_>, size: u32) {
    crate::kernels::measure(bencher, size, ryo_operators::OperatorName::Project);
}
/// Cover the excluded-file seam on two actual input partitions.
pub(crate) fn run_as_of_excluding(bencher: divan::Bencher<'_, '_>, size: u32) {
    use ryo_operators::{self as ops, Run as _};
    let mut work = crate::suites::checked(
        crate::test_operations::workload(ops::OperatorName::AsOf, size, Off),
        "as-of operands bind",
    );
    bencher.bench_local(|| {
        crate::suites::checked(
            work.driver.as_of_excluding(
                &work.plan,
                work.node,
                &[1.into()],
                &mut work.worker,
                &mut work.input,
                &mut work.context,
            ),
            "excluded-file as-of",
        );
        drop(std::hint::black_box(ops::run::service::table(
            &work.worker,
            work.node,
        )));
        ops::run::service::ended(&mut work.worker);
    });
}

use crate::{builder, tables::TestTable};
use instrumentation::Instruments;
use ryo_operators::{self as op, NodeTable};
use ryo_replay::{Capture, OperationId, OracleChecks, Preparation, ReplayCase, ReplayError};

/// Run one complete captured invocation and verify its independent row answer.
pub(crate) struct UnionReplay;
impl<I: Instruments> ReplayCase<I> for UnionReplay {
    const OPERATION: OperationId = OperationId::new("union");
    type Prepared = builder::Work<I>;
    type Expected = crate::suites::Oracle;
    type Output<'a>
        = Result<NodeTable<TestTable>, op::OperatorFault>
    where
        Self::Prepared: 'a;
    fn prepare(
        capture: &Capture,
        kit: I,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        crate::suites::prepare(capture, kit, false, <Self as ReplayCase<I>>::OPERATION)
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        builder::execute(state)
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        crate::suites::verify(expected, actual, checks);
    }
}

/// Isolate only the private bound union operation; preparation restores supplied materialized inputs.
pub(crate) struct UnionItemReplay;
impl ReplayCase<ryo_replay::RecordingKit> for UnionItemReplay {
    const OPERATION: OperationId = OperationId::new("item.union");
    type Prepared = builder::Work<ryo_replay::ComponentKit>;
    type Expected = crate::suites::Oracle;
    type Output<'a> = Result<NodeTable<TestTable>, op::OperatorFault>;
    fn prepare(
        capture: &Capture,
        kit: ryo_replay::RecordingKit,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        crate::suites::prepare(capture, kit.component(), false, Self::OPERATION)
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        builder::execute(state)
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        crate::suites::verify(expected, actual, checks);
    }
}
