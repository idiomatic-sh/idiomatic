//! The types of the `links` concept: plain data, public fields and derives, with no constructor and no inherent impl.

use crate::domain::fact_notes::types::{ImportSpelling, Note, Specifier};
use crate::domain::packages::types::{ManifestPath, PackageSet, PathAlias};
use ryo_language::FileId;
use ryo_language::Offset;

/// Decoded per-file import note passed into link resolution, or absent when no note exists.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum TypeScriptFileNote {
    /// Decoded note for this file.
    Present(Note),
    /// No note is present for this file.
    Absent,
}

impl From<Option<Note>> for TypeScriptFileNote {
    fn from(value: Option<Note>) -> Self {
        match value {
            Some(note) => Self::Present(note),
            None => Self::Absent,
        }
    }
}

impl From<TypeScriptFileNote> for Option<Note> {
    fn from(value: TypeScriptFileNote) -> Self {
        match value {
            TypeScriptFileNote::Present(note) => Some(note),
            TypeScriptFileNote::Absent => None,
        }
    }
}

/// An import written in one file that names another file of the repository, by the files' numbers.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct TypeScriptImportLink {
    /// The file the import is written in.
    pub source: FileId,
    /// The file it names.
    pub target: FileId,
    /// Where the import starts.
    pub start: Offset,
    /// Where it ends.
    pub end: Offset,
    /// The import as the file writes it, its whitespace left out.
    pub written: ImportSpelling,
}

/// An import that names a file of the repository no file is.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Unresolved {
    /// The file it is written in.
    pub file: FileId,
    /// The specifier, as written.
    pub specifier: Specifier,
}

/// What linking the files of a repository came to, with the packages the manifests declared.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Linked {
    /// The links, by source file, then place, then target.
    pub dependencies: Vec<TypeScriptImportLink>,
    /// The files whose imports were all examined, in order.
    pub analyzed: Vec<FileId>,
    /// The imports that name a file of the repository no file is, by file.
    pub unresolved: Vec<Unresolved>,
    /// What the manifests declared.
    pub packages: PackageSet,
}

/// Where an import leads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ImportOutcome {
    /// To a file of the repository.
    File(FileId),
    /// Outside the repository, or to a package of it by its name.
    Outside,
    /// To a file of the repository no file is.
    Unresolved,
}

/// Why the relation is read in part: an import that names a file of the repository no file is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Cause(pub Box<str>);

/// The text the `*` of a pattern of `paths` stands for in a specifier; empty for a pattern without one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Matched<'a>(pub &'a str);

/// The `paths` and the `baseUrl` that hold for the files of a project configuration.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Options<'a> {
    /// The aliases of `paths`.
    pub aliases: &'a [PathAlias],
    /// The `baseUrl`, from the repository root.
    pub base: Option<&'a ManifestPath>,
}
