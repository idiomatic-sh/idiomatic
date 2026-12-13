//! Static `WholeFileOpeners` and `WholeFileWorker` ports for typed per-language file visits.

use super::types::WorkerFile;
use crate::scan::concepts::crossing_origins::interface::ProjectTables;
use crate::scan::concepts::file_relations::interface::HostTables;
use crate::scan::concepts::outcomes::types::ScanResult;
use ryo_language::{FileProject, LanguageNumber};
use ryo_table::Tables;
use ryo_tree::Locate;

/// Opens a static per-worker language reader for a claimed language ordinal.
pub trait WholeFileOpeners<S, L, H, P, C>
where
    S: Tables,
    L: Locate,
    H: HostTables,
    P: ProjectTables<Self::Instruments>,
{
    /// Kit selected for this worker and its typed reader.
    type Instruments: instrumentation::Instruments;
    /// Concrete per-worker reader handle retaining its typed walk state across files.
    type Worker<'s>: WholeFileWorker<S, L, H, P, Instruments = Self::Instruments> + 's
    where
        Self: 's,
        C: 's;

    /// Opens one worker for claimed language `number`, borrowing `scan` for delivery callbacks.
    fn open<'s>(&'s self, number: LanguageNumber, scan: &'s C) -> Self::Worker<'s>;
}

/// Dispatches one file delivery into the worker's retained `TypedReader`.
pub trait WholeFileWorker<S, L, H, P>
where
    S: Tables,
    L: Locate,
    H: HostTables,
    P: ProjectTables<Self::Instruments>,
{
    /// Kit selected for this worker and its typed reader.
    type Instruments: instrumentation::Instruments;
    /// Consumes `file` by invoking `Scan::visit_file` with this worker's typed reader.
    fn scan<O>(&mut self, file: WorkerFile<'_, '_, S, L, H, P, O, Self::Instruments>) -> ScanResult
    where
        O: FileProject;
}
