//! Construct the component behind its contract.
use super::types::SharedOperators;
use super::{interface::EvaluateServicePort, service::EvaluateService};
use crate::cross_file::concepts::{
    framing::interface::FramingServicePort, last_reader::interface::LastReaderServicePort,
    readiness::interface::ReadinessServicePort, repeats::interface::RepeatsServicePort,
};
use crate::cross_file::interface::RuleBudgetServicePort;
use crate::scan::concepts::completeness::service::CompletenessService;
use instrumentation::Instruments;
use ryo_operators::OperatorCatalog;
use ryo_operators::Run;
use ryo_table::tables::interface::TablesServicePort as StoreFactory;
use ryo_tree::locate::interface::LocateServicePort as Locate;

/// Bind the selected collaborators for cross-file evaluation.
pub(crate) fn new<F, Frame, Readers, Validation, Reuse, Op, R, L, B, I, T, D>(
    services: super::types::EvaluationServices<F, Frame, Readers, Validation, Reuse>,
    completeness: CompletenessService<R, SharedOperators<Op>>,
    locate: L,
    budget: B,
    instruments: I,
    dictionaries: D,
    trees: T,
) -> impl EvaluateServicePort<F, L, I>
where
    F: StoreFactory + Send + Sync,
    Frame: FramingServicePort<I>,
    Readers: LastReaderServicePort,
    Validation: ReadinessServicePort,
    Reuse: RepeatsServicePort,
    Op: OperatorCatalog + Send + Sync,
    R: Run<F::Store> + Send + Sync,
    L: Locate + Clone + Send + Sync,
    B: RuleBudgetServicePort,
    D: ryo_symbols::intern::interface::InternServicePort<Instruments = I>,
    T: ryo_tree::trees::interface::TreesServicePort,
    I: Instruments + Clone,
{
    EvaluateService::new(
        services,
        completeness,
        locate,
        budget,
        instruments,
        dictionaries,
        trees,
    )
}
