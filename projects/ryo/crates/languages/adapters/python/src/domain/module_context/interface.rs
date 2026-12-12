//! The `module_context` concept's interface.

use super::types::{Basenames, Markers, ModuleDecision};
use ryo_language::ProjectInventoryCompleteness;
use std::{
    collections::BTreeSet,
    path::{Path, PathBuf},
};

/// The `module_context` concept interface.
pub(crate) trait ModuleContext {
    /// Raw names are separate from dotted qualified identity; no absolute path is exposed.
    fn basenames<'a>(&self, file: &'a Path) -> Option<Basenames<'a>>;

    /// Resolve an absolute disk source using only supplied marker observations, bounded at `root`
    /// so markers above the repository root are never inspected.
    fn disk(&self, root: &Path, file: &Path, markers: &Markers) -> ModuleDecision;

    /// Resolves source ancestry using a supplied project inventory.
    type Inventory<I: ryo_language::Instruments>: InventoryContext;

    /// Bind the shared project kit before processing source files.
    fn inventory<I>(&self, instruments: I) -> Self::Inventory<I>
    where
        I: ryo_language::Instruments;

    /// A normalized absolute path expressed from the normalized absolute run root, as the `/`-separated text a file path is recorded in.
    fn relative_to(&self, root: &Path, path: &Path) -> Option<PathBuf>;
}

/// Resolve a single source in a supplied inventory without probing the filesystem.
pub(crate) trait InventoryContext {
    /// Given inventories never name their root directory and never permit external lookup.
    /// When `completeness` is `Partial`, an unlisted marker yields `Unknown` rather than `Absent`.
    fn given(
        &self,
        file: &Path,
        files: &BTreeSet<PathBuf>,
        completeness: ProjectInventoryCompleteness,
    ) -> ModuleDecision;
}
