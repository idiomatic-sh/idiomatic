//! Construct the component behind its contract.

use super::{interface::FramingServicePort, service::FramingService};
use instrumentation::Instruments;
use ryo_operators::OperatorCatalog;
use ryo_relations::catalog::interface::Catalog;
use std::sync::Arc;
/// Bind the selected collaborators for cross-file evaluation.
pub(crate) fn new<Cat, Op, I, D>(
    catalog: Arc<Cat>,
    operators: Arc<Op>,
    dictionaries: D,
    instruments: I,
) -> impl FramingServicePort<I>
where
    D: ryo_symbols::intern::interface::InternServicePort,
    Cat: Catalog + Send + Sync,
    Op: OperatorCatalog + Send + Sync,
    I: Instruments + Clone,
{
    let joined = crate::cross_file::concepts::joined::factory::new(
        Arc::clone(&catalog),
        dictionaries.clone(),
        instruments.clone(),
    );
    let readiness =
        crate::cross_file::concepts::readiness::factory::new(Arc::clone(&catalog), operators);
    let last_reader = crate::cross_file::concepts::last_reader::factory::new(instruments.clone());
    FramingService::new(
        catalog,
        joined,
        readiness,
        last_reader,
        dictionaries,
        instruments,
    )
}
