//! Bind immutable file queries to the worker’s selected dependencies.
use super::{interface::TreeLookupServicePort, service::TreeLookupService};
/// One lookup service can read any completed file.
pub(crate) fn new(
    instruments: impl instrumentation::Instruments,
    indexes: impl ryo_table::row_lookup::interface::RowLookupServicePort + 'static,
    numbering: impl crate::numbering::interface::NumberingServicePort,
    text: impl crate::tree_text::interface::TreeTextServicePort,
) -> impl TreeLookupServicePort {
    TreeLookupService::new(instruments, indexes, numbering, text)
}
