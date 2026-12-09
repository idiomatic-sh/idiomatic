//! Borrowed `WorkerFile` handle and internal unpacked parts for `TypedReader::visit` delivery.

use crate::scan::concepts::crossing_origins::types::SinkEvent;
use crate::scan::concepts::file_visit::types::{FileDemand, ScanScratch};
use crate::scan::concepts::outcomes::types::FileAnswers;
use crate::scan::types::ScanFile;
use core::fmt;
use ryo_table::{TableError, Tables};

/// Erased cross-file sink callback type used inside [`WorkerFile`].
// ignore: idiomatic.arch/no-dyn-trait - opaque WorkerFile<'a, 's, S, L, H, P> in engine/api.txt erases CrossFileSink under forbid(unsafe_code)
pub(crate) type SinkCallback<'a, S> =
    &'a mut dyn FnMut(SinkEvent<'_, '_, S>) -> Result<(), TableError>;

/// Borrows one file delivery's arguments and worker state until the language visit returns.
pub struct WorkerFile<'a, 's, S, L, H, P>(WorkerFileParts<'a, 's, S, L, H, P>)
where
    S: Tables;

/// Unpacked parts of [`WorkerFile`] used by `WorkerFile::visit_with`.
pub(crate) struct WorkerFileParts<'a, 's, S, L, H, P>
where
    S: Tables,
{
    /// File request being scanned.
    pub file: ScanFile<'a, P>,
    /// Pre-resolved file demand computed once by `Scan::scan`.
    pub demand: FileDemand,
    /// Active worker scratch.
    pub scratch: &'a mut ScanScratch<'s, S, L, H>,
    /// Destination outcomes buffer.
    pub findings: &'a mut FileAnswers<S>,
    /// Erased sink callback.
    pub sink: SinkCallback<'a, S>,
}

impl<'a, 's, S, L, H, P> From<WorkerFileParts<'a, 's, S, L, H, P>>
    for WorkerFile<'a, 's, S, L, H, P>
where
    S: Tables,
{
    fn from(parts: WorkerFileParts<'a, 's, S, L, H, P>) -> Self {
        Self(parts)
    }
}

impl<'a, 's, S, L, H, P> From<WorkerFile<'a, 's, S, L, H, P>>
    for WorkerFileParts<'a, 's, S, L, H, P>
where
    S: Tables,
{
    fn from(worker_file: WorkerFile<'a, 's, S, L, H, P>) -> Self {
        worker_file.0
    }
}

impl<S, L, H, P> fmt::Debug for WorkerFile<'_, '_, S, L, H, P>
where
    S: Tables,
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct(stringify!(WorkerFile))
            .field(stringify!(file), &self.0.file)
            .finish_non_exhaustive()
    }
}
