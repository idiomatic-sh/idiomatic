//! Construct the input policy shared by screening and execution.
use super::interface::FileInputsServicePort;
use super::service::FileInputsService;
use crate::scan::concepts::file_relations::interface::FileRelationsServicePort;
use instrumentation::Instruments;
use ryo_tree::tree_lookup::interface::TreeLookupServicePort;
/// Select syntax and word translation at the worker boundary.
pub fn new<R, L, I>(
    relations: R,
    lookup: L,
    instruments: I,
) -> impl FileInputsServicePort<Relations = R, Lookup = L> + Clone
where
    R: FileRelationsServicePort + Clone,
    L: TreeLookupServicePort,
    I: Instruments,
{
    FileInputsService::new(relations, lookup, instruments)
}
