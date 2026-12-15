//! Construct the component behind its contract.
use super::types::SharedOperators;
use super::{interface::EvaluateServicePort, service::EvaluateService};
use crate::cross_file::interface::RuleBudgetServicePort;
use crate::scan::concepts::completeness::service::CompletenessService;
use instrumentation::Instruments;
use ryo_operators::OperatorCatalog;
use ryo_operators::Run;
use ryo_relations::catalog::interface::Catalog;
use ryo_table::tables::interface::TablesServicePort as StoreFactory;
use ryo_tree::locate::interface::LocateServicePort as Locate;
use std::sync::Arc;
/// Bind the selected collaborators for cross-file evaluation.
pub(crate) fn new<F, Cat, Op, R, L, B, I, T, D>(
    super::types::EvaluationSources {
        stores,
        catalog,
        operators,
    }: super::types::EvaluationSources<F, Cat, Op>,
    runner: R,
    locate: L,
    budget: B,
    instruments: I,
    dictionaries: D,
    trees: T,
) -> impl EvaluateServicePort<F, L, I>
where
    F: StoreFactory + Send + Sync,
    Cat: Catalog + Send + Sync,
    Op: OperatorCatalog + Send + Sync,
    R: Run<F::Store> + Send + Sync,
    L: Locate + Clone + Send + Sync,
    B: RuleBudgetServicePort,
    D: ryo_symbols::intern::interface::InternServicePort<Instruments = I>,
    T: ryo_tree::trees::interface::TreesServicePort,
    I: Instruments + Clone,
{
    let completeness = CompletenessService::new(runner, SharedOperators(Arc::clone(&operators)));
    let framing = crate::cross_file::concepts::framing::factory::new(
        Arc::clone(&catalog),
        Arc::clone(&operators),
        dictionaries.clone(),
        instruments.clone(),
    );
    let readiness =
        crate::cross_file::concepts::readiness::factory::new(Arc::clone(&catalog), operators);
    let last_reader = crate::cross_file::concepts::last_reader::factory::new(instruments.clone());
    let repeats = crate::cross_file::concepts::repeats::factory::new(catalog, instruments.clone());
    EvaluateService::new(
        super::types::EvaluationServices {
            stores,
            framing,
            last_reader,
            readiness,
            repeats,
        },
        completeness,
        locate,
        budget,
        instruments,
        dictionaries,
        trees,
    )
}
