//! Bind tree storage and lookup buffers to one worker.
use super::{interface::TreeReadServicePort, service::TreeReadService};
use ryo_table::row_lookup::interface::RowLookupServicePort;
/// A fresh tree with its own staging and offset index storage.
pub(crate) fn new(
    instruments: impl instrumentation::Instruments,
    indexes: impl RowLookupServicePort + 'static,
    numbering: impl crate::numbering::interface::NumberingServicePort,
    text: impl crate::tree_text::interface::TreeTextServicePort,
    publication: impl crate::tree_write::interface::TreeWriteServicePort,
) -> impl TreeReadServicePort {
    TreeReadService::new(instruments, indexes, numbering, text, publication)
}
