//! Borrowed `WorkerFile` handle for `TypedReader::visit` delivery.
use crate::scan::concepts::evaluation::service::EvaluationService;
use crate::scan::concepts::file_visit::types::{FileDemand, ScanScratch};
use crate::scan::concepts::outcomes::types::{FileAnswers, ScanResult};
use crate::scan::types::ScanFile;
use core::fmt::{Debug, Formatter, Result as FmtResult};
use instrumentation::Instruments;
use ryo_table::table::types::Count;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;

/// Borrows one file delivery's arguments and worker state until the language visit returns.
pub(crate) struct WorkerFile<'a, 's, S, L, H, P, O, I, X>
where
    S: Tables,
{
    /// File request being scanned.
    pub(crate) file: ScanFile<'a, P, O>,
    /// Pre-resolved file demand borrowed directly from the worker's interned selection cache.
    pub(crate) demand: &'a FileDemand,
    /// Active worker scratch.
    pub(crate) scratch: &'a mut ScanScratch<'s, S, L, H, (), I>,
    /// Destination outcomes buffer.
    pub(crate) findings: &'a mut FileAnswers<S>,
    /// Cross-file sink for this delivery.
    pub(crate) sink: &'a mut X,
}

impl<S, L, H, P, O, I, X> Debug for WorkerFile<'_, '_, S, L, H, P, O, I, X>
where
    I: Instruments,
    S: Tables,
{
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.debug_struct(stringify!(WorkerFile))
            .field(stringify!(file), &self.file)
            .finish_non_exhaustive()
    }
}

/// Concrete `NumberedConsumer` driving `EvaluationService::evaluate_file_body` inside a
/// `TypedReader::visit` lend.
pub(super) struct VisitConsumer<'a, 's, Pass, Nodes, I, S, L, H, P, O, X, D, Tab, Lookup>
where
    S: Tables,
{
    /// Recorder bound to the lent fact source.
    pub(super) instruments: &'a I,
    /// Borrowed per-file evaluation service.
    pub(super) eval: &'a EvaluationService<Pass, Nodes, I, D, Tab, Lookup>,
    /// File request being scanned.
    pub(super) file: &'a ScanFile<'a, P, O>,
    /// Resolved file demand.
    pub(super) demand: &'a FileDemand,
    /// Borrowed worker scratch.
    pub(super) scratch: &'a mut ScanScratch<'s, S, L, H, (), I>,
    /// Destination findings buffer.
    pub(super) findings: &'a mut FileAnswers<S>,
    /// Cross-file sink for this delivery.
    pub(super) sink: &'a mut X,
    /// Number of files delivered by the reader during this visit.
    pub(super) delivered: Count,
    /// Evaluation result captured on delivery.
    pub(super) result: Option<ScanResult>,
}
