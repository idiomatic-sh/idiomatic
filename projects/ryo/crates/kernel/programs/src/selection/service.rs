//! Measure construction of the chosen graph.
use super::interface::{SelectedServicePort, SelectionServicePort};
use crate::bind::interface::BindServicePort;
use crate::load::interface::LoadServicePort;
use crate::program_snapshot::interface::ProgramSnapshotServicePort;
use instrumentation::Instruments;
/// A constructor consumed once by its matching operation.
pub(super) struct SelectionService<I, F> {
    /// Recorder for the chosen graph.
    kit: I,
    /// Constructor selected by the caller.
    build: F,
}
impl<I: Instruments, F> SelectionService<I, F> {
    /// Retain the constructor without creating a service yet.
    pub(super) fn new(kit: I, build: F) -> Self {
        Self { kit, build }
    }
}
impl<I: Instruments, F: FnOnce() -> T, T: SelectedServicePort> SelectionServicePort
    for SelectionService<I, F>
{
    type Output = T;
    fn loader(self) -> T
    where
        T: LoadServicePort,
    {
        self.kit
            .measure(super::constants::LOADER.into(), self.build)
    }
    fn binder(self) -> T
    where
        T: BindServicePort,
    {
        self.kit
            .measure(super::constants::BINDER.into(), self.build)
    }
    fn snapshots(self) -> T
    where
        T: ProgramSnapshotServicePort,
    {
        self.kit
            .measure(super::constants::SNAPSHOTS.into(), self.build)
    }
}
