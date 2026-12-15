//! Bind a reader to shared packed storage.
use super::interface::PackedReaderServicePort;
use super::service::PackedReaderService;
use crate::tables::concepts::packed_table::types::PackedTable;
use instrumentation::Instruments;
use ryo_table::stored_read::interface::StoredReadServicePort;

/// Open a view by cloning only the shared handles.
pub(crate) fn new<I>(
    block: &PackedTable,
    kit: &I,
) -> impl PackedReaderServicePort + StoredReadServicePort + use<I>
where
    I: Instruments,
{
    PackedReaderService::new(block, kit)
}
