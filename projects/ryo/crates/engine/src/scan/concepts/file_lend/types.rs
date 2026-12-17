//! Borrowed `WorkerFile` handle for `TypedReader::visit` delivery.
use crate::scan::concepts::file_visit::types::FileDemand;
use crate::scan::types::FileAnswers;
use crate::scan::types::ScanFile;

use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;

/// Borrows one file delivery's arguments and worker state until the language visit returns.
pub(crate) struct WorkerFile<'a, S>
where
    S: Tables,
{
    /// File request being scanned.
    pub(crate) file: &'a ScanFile<'a>,
    /// Pre-resolved file demand borrowed directly from the worker's interned selection cache.
    pub(crate) demand: &'a FileDemand,
    /// Destination outcomes buffer.
    pub(crate) findings: &'a mut FileAnswers<S>,
}
