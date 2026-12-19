//! Typed inputs and outcomes for release-specific module membership.

use crate::domain::qualification::types::{PythonMajor, PythonMinor};
/// Selected Python release, independent of the host interpreter.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct TargetVersion {
    /// Python major version number.
    pub major: PythonMajor,
    /// Python minor version number.
    pub minor: PythonMinor,
}

/// Absolute imported path; the first component names the module to classify.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ModulePath<'a>(pub &'a str);

/// Definite catalog membership for a supported target release.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum StandardLibraryMembership {
    /// Module belongs to the Python standard library for the target release.
    Standard,
    /// Module is not part of the Python standard library for the target release.
    Other,
    /// `CPython` did not publish this catalog for the selected release.
    UnverifiedRelease,
}

/// Release-specific names. An unsupported release has no verified catalog.
#[derive(Debug, Clone, Copy)]
pub(crate) struct ReleaseCatalog(pub Option<&'static [&'static str]>);

/// Inputs selected for this worker at provider construction.
#[derive(Debug)]
pub(super) struct StandardLibraryInputs<G, N, Voc> {
    /// Worker-selected spelling operations.
    pub(super) spelling: Voc,
    /// Worker-selected node access.
    pub(super) nodes: G,
    /// Import name reader.
    pub(super) names: N,
}
