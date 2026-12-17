//! Construct the input policy shared by screening and execution.
use super::interface::FileInputsServicePort;
use super::service::FileInputsService;
use crate::scan::concepts::file_relations::interface::FileRelationsServicePort;
use instrumentation::Instruments;
use ryo_tree::tree_lookup::interface::TreeLookupServicePort;
/// Select syntax and word translation at the worker boundary.
pub fn new<R: FileRelationsServicePort + Clone, L: TreeLookupServicePort, I: Instruments>(
    relations: R,
    lookup: L,
    instruments: I,
) -> impl FileInputsServicePort<Relations = R, Lookup = L> + Clone {
    FileInputsService::new(relations, lookup, instruments)
}
