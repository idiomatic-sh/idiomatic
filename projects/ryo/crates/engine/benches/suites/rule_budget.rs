//! Check the policy in a captured single-request run and verify its full joined answer.
use super::cross_file::{CrossFileReplay, CrossFileWorkers, cross_file_workers};
use crate::corpus::check_ops;
use instrumentation::Off;
use ryo_engine::cross_file::interface::RuleBudgetServicePort;
use ryo_operators::prefix::interface::PrefixServicePort;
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
        impl PrefixServicePort + use<>,
        impl RuleBudgetServicePort + use<>,
    > {
        cross_file_workers(kit.at_point("cross_file.budget.check"))
    }
}

impl<D, O, T, A, Prefix, B>
    ReplayCase<RecordingKit, CrossFileWorkers<ComponentKit, D, O, T, A, Prefix, B>>
    for RuleBudgetReplay
where
    D: Words<Instruments = ComponentKit>,
    O: Words<Instruments = Off>,
    T: TreesServicePort,
    A: TableServicePort + 'static,
    Prefix: PrefixServicePort + 'static,
    B: RuleBudgetServicePort + 'static,
{
    const OPERATION: OperationId = OperationId::new("engine.cross_file.budget.check");
    type Prepared = <CrossFileReplay<1> as ReplayCase<
        ComponentKit,
        CrossFileWorkers<ComponentKit, D, O, T, A, Prefix, B>,
    >>::Prepared;
    type Expected = <CrossFileReplay<1> as ReplayCase<
        ComponentKit,
        CrossFileWorkers<ComponentKit, D, O, T, A, Prefix, B>,
    >>::Expected;
    type Output<'a>
        = <CrossFileReplay<1> as ReplayCase<
        ComponentKit,
        CrossFileWorkers<ComponentKit, D, O, T, A, Prefix, B>,
    >>::Output<'a>
    where
        Self::Prepared: 'a;

    fn prepare(
        capture: &Capture,
        kit: CrossFileWorkers<ComponentKit, D, O, T, A, Prefix, B>,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        check_ops(
            capture,
            <Self as ReplayCase<
                RecordingKit,
                CrossFileWorkers<ComponentKit, D, O, T, A, Prefix, B>,
            >>::OPERATION,
            1,
        )?;
        <CrossFileReplay<1> as ReplayCase<
            ComponentKit,
            CrossFileWorkers<ComponentKit, D, O, T, A, Prefix, B>,
        >>::prepare(capture, kit)
    }

    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        <CrossFileReplay<1> as ReplayCase<
            ComponentKit,
            CrossFileWorkers<ComponentKit, D, O, T, A, Prefix, B>,
        >>::run(state)
    }

    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        <CrossFileReplay<1> as ReplayCase<
            ComponentKit,
            CrossFileWorkers<ComponentKit, D, O, T, A, Prefix, B>,
        >>::verify(expected, actual, checks);
    }
}
