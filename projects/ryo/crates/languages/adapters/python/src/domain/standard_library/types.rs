//! Typed inputs and outcomes for release-specific module membership.

/// Selected Python release, independent of the host interpreter.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct TargetVersion {
    /// Python major version number.
    pub major: PythonMajor,
    /// Python minor version number.
    pub minor: PythonMinor,
}

/// Python's major release number.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct PythonMajor(pub i64);

/// Python's minor release number.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct PythonMinor(pub i64);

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

/// Writes one batch with the worker's instruments.
#[derive(Debug)]
pub(crate) struct StandardImportWriter<'i, I> {
    /// Kit selected when linking the provider.
    pub(crate) instruments: &'i I,
}
