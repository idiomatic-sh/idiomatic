//! The types of the `check_store` port: plain data, public fields and derives, with no constructor and no inherent impl.
//! What a check keeps for the next: its answer and the files it rests on.

/// What a check keeps for the next: the digest of every file its answer rests on, and the answer.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Checked {
    /// Every file the answer rests on: repository files by repository-relative path, and package
    /// definition files by resolved package name and package-relative path.
    pub files: Vec<CheckedFile>,
    /// The findings.
    pub findings: Vec<tastemaker_values::domain::findings::types::Finding>,
    /// The findings in-source ignores accepted, with their reasons.
    pub suppressed: Vec<tastemaker_values::domain::findings::types::Suppression>,
    /// Every rule and check that ran.
    pub evaluated:
        std::collections::BTreeSet<tastemaker_values::domain::findings::types::FindingRule>,
    /// The rules the ignores were read against, as one digest: the files in `sourced` hold only while it is the same.
    pub known: tastemaker_values::domain::digests::types::Digest,
    /// What each file settled against its text had before its ignores were applied: while the file and that are as they were, the
    /// next check does not read it, and its findings are those kept.
    pub sourced: Vec<SourcedFile>,
}

/// A file a check settled against its text, and what it had before its ignores were applied, as one fingerprint.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct SourcedFile {
    /// Its path in the repository.
    pub path: CheckedPath,
    /// What it had before its ignores were applied.
    pub incoming: tastemaker_values::domain::findings::types::Fingerprint,
}

/// A file a check's answer rests on, and the digest of its text.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct CheckedFile {
    /// Where the file is: in the repository, or in a resolved package.
    pub location: CheckedLocation,
    /// The digest of its text; empty for a symbolic link, which is never read.
    pub digest: tastemaker_values::domain::digests::types::Digest,
    /// Its size and modification time when it was digested: while they do not move, it is not read again.
    pub stamp: tastemaker_values::domain::files::types::Stamp,
}

/// Where a file a check's answer rests on lives: in the repository or in a resolved package.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum CheckedLocation {
    /// A file in the repository, by its repository-relative path.
    Repository(CheckedPath),
    /// A file in a resolved package, by the package's name and the file's path within it.
    Package {
        /// The package's name.
        package: CheckedPackage,
        /// The file's path relative to the package's directory.
        path: CheckedPath,
    },
}

/// The name of a package whose file a check's answer rests on.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct CheckedPackage(pub Box<str>);

/// A relative path of a file a check's answer rests on: relative to the repository, or to its package.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct CheckedPath(pub Box<str>);
