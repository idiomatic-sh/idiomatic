//! Program snapshot factory shared across unit tests, integration tests, and replays.
use super::{catalog, plan};
use instrumentation::Instruments;
use ryo_programs::program_snapshot::interface::ProgramSnapshotServicePort;
use ryo_programs::selection::interface::SelectionServicePort as _;

/// Assembles the program snapshot service bound to `kit`.
pub(crate) fn program_snapshots<I>(
    kit: I,
) -> impl ProgramSnapshotServicePort<Instruments = I> + Send + Sync + Clone
where
    I: Instruments,
{
    let plans = plan::plan_snapshots(kit.clone());
    let words = catalog::dictionaries(kit.clone());
    ryo_programs::factory::new(kit.clone(), move || {
        ryo_programs::program_snapshot::factory::new(plans, words, kit)
    })
    .snapshots()
}
