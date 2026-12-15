//! Construct the component behind its contract.
use super::interface::EvaluateServicePort;
use super::service::EvaluateService;
use super::types::{EvaluationServices, SharedOperators};
use crate::cross_file::concepts::framing::interface::FramingServicePort;
use crate::cross_file::concepts::last_reader::interface::LastReaderServicePort;
use crate::cross_file::concepts::readiness::interface::ReadinessServicePort;
use crate::cross_file::concepts::repeats::interface::RepeatsServicePort;
use crate::cross_file::interface::RuleBudgetServicePort;
use crate::scan::concepts::completeness::service::CompletenessService;
use instrumentation::Instruments;
use ryo_operators::{OperatorCatalog, Run};
use ryo_symbols::intern::interface::InternServicePort;
use ryo_table::tables::interface::TablesServicePort as StoreFactory;
use ryo_tree::locate::interface::LocateServicePort as Locate;
use ryo_tree::trees::interface::TreesServicePort;

/// Bind the selected collaborators for cross-file evaluation.
pub(crate) fn new<F, Frame, Readers, Validation, Reuse, Op, R, L, B, I, T, D>(
    services: EvaluationServices<F, Frame, Readers, Validation, Reuse>,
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
    D: InternServicePort<Instruments = I>,
    T: TreesServicePort,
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
