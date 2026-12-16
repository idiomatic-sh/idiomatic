//! Bind a predicate and its probe policy to the selected input readers.
use super::interface::CandidateCursorServicePort;
use super::schema::BoundScan;
use super::service::CandidateCursorService;
use instrumentation::Instruments;
use ryo_table::table_read::interface::TableReadServicePort as TableRead;

/// Retain the caller's source cursors and any borrowed postings for this scan.
pub(crate) fn new<'a, I, S>(
    kit: &I,
    scan: BoundScan<'a, '_, S>,
) -> impl CandidateCursorServicePort + 'a + use<'a, I, S>
where
    I: Instruments,
    S: TableRead,
{
    CandidateCursorService::new(kit, scan)
}
