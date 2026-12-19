//! Borrowed `WorkerFile` handle for `TypedReader::visit` delivery.
use crate::file_visit::types::FileDemand;
use crate::scan::types::ScanFile;

/// Borrows one file delivery's arguments and worker state until the language visit returns.
pub(crate) struct WorkerFile<'a, F> {
    /// File request being scanned.
    pub(crate) file: &'a ScanFile<'a>,
    /// Pre-resolved file demand borrowed directly from the worker's interned selection cache.
    pub(crate) demand: &'a FileDemand,
    /// Destination outcomes buffer.
    pub(crate) findings: &'a mut F,
}
