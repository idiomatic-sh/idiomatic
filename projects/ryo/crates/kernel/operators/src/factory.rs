//! Forward the caller-selected components to the worker.
use crate::prefix::interface::PrefixServicePort;
use crate::snapshot::interface::SnapshotServicePort;
use crate::worker::interface::WorkerServicePort;
use instrumentation::Instruments;

/// Forward both lazy constructors. The worker passes its recorder to the selected constructor.
///
/// ```compile_fail,E0061
/// let _ = ryo_operators::factory::new(instrumentation::Off);
/// ```
#[must_use = "select the worker operation"]
pub fn new<I, C, P, S, F>(recorder: I, codec: C, prefix: P) -> impl WorkerServicePort
where
    I: Instruments,
    C: FnOnce(I) -> S,
    P: FnOnce(I) -> F,
    S: SnapshotServicePort + Clone + Send + Sync,
    F: PrefixServicePort,
{
    crate::worker::factory::new(recorder, codec, prefix)
}
