//! Active delivery conversation with a language reader.
use crate::scan::concepts::evaluation::types::WorkerFile;
use crate::scan::concepts::outcomes::types::ScanResult;
use ryo_table::table::types::Count;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;

/// Consume at most one file loan, recording duplicate callbacks for the enclosing visit.
pub(super) struct VisitConsumer<'a, 's, Eval, I, S, L, H, P, O, X>
where
    S: Tables,
{
    /// Recorder bound to the lent fact source.
    pub(super) instruments: &'a I,
    /// Borrowed per-file evaluation service.
    pub(super) eval: &'a Eval,
    /// The reader's first delivery takes exclusive ownership of the active worker.
    pub(super) worker: Option<WorkerFile<'a, 's, S, L, H, P, O, I, X>>,
    /// Number of files delivered by the reader during this visit.
    pub(super) delivered: Count,
    /// Evaluation result captured on delivery.
    pub(super) result: Option<ScanResult>,
}
