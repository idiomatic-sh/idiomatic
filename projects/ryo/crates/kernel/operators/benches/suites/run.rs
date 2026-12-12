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

/// Restore the materialized inputs of one bound projection or union and isolate its item.
pub(crate) struct BoundItemReplay<const PROJECT: bool>;
impl<const PROJECT: bool> ReplayCase<ryo_replay::RecordingKit> for BoundItemReplay<PROJECT> {
    const OPERATION: OperationId = OperationId::new(if PROJECT {
        "item.project"
    } else {
        "item.union"
    });
    type Prepared = builder::Work<ryo_replay::ComponentKit>;
    type Expected = crate::suites::Oracle;
    type Output<'a> = Result<NodeTable<TestTable>, op::OperatorFault>;
    fn prepare(
        capture: &Capture,
        kit: ryo_replay::RecordingKit,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        crate::suites::prepare(capture, kit.component(), PROJECT, Self::OPERATION)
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

/// Reuse the aggregate case's restored inputs and independent output oracle while timing only its item.
pub(crate) trait PhysicalItem: ReplayCase<ryo_replay::ComponentKit> {
    /// Individually runnable operation for the private owning source.
    const ITEM: OperationId;
}
impl PhysicalItem for crate::kernels::CaptureReplay {
    const ITEM: OperationId = OperationId::new("item.capture");
}
impl PhysicalItem for crate::kernels::AntijoinReplay {
    const ITEM: OperationId = OperationId::new("item.antijoin");
}

/// Run the measured production body below the regular kernel dispatch.
pub(crate) struct IsolatedReplay<T>(std::marker::PhantomData<T>);
impl<T: PhysicalItem> ReplayCase<ryo_replay::RecordingKit> for IsolatedReplay<T> {
    const OPERATION: OperationId = T::ITEM;
    type Prepared = T::Prepared;
    type Expected = T::Expected;
    type Output<'a>
        = T::Output<'a>
    where
        Self::Prepared: 'a;
    fn prepare(
        capture: &Capture,
        kit: ryo_replay::RecordingKit,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        T::prepare(capture, kit.component())
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        T::run(state)
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        T::verify(expected, actual, checks);
    }
}
