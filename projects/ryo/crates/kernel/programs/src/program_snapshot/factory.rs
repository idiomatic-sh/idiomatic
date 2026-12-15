//! Configure both directions of the program snapshot format.
use super::{interface::ProgramSnapshotServicePort, service::ProgramSnapshotService};
/// Preserve the caller's selected plan format and symbol service.
pub(crate) fn new<I>(
    plans: impl ryo_operators::SnapshotServicePort + Clone + Send + Sync,
    dictionaries: impl ryo_symbols::intern::interface::InternServicePort,
    instruments: I,
) -> impl ProgramSnapshotServicePort<Instruments = I> + Clone + Send + Sync
where
    I: instrumentation::Instruments,
{
    ProgramSnapshotService::new(plans, dictionaries, instruments)
}
