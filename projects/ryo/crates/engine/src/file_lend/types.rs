//! Borrowed `WorkerFile` handle and private session states for `TypedReader::visit` delivery.
use crate::file_visit::types::FileDemand;
use crate::scan::types::{ScanFile, ScanResult};
use ryo_table::table::types::Count;

/// Borrows one file delivery's arguments and worker state until the language visit returns.
pub(crate) struct WorkerFile<'a, F> {
    /// File request being scanned.
    pub(crate) file: &'a ScanFile<'a>,
    /// Pre-resolved file demand borrowed directly from the worker's interned selection cache.
    pub(crate) demand: &'a FileDemand,
    /// Destination outcomes buffer.
    pub(crate) findings: &'a mut F,
}

/// Active state of a no-lend evaluation session.
pub(super) struct NoLendState<'a, P, B, X, Pr, O> {
    /// Retained evaluation and fact policies.
    pub(super) policies: &'a P,
    /// Worker scratch borrowed for the duration of the session.
    pub(super) scratch: &'a mut B,
    /// Cross-file crossing sink borrowed for the duration of the session.
    pub(super) sink: &'a mut X,
    /// Project table providers for this scan.
    pub(super) projects: &'a [Pr],
    /// File-project policy for this scan.
    pub(super) file_project: &'a O,
}

/// Active state of a reader-backed file-lend session.
pub(super) struct ReaderLendState<'a, P, I, B, X, R, Pr, O> {
    /// Retained evaluation, fact, and symbol policies.
    pub(super) policies: &'a P,
    /// Measurement adapter borrowed from the owning service.
    pub(super) instruments: &'a I,
    /// Worker scratch borrowed for the duration of the visit.
    pub(super) scratch: &'a mut B,
    /// Cross-file crossing sink borrowed for the duration of the visit.
    pub(super) sink: &'a mut X,
    /// Language reader driving `TypedReader::visit`.
    pub(super) reader: &'a mut R,
    /// Project table providers for this scan.
    pub(super) projects: &'a [Pr],
    /// File-project policy for this scan.
    pub(super) file_project: &'a O,
}

/// Borrowed evaluation inputs held until `ConsumeServicePort::consume` receives the lent file.
pub(super) struct PendingDelivery<'a, E, B, X, Pr, O> {
    /// Selected evaluation policy.
    pub(super) eval: &'a E,
    /// Worker scratch borrowed for the visit.
    pub(super) scratch: &'a mut B,
    /// Cross-file crossing sink borrowed for the visit.
    pub(super) sink: &'a mut X,
    /// Project table providers for this scan.
    pub(super) projects: &'a [Pr],
    /// File-project policy for this scan.
    pub(super) file_project: &'a O,
}

/// Tracks delivery separately from the parser's final success or failure.
pub(super) struct DeliveryState<'a, E, A, B, X, Pr, O, F> {
    /// Active fact-access policy borrowed for numbered delivery.
    pub(super) access: &'a A,
    /// Evaluation inputs consumed on the first delivery.
    pub(super) delivery: Option<PendingDelivery<'a, E, B, X, Pr, O>>,
    /// Runtime inputs and destination for this file.
    pub(super) input: WorkerFile<'a, F>,
    /// The parser must deliver precisely once.
    pub(super) delivered: Count,
    /// First answer, accepted only after the visit succeeds.
    pub(super) result: Option<ScanResult>,
}

/// Pairs an active delivery consumer with the deferred per-file facts model.
pub(super) struct DeliverySession<'a, C, F> {
    /// Consumer retaining delivery counters and evaluation state.
    pub(super) consumer: &'a mut C,
    /// Deferred per-file facts offered during delivery.
    pub(super) facts: &'a mut F,
}
