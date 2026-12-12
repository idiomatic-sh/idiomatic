//! The `links` concept's interface.

use super::types::{
    Dotted, FilePlace, Found, ImportOutcome, Link, Linked, Listing, PythonFileIndex, UnlinkedImport,
};
use crate::domain::fact_notes::types::{ImportNote, Note};
use crate::domain::packages::types::{Cause, PackageLocation, PackageSet};
use crate::domain::patterns::types::Directory;
use ryo_language::{FileId, FilePath};
use std::collections::BTreeSet;

/// The `links` concept interface.
pub(crate) trait Links {
    /// Resolver constructed at provider link time.
    type Resolver<I: ryo_language::Instruments>: ResolveLinks;

    /// Bind the kit once for all project requests.
    fn resolver<I>(&self, instruments: I) -> Self::Resolver<I>
    where
        I: ryo_language::Instruments;

    /// The number of the file at `place` among the files of the run.
    #[must_use = "returns a value that should be used by the caller"]
    fn file_id(&self, place: PythonFileIndex) -> FileId;

    /// Where the import of a link is written.
    #[must_use = "returns a value that should be used by the caller"]
    fn link_span(&self, link: &Link) -> ryo_language::ByteSpan;

    /// Why an unresolved import makes the relation read in part.
    #[must_use = "returns a value that should be used by the caller"]
    fn cause_of(&self, unresolved: &UnlinkedImport) -> Cause;

    /// What linking was handed to the readers of a run: all of it.
    #[must_use = "caller reads derived project links from this reference"]
    fn linked_in<'a>(&self, input: &ryo_language::ManifestInput<'a, Linked>) -> &'a Linked;

    /// The packages the manifests declared, handed to the readers of a run.
    #[must_use = "returns a value that should be used by the caller"]
    fn packages_in<'a>(&self, input: &ryo_language::ManifestInput<'a, Linked>) -> &'a PackageSet;

    /// Every directory that holds a Python file of `files`, at any depth, the root included.
    #[must_use = "returns a value that should be used by the caller"]
    fn python_directories<'a>(&self, files: &'a [FilePath]) -> BTreeSet<Directory<'a>>;

    /// What the dotted path `path` names under `directory`: the module's file, a namespace package, or nothing; the directory itself for
    /// an empty path.
    #[must_use = "returns a value that should be used by the caller"]
    fn module_at(&self, listing: Listing<'_>, directory: Directory<'_>, path: Dotted<'_>) -> Found;

    /// Where `import`, written in the file at `path`, leads: a relative import from the file's package, an absolute one under the
    /// directories `roots`, in order.
    #[must_use = "returns a value that should be used by the caller"]
    fn outcome(
        &self,
        listing: Listing<'_>,
        roots: &[PackageLocation],
        path: FilePlace<'_>,
        import: &ImportNote,
    ) -> ImportOutcome;

    /// The directories absolute imports are found under, for the file at `path`: the directory of each package's manifest and its `src`
    /// directory when it holds Python files, those of the file's own package first.
    #[must_use = "returns a value that should be used by the caller"]
    fn roots_for(
        &self,
        listing: Listing<'_>,
        packages: &[PackageLocation],
        path: FilePlace<'_>,
    ) -> Vec<PackageLocation>;

    /// The directories of the packages the manifests declared, each once, in order; the root alone when they declare none.
    #[must_use = "returns a value that should be used by the caller"]
    fn package_directories(&self, packages: &PackageSet) -> Vec<PackageLocation>;
}

/// One whole-project operation over notes and manifest data.
pub(crate) trait ResolveLinks {
    /// How the Python files of the run link to one another, from the notes the parse left of each, in the order of `files`, none for a file
    /// it left none of, and the packages the manifests declared.
    #[must_use = "returns a value that should be used by the caller"]
    fn linked(&self, files: &[FilePath], notes: &[Option<Note>], packages: PackageSet) -> Linked;
}
