//! Borrowed `WorkerFile` handle for `TypedReader::visit` delivery.

use crate::scan::concepts::crossing_origins::types::SinkCallback;
use crate::scan::concepts::evaluation::service::EvaluationService;
use crate::scan::concepts::file_visit::types::{FileDemand, ScanScratch};
use crate::scan::concepts::outcomes::types::{FileAnswers, ScanResult};
use crate::scan::types::ScanFile;
use core::fmt;
use ryo_table::{Count, Tables};

/// Borrows one file delivery's arguments and worker state until the language visit returns.
pub struct WorkerFile<'a, 's, S, L, H, P, O>
where
    S: Tables,
{
    /// File request being scanned.
    pub(crate) file: ScanFile<'a, P, O>,
    /// Pre-resolved file demand borrowed directly from the worker's interned selection cache.
    pub(crate) demand: &'a FileDemand,
    /// Active worker scratch.
    pub(crate) scratch: &'a mut ScanScratch<'s, S, L, H>,
    /// Destination outcomes buffer.
    pub(crate) findings: &'a mut FileAnswers<S>,
    /// Erased sink callback.
    pub(crate) sink: SinkCallback<'a, S>,
}

impl<S, L, H, P, O> fmt::Debug for WorkerFile<'_, '_, S, L, H, P, O>
where
    S: Tables,
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct(stringify!(WorkerFile))
            .field(stringify!(file), &self.file)
            .finish_non_exhaustive()
    }
}

/// Concrete `NumberedConsumer` driving `EvaluationService::evaluate_file_body` inside a
/// `TypedReader::visit` lend.
pub(super) struct VisitConsumer<'a, 's, Pass, Runner, Op, I, S, L, H, P, O>
where
    S: Tables,
{
    /// Recorder bound to the lent fact source.
    pub(super) instruments: &'a I,
    /// Borrowed per-file evaluation service.
    pub(super) eval: &'a EvaluationService<Pass, Runner, Op, L, I>,
    /// File request being scanned.
    pub(super) file: &'a ScanFile<'a, P, O>,
    /// Resolved file demand.
    pub(super) demand: &'a FileDemand,
    /// Borrowed worker scratch.
    pub(super) scratch: &'a mut ScanScratch<'s, S, L, H>,
    /// Destination findings buffer.
    pub(super) findings: &'a mut FileAnswers<S>,
    /// Erased cross-file sink callback.
    pub(super) sink: SinkCallback<'a, S>,
    /// Number of files delivered by the reader during this visit.
    pub(super) delivered: Count,
    /// Evaluation result captured on delivery.
    pub(super) result: Option<ScanResult>,
}
