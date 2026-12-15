//! Consume the recorder and the selected component constructor once.
use super::interface::WorkerServicePort;
use crate::prefix::interface::PrefixServicePort;
use crate::prepare::concepts::snapshot::interface::SnapshotServicePort;
use instrumentation::Instruments;
/// Only the selected worker component is built.
pub(super) struct WorkerService<I, C, P> {
    /// Caller-owned measurement policy.
    kit: I,
    /// Plan codec constructor.
    codec: C,
    /// Syntax constructor with its bound lookup.
    prefix: P,
}
impl<I, C, P> WorkerService<I, C, P>
where
    I: Instruments,
{
    /// Capture both choices once at the edge.
    pub(super) const fn new(kit: I, codec: C, prefix: P) -> Self {
        Self { kit, codec, prefix }
    }
}
impl<I, C, P, S, F> WorkerServicePort for WorkerService<I, C, P>
where
    I: Instruments,
    C: FnOnce(I) -> S,
    P: FnOnce(I) -> F,
    S: SnapshotServicePort + Clone + Send + Sync,
    F: PrefixServicePort,
{
    fn snapshots(self) -> impl SnapshotServicePort + Clone + Send + Sync {
        self.kit.clone().measure(
            concat!(module_path!(), stringify!(::), stringify!(snapshots)).into(),
            || (self.codec)(self.kit),
        )
    }
    fn prefix(self) -> impl PrefixServicePort {
        self.kit.clone().measure(
            concat!(module_path!(), stringify!(::), stringify!(prefix)).into(),
            || (self.prefix)(self.kit),
        )
    }
}
