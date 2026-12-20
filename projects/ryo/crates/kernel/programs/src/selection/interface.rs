//! Consume a caller-selected constructor exactly once.
use crate::bind::interface::BindServicePort;
use crate::load::interface::LoadServicePort;
use crate::program_snapshot::interface::ProgramSnapshotServicePort;
/// Nominal port marker for program components selectable through [`SelectionServicePort`].
pub trait SelectedServicePort {}
/// The constructed type determines the available operation.
pub trait SelectionServicePort {
    /// Component built by this selection.
    type Output: SelectedServicePort;
    /// Build the parser, admission and assembly pipeline.
    fn loader(self) -> Self::Output
    where
        Self::Output: LoadServicePort;
    /// Build the binding owner for the selected language.
    fn binder(self) -> Self::Output
    where
        Self::Output: BindServicePort;
    /// Use the selected plan codec for snapshot write and restore.
    fn snapshots(self) -> Self::Output
    where
        Self::Output: ProgramSnapshotServicePort;
}
