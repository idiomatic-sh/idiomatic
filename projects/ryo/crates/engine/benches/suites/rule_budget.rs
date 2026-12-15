//! Check the policy in a captured single-request run and verify its full joined answer.
use super::cross_file::{CrossFileReplay, CrossFileWorkers, cross_file_workers};
use crate::corpus::check_ops;
use instrumentation::Off;
use ryo_engine::cross_file::interface::RuleBudgetServicePort;
use ryo_replay::{
    Capture, ComponentKit, OperationId, OracleChecks, Preparation, RecordingKit, ReplayCase,
    ReplayError,
};
use ryo_symbols::intern::interface::InternServicePort as Words;
use ryo_table::table::interface::TableServicePort;
use ryo_tree::trees::interface::TreesServicePort;

/// Time the one policy check while retaining the cross-file oracle.
pub(crate) struct RuleBudgetReplay;

impl RuleBudgetReplay {
    /// Give the budget the same recorder as its coordinator.
    pub(crate) fn bind(
        kit: &RecordingKit,
    ) -> CrossFileWorkers<
        ComponentKit,
        impl Words<Instruments = ComponentKit> + use<>,
        impl Words<Instruments = Off> + use<>,
        impl TreesServicePort + use<>,
        impl TableServicePort + 'static + use<>,
        impl RuleBudgetServicePort + use<>,
    > {
        cross_file_workers(kit.at_point("cross_file.budget.check"))
    }
}

impl<D, O, T, A, B> ReplayCase<RecordingKit, CrossFileWorkers<ComponentKit, D, O, T, A, B>>
    for RuleBudgetReplay
where
    D: Words<Instruments = ComponentKit>,
    O: Words<Instruments = Off>,
    T: TreesServicePort,
    A: TableServicePort + 'static,
    B: RuleBudgetServicePort + 'static,
{
    const OPERATION: OperationId = OperationId::new("engine.cross_file.budget.check");
    type Prepared = <CrossFileReplay<1> as ReplayCase<
        ComponentKit,
        CrossFileWorkers<ComponentKit, D, O, T, A, B>,
    >>::Prepared;
    type Expected = <CrossFileReplay<1> as ReplayCase<
        ComponentKit,
        CrossFileWorkers<ComponentKit, D, O, T, A, B>,
    >>::Expected;
    type Output<'a>
        = <CrossFileReplay<1> as ReplayCase<
        ComponentKit,
        CrossFileWorkers<ComponentKit, D, O, T, A, B>,
    >>::Output<'a>
    where
        Self::Prepared: 'a;

    fn prepare(
        capture: &Capture,
        kit: CrossFileWorkers<ComponentKit, D, O, T, A, B>,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        check_ops(
            capture,
            <Self as ReplayCase<RecordingKit, CrossFileWorkers<ComponentKit, D, O, T, A, B>>>::OPERATION,
            1,
        )?;
        <CrossFileReplay<1> as ReplayCase<
            ComponentKit,
            CrossFileWorkers<ComponentKit, D, O, T, A, B>,
        >>::prepare(capture, kit)
    }

    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        <CrossFileReplay<1> as ReplayCase<
            ComponentKit,
            CrossFileWorkers<ComponentKit, D, O, T, A, B>,
        >>::run(state)
    }

    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        <CrossFileReplay<1> as ReplayCase<
            ComponentKit,
            CrossFileWorkers<ComponentKit, D, O, T, A, B>,
        >>::verify(expected, actual, checks);
    }
}
