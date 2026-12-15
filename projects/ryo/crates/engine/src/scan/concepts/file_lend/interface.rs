//! Per-language readers retained by a scan worker.
use super::types::WorkerFile;
use crate::scan::concepts::crossing_origins::interface::ProjectTables;
use crate::scan::concepts::file_relations::interface::HostTables;
use crate::scan::concepts::file_visit::types::{FileDemand, ScanScratch};
use crate::scan::concepts::outcomes::types::{FileAnswers, ScanResult};
use crate::scan::interface::CrossFileSink;
use crate::scan::types::ScanFile;
use instrumentation::Instruments;
use ryo_language::{FileProject, LanguageNumber, TypedReader};
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;
use ryo_tree::locate::interface::LocateServicePort as Locate;

/// Opens the registered language reader for a claimed language ordinal.
pub trait WholeFileOpeners {
    /// Kit selected for this worker and its typed reader.
    type Instruments: Instruments;
    /// A reader retaining its typed walk state across files.
    type Reader<'s>: TypedReader + 's
    where
        Self: 's;

    /// Opens one reader for the claimed language.
    fn open(&self, number: LanguageNumber) -> Self::Reader<'_>;
}

/// Worker behavior supplied to the scan factory.
pub(crate) trait FileLendServicePort<S: Tables, I: Instruments>: Send + Sync {
    /// Evaluates one file on the no-lend path (unclaimed, unavailable, or inactive language).
    fn evaluate_no_lend<L, H, P, O>(
        &self,
        file: &ScanFile<'_, P, O>,
        demand: &FileDemand,
        scratch: &mut ScanScratch<'_, S, L, H, (), I>,
        findings: &mut FileAnswers<S>,
        sink: &mut impl CrossFileSink<S, I>,
    ) -> ScanResult
    where
        L: Locate,
        P: ProjectTables<I>,
        O: FileProject;
    /// Drives one claimed [`WorkerFile`] through the worker's retained [`TypedReader`].
    fn visit_with_reader<L, H, P, O, R>(
        &self,
        worker_file: WorkerFile<'_, '_, S, L, H, P, O, I, impl CrossFileSink<S, I>>,
        reader: &mut R,
    ) -> ScanResult
    where
        L: Locate,
        H: HostTables,
        P: ProjectTables<I>,
        O: FileProject,
        R: TypedReader;
}
