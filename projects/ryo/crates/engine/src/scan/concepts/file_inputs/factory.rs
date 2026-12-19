//! Construct the input policy shared by screening and execution.
use super::interface::FileInputsServicePort;
use super::service::FileInputsService;
use crate::demand::interface::DemandServicePort;
use crate::scan::concepts::file_relations::interface::FileRelationsServicePort;
use instrumentation::Instruments;
use ryo_tree::tree_lookup::interface::TreeLookupServicePort;
/// Select syntax and word translation at the worker boundary.
pub fn new<R, L, D, I>(
    relations: R,
    lookup: L,
    demands: D,
    instruments: I,
) -> impl FileInputsServicePort<Relations = R, Lookup = L, Instruments = I> + Clone
where
    R: FileRelationsServicePort + Clone,
    L: TreeLookupServicePort,
    D: DemandServicePort + Clone,
    I: Instruments,
{
    FileInputsService::new(relations, lookup, demands, instruments)
}
