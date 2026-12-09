//! Price and verify actual relational row kernels.
use crate::{builder, tables::TestTable};
use instrumentation::Instruments;
use ryo_operators::{self as op, NodeTable};
use ryo_replay::{Capture, OperationId, OracleChecks, Preparation, ReplayCase, ReplayError};

/// Run one complete captured invocation and verify its independent row answer.
pub(crate) struct ProjectReplay;
impl<I: Instruments> ReplayCase<I> for ProjectReplay {
    const OPERATION: OperationId = OperationId::new("project");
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
        crate::suites::prepare(capture, kit, true, <Self as ReplayCase<I>>::OPERATION)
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
/// Exercise the operation selected by the catalog through Run with warm file-local storage.
pub(crate) fn measure(bencher: divan::Bencher<'_, '_>, size: u32, kind: op::OperatorName) {
    let mut work = crate::suites::checked(
        crate::test_operations::workload(kind, size, instrumentation::Off),
        "registered kernel binds",
    );
    let check = crate::suites::checked(builder::execute(&mut work), "registered kernel executes");
    assert!(
        !matches!(check, NodeTable::Absent),
        "registered kernel produced no result"
    );
    drop(check);
    op::run::service::ended(&mut work.worker);
    bencher.bench_local(|| {
        let rows = crate::suites::checked(builder::execute(&mut work), "checked kernel executes");
        drop(std::hint::black_box(rows));
        op::run::service::ended(&mut work.worker);
    });
}
