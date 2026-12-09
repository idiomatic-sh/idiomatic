//! Types exchanged across `LanguagePort`.

use crate::author::types::{
    Bytes, EntryObservation, FilePath, GivenProjectInventory, ObservedEntries, ProjectDependency,
    ProjectSearchScope, Repository, RootPath, ToolMessage,
};
use crate::connection::concepts::languages::types::Languages;
use crate::connection::concepts::manifest::types::ManifestFile;
use ryo_relations::{LanguageName, Relation};

/// Four little-endian bytes encoding a 32-bit language index.
type LeWordBytes = [u8; 4];

/// Zero-based index of a linked language in `LanguagePort::connections()` order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct LanguageNumber(u32);

impl LanguageNumber {
    /// Constructs a `LanguageNumber` from its four little-endian bytes.
    #[inline]
    #[must_use = "discarding the decoded language number drops the index"]
    pub const fn from_le_bytes(bytes: LeWordBytes) -> Self {
        Self(u32::from_le_bytes(bytes))
    }
}

impl From<u32> for LanguageNumber {
    #[inline]
    fn from(value: u32) -> Self {
        Self(value)
    }
}

impl From<LanguageNumber> for u32 {
    #[inline]
    fn from(number: LanguageNumber) -> Self {
        number.0
    }
}

/// Per-file notes collected during the walk phase for the project phase.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FileNote {
    /// No linked language wrote notes for this file.
    Unwritten,
    /// Notes written by the identified language for this file.
    Written {
        /// Place of the authoring language in `LanguagePort::connections()`.
        language: LanguageNumber,
        /// Encoded per-file notes readable only by that language.
        notes: Bytes,
    },
}

/// Whether any linked language recognizes a file path as a manifest.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum ManifestReading {
    /// At least one linked language reads this manifest.
    Read,
    /// No linked language reads this manifest.
    NotRead,
}

/// Repository inputs passed to `LanguagePort::project` and `LanguagePort::project_entries`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ProjectToRead<'a> {
    /// Repository root directory.
    pub root: &'a RootPath,
    /// Whether files reside on disk or in a host-supplied snapshot.
    pub repository: Repository,
    /// Declared search roots in resolution order.
    pub search_scope: &'a ProjectSearchScope,
    /// Host-supplied inventory for an in-memory repository.
    pub given_inventory: &'a GivenProjectInventory,
    /// Candidate entry states observed once by the engine.
    pub observed_entries: &'a ObservedEntries,
    /// Manifest files supplied to the project readers.
    pub manifests: &'a [ManifestFile],
    /// Repository files listed by the run in file-id order.
    pub files: &'a [FilePath],
    /// Per-file notes authored by linked languages in `files` order.
    pub notes: &'a [FileNote],
    /// Project relations requested by the run.
    pub wanted: &'a [Relation],
}

/// A manifest refused by a specific linked language's project tools.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RefusedManifest {
    /// Language that refused the manifest.
    pub language: LanguageName,
    /// Repository-relative path to the refused manifest.
    pub path: FilePath,
    /// Diagnostic sentence from the language tool.
    pub reason: ToolMessage,
}

/// Aggregated result of reading a repository's project across all linked languages.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ProjectAnswer {
    /// Individually refused manifests tagged with their authoring language.
    pub refused: Vec<RefusedManifest>,
    /// Unlisted manifests numbered after the run's listed files.
    pub unlisted: Vec<FilePath>,
    /// Additional files consulted across linked languages with their digests.
    pub consulted: Vec<ProjectDependency>,
    /// Receipt echoing the observed candidate entries.
    pub observed_entries: Vec<EntryObservation>,
}

/// Concrete `LanguagePort` adapter over a `Languages` collection and instruments kit.
#[derive(Debug)]
pub(crate) struct LanguageLinkedAdapter<I> {
    /// Ordered linked languages.
    languages: Languages,
    /// Measuring adapter injected by the edge.
    instruments: I,
}

/// Constructs a `LanguageLinkedAdapter` from its linked languages and instruments kit.
pub(super) const fn make_adapter<I>(
    languages: Languages,
    instruments: I,
) -> LanguageLinkedAdapter<I> {
    LanguageLinkedAdapter {
        languages,
        instruments,
    }
}

/// Borrows the linked languages held by `adapter`.
pub(super) const fn adapter_languages<I>(adapter: &LanguageLinkedAdapter<I>) -> &Languages {
    &adapter.languages
}

/// Borrows the measuring instruments held by `adapter`.
pub(super) const fn adapter_instruments<I>(adapter: &LanguageLinkedAdapter<I>) -> &I {
    &adapter.instruments
}
