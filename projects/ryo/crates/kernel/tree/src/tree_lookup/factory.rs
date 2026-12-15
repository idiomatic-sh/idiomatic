//! Bind immutable file queries to the worker’s selected dependencies.
use super::interface::TreeLookupServicePort;
use super::service::TreeLookupService;
use crate::numbering::interface::NumberingServicePort;
use crate::tree_text::interface::TreeTextServicePort;
use instrumentation::Instruments;
use ryo_table::row_lookup::interface::RowLookupServicePort;
/// One lookup service can read any completed file.
pub(crate) fn new(
    instruments: impl Instruments,
    indexes: impl RowLookupServicePort + 'static,
    numbering: impl NumberingServicePort,
    text: impl TreeTextServicePort,
) -> impl TreeLookupServicePort {
    TreeLookupService::new(instruments, indexes, numbering, text)
}
