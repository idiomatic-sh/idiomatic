//! Bind a reader to shared packed storage.
use super::interface::PackedReaderServicePort;
use crate::tables::concepts::packed_table::types::PackedTable;
use instrumentation::Instruments;

/// Open a view by cloning only the shared handles.
pub(crate) fn new<I>(
    block: &PackedTable,
    kit: &I,
) -> impl PackedReaderServicePort + ryo_table::stored_read::interface::StoredReadServicePort + use<I>
where
    I: Instruments,
{
    super::service::PackedReaderService::new(block, kit)
}
