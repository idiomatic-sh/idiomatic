//! Configure both directions of the program snapshot format.
use super::interface::ProgramSnapshotServicePort;
use super::service::ProgramSnapshotService;
use crate::selection::interface::SelectedServicePort;
use instrumentation::Instruments;
use ryo_operators::snapshot::interface::SnapshotServicePort;
use ryo_symbols::intern::interface::InternServicePort;

/// Preserve the caller's selected plan format and symbol service.
pub fn new<I>(
    plans: impl SnapshotServicePort + Clone + Send + Sync,
    dictionaries: impl InternServicePort,
    instruments: I,
) -> impl ProgramSnapshotServicePort<Instruments = I> + SelectedServicePort + Clone + Send + Sync
where
    I: Instruments,
{
    ProgramSnapshotService::new(plans, dictionaries, instruments)
}
