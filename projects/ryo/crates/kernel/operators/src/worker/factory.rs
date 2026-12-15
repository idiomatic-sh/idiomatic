//! Construct the worker behind its contract.
use super::interface::WorkerServicePort;
use super::service::WorkerService;
use crate::prefix::interface::PrefixServicePort;
use crate::prepare::concepts::snapshot::interface::SnapshotServicePort;
use instrumentation::Instruments;

/// Retain the caller’s lazy constructors and worker recorder.
pub(crate) fn new<I, C, P, S, F>(kit: I, codec: C, prefix: P) -> impl WorkerServicePort
where
    I: Instruments,
    C: FnOnce(I) -> S,
    P: FnOnce(I) -> F,
    S: SnapshotServicePort + Clone + Send + Sync,
    F: PrefixServicePort,
{
    WorkerService::new(kit, codec, prefix)
}
