//! Price and verify actual relational row kernels.
use crate::{builder, tables::TestTable};
use instrumentation::Instruments;
use ryo_operators::{self as op, NodeTable};
use ryo_replay::{Capture, OperationId, OracleChecks, Preparation, ReplayCase, ReplayError};

/// Pass-through wrapper exercising the `Kernels::kernel` trait boundary directly in benches.
#[derive(Clone, Debug)]
struct DirectKernel<K>(K);
impl<K: op::KernelPrepare> op::KernelPrepare for DirectKernel<K> {
    fn prepare(
        &self,
        program: &op::PreparedProgram,
        node: op::PlanNodeId,
        inputs: &[&ryo_table::Shape],
        kind_words: &[ryo_table::CellWord],
        symbols: &mut impl ryo_symbols::Intern,
    ) -> Result<op::kernels::types::PreparedStep, op::OperatorFault> {
        self.0.prepare(program, node, inputs, kind_words, symbols)
    }
}
impl<S: ryo_table::Tables, K: op::Kernels<S>> op::Kernels<S> for DirectKernel<K> {
    fn kernel<N, T, M, P, R>(
        &self,
        step: &op::kernels::types::PreparedStep,
        run: &mut op::kernels::types::KernelRun<'_, op::RunService<N, T, M>, S, P, R>,
    ) -> Result<(), op::OperatorFault>
    where
        N: op::Kernels<S>,
        T: op::stops::interface::Stops<S>,
        M: Instruments,
        P: op::PlanInputs<S>,
        R: op::Resources,
    {
        self.0.kernel(step, run)
    }
}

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
    let wrapped = op::RunService::new(
        DirectKernel(builder::kernels(instrumentation::Off)),
        op::StopsService::new(instrumentation::Off),
        instrumentation::Off,
    );
    crate::suites::checked(
        op::Run::run(
            &wrapped,
            &work.plan,
            work.node,
            &mut work.worker,
            &mut work.input,
            &mut work.context,
        ),
        "wrapped kernel executes",
    );
    op::run::service::ended(&mut work.worker);
    bencher.bench_local(|| {
        let rows = crate::suites::checked(builder::execute(&mut work), "checked kernel executes");
        drop(std::hint::black_box(rows));
        op::run::service::ended(&mut work.worker);
    });
}
