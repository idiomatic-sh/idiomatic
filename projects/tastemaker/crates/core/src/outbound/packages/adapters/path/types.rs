//! The types of the path packages adapter: plain data, public fields and derives, with no constructor and no inherent impl.

use std::path::PathBuf;

use crate::outbound::packages::types::HeldFiles;
use tastemaker_values::domain::packages::types::PackageRoot;

/// Monotonic sequence number for synthetic held-package roots.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct HeldNumber(pub u64);

/// Held in-memory packages and their FIFO eviction state, protected by one mutex.
#[derive(Debug, Default)]
pub(crate) struct HeldState {
    /// Packages currently held in memory, keyed by their synthetic directory root.
    pub entries: std::collections::BTreeMap<PackageRoot, HeldFiles>,
    /// Insertion order for FIFO eviction once `HELD_PACKAGES` is reached.
    pub order: std::collections::VecDeque<PackageRoot>,
    /// Next synthetic directory number.
    pub next: HeldNumber,
}

/// The packages the run made that the adapter holds in memory, by the directory each is read at.
#[derive(Debug, Default)]
pub(crate) struct HeldPackages(pub std::sync::Mutex<HeldState>);

/// A package path resolved and verified to remain canonically beneath its package root.
#[derive(Debug)]
pub(super) struct ContainedPath {
    /// Canonicalized root directory of the package.
    pub root: PathBuf,
    /// Canonicalized target path inside `root`.
    pub target: PathBuf,
}
