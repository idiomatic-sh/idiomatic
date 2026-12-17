//! Bind the worker's standard-library projection to its name and syntax policies.
use super::interface::StandardLibraryServicePort;
use super::service::StandardLibraryService;
use crate::domain::model_names::interface::NameBatchServicePort;
use crate::domain::name_facts::interface::NameFactsServicePort;
use crate::domain::node::interface::NodeServicePort;
use ryo_language::Instruments;
/// Use the same configured policies to classify and emit import rows.
pub(crate) fn new(
    spelling: impl NameBatchServicePort,
    nodes: impl NodeServicePort + Send + Sync + 'static,
    instruments: impl Instruments,
    names: impl NameFactsServicePort + Send + Sync + 'static,
) -> impl StandardLibraryServicePort + Send + Sync + 'static {
    StandardLibraryService::new(spelling, nodes, instruments, names)
}
