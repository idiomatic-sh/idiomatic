//! Construct the component behind its contract.
use super::interface::EvaluateServicePort;
use super::service::EvaluateService;
use super::types::EvaluationServices;
use crate::answers::interface::AnswersServicePort;
use crate::completeness::interface::CompletenessServicePort;
use crate::completeness::types::CompletenessParts;
use crate::cross_file::concepts::framing::interface::FramingServicePort;
use crate::cross_file::concepts::last_reader::interface::LastReaderServicePort;
use crate::cross_file::concepts::readiness::interface::ReadinessServicePort;
use crate::cross_file::concepts::repeats::interface::RepeatsServicePort;
use crate::rule_budget::interface::RuleBudgetServicePort;
use instrumentation::Instruments;
use ryo_operators::operator_catalog::interface::OperatorCatalogServicePort as OperatorCatalog;
use ryo_operators::run::interface::RunServicePort;
use ryo_symbols::intern::interface::InternServicePort;
use ryo_table::tables::interface::TablesServicePort as StoreFactory;
use ryo_tree::locate::interface::LocateServicePort as Locate;
use ryo_tree::trees::interface::TreesServicePort;
use std::ops::Deref;

/// Bind the selected collaborators for cross-file evaluation.
pub fn new<Answers, F, Frame, Readers, Validation, Reuse, R, W, Policy, Op, A, L, B, I, T, D>(
    services: EvaluationServices<F, Frame, Readers, Validation, Reuse, Answers>,
    completeness: CompletenessParts<R, Policy, A>,
    locate: L,
    budget: B,
    instruments: I,
    dictionaries: D,
    trees: T,
) -> impl EvaluateServicePort<F, Locate = L, Kit = I>
where
    F: StoreFactory + Send + Sync,
    Answers: AnswersServicePort + Send + Sync,
    Frame: FramingServicePort<I>,
    Readers: LastReaderServicePort,
    Validation: ReadinessServicePort,
    Reuse: RepeatsServicePort,
    Policy: CompletenessServicePort + Send + Sync,
    Op: OperatorCatalog,
    A: Deref<Target = Op> + Send + Sync,
    R: Fn(F::Store) -> W + Send + Sync,
    W: RunServicePort<F::Store>,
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
