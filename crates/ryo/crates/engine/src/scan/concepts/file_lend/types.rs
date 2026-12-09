//! Borrowed `WorkerFile` handle and internal unpacked parts for `TypedReader::visit` delivery.

use crate::scan::concepts::crossing_origins::types::SinkEvent;
use crate::scan::concepts::file_visit::types::{FileDemand, ScanScratch};
use crate::scan::concepts::outcomes::types::FileAnswers;
use crate::scan::types::ScanFile;
use core::fmt;
use ryo_table::{TableError, Tables};
use ryo_tree::Locate;

/// Erased cross-file sink callback type used inside [`WorkerFile`].
pub(crate) type SinkCallback<'a, S> =
    &'a mut dyn FnMut(SinkEvent<'_, '_, S>) -> Result<(), TableError>;

/// Borrows one file delivery's arguments and worker state until the language visit returns.
pub struct WorkerFile<'a, 's, S, L, H, P>
where
    S: Tables,
    L: Locate,
{
    /// File request being scanned.
    file: ScanFile<'a, P>,
    /// Pre-resolved file demand computed once by `Scan::scan`.
    demand: FileDemand,
    /// Active worker scratch borrowed separately from the worker entry.
    scratch: &'a mut ScanScratch<'s, S, L, H>,
    /// Destination outcomes buffer for this file.
    findings: &'a mut FileAnswers<S>,
    /// Erased sink callback forwarding carry, frontier, notes, and manifest calls.
    sink: SinkCallback<'a, S>,
}

/// Unpacked parts of [`WorkerFile`] used by `WorkerFile::visit_with`.
pub(crate) struct WorkerFileParts<'a, 's, S, L, H, P>
where
    S: Tables,
    L: Locate,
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

impl<'a, 's, S, L, H, P> WorkerFile<'a, 's, S, L, H, P>
where
    S: Tables,
    L: Locate,
{
    /// Constructs a [`WorkerFile`] for dispatch to a language worker.
    pub(crate) fn from_parts(parts: WorkerFileParts<'a, 's, S, L, H, P>) -> Self {
        let WorkerFileParts {
            file,
            demand,
            scratch,
            findings,
            sink,
        } = parts;
        Self {
            file,
            demand,
            scratch,
            findings,
            sink,
        }
    }

    /// Consumes the [`WorkerFile`] into its borrowed parts for `visit_with`.
    pub(crate) fn into_parts(self) -> WorkerFileParts<'a, 's, S, L, H, P> {
        WorkerFileParts {
            file: self.file,
            demand: self.demand,
            scratch: self.scratch,
            findings: self.findings,
            sink: self.sink,
        }
    }
}

impl<S, L, H, P> fmt::Debug for WorkerFile<'_, '_, S, L, H, P>
where
    S: Tables,
    L: Locate,
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct(stringify!(WorkerFile))
            .field(stringify!(file), &self.file)
            .finish_non_exhaustive()
    }
}
