//! The types of the path packages adapter: plain data, public fields and derives, with no constructor and no inherent impl.

use std::path::PathBuf;

use crate::outbound::packages::types::HeldFiles;
use tastemaker_values::domain::packages::types::PackageRoot;

/// The packages the run made that the adapter holds in memory, by the directory each is read at.
#[derive(Debug, Default)]
pub(crate) struct HeldPackages(
    pub std::sync::Mutex<std::collections::BTreeMap<PackageRoot, HeldFiles>>,
);

/// A package path resolved and verified to remain canonically beneath its package root.
#[derive(Debug)]
pub(super) struct ContainedPath {
    /// Canonicalized root directory of the package.
    pub root: PathBuf,
    /// Canonicalized target path inside `root`.
    pub target: PathBuf,
}
