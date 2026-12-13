//! Plan conversions used by load contract tests.
use instrumentation::Instruments;
/// Bind node and prefix conversion to the same format and recorder.
#[must_use = "keep the configured graph"]
pub(in crate::outbound::load) fn prepared_snapshots<I>(
    kit: I,
) -> impl ryo_operators::PreparedSnapshots + Clone + Send + Sync
where
    I: Instruments,
{
    let steps = ryo_operators::StepSnapshotService::new(kit.clone());
    let patterns = ryo_operators::PatternSnapshotService::new(kit.clone());
    let prefixes = ryo_operators::PrefixSnapshotService::new(steps.clone(), patterns, kit.clone());
    ryo_operators::PreparedSnapshotService::new(steps, prefixes, kit)
}
