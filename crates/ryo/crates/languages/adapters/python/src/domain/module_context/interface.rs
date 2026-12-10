//! The `module_context` concept's interface.

use super::types::{Basenames, Markers, ModuleDecision};
use std::{
    collections::BTreeSet,
    path::{Path, PathBuf},
};

/// The `module_context` concept interface.
pub(crate) trait ModuleContext {
    /// Raw names are separate from dotted qualified identity; no absolute path is exposed.
    fn basenames<'a>(&self, file: &'a Path) -> Option<Basenames<'a>>;

    /// Resolve an absolute disk source using only supplied marker observations.
    fn disk(&self, file: &Path, markers: &Markers) -> ModuleDecision;

    /// Given inventories never name their root directory and never permit external lookup.
    fn given(&self, file: &Path, files: &BTreeSet<PathBuf>) -> ModuleDecision;

    /// A normalized absolute path expressed from the normalized absolute run root, as the `/`-separated text a file path is recorded in.
    fn relative_to(&self, root: &Path, path: &Path) -> Option<PathBuf>;
}
