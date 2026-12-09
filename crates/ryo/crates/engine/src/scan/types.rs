//! Pure in-memory request, input, target, rule selection, and file-read types for per-file scanning.

use super::concepts::answers::types::RowKeeping;
use super::concepts::outcomes::types::BindingPlace;
use crate::screen::types::{ScreenLanguage, ScreenRequirements};
use core::fmt;
use ryo_language::{
    FileProject, LanguageConnection, LanguageNaming, LanguageNumber, RootPath, SourcePath,
};
use ryo_operators::{HostedNumber, RuleOrdinal};
use ryo_plan::{BindingSlice, GivenBase};
use ryo_programs::{Programs, load::types::LinkedLanguage};
use ryo_relations::FileId;
use ryo_table::Count;

/// Borrowed immutable bytes of an in-memory file provided by the caller.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct FileBytes<'f>(&'f [u8]);

impl<'f> From<&'f [u8]> for FileBytes<'f> {
    #[inline]
    fn from(value: &'f [u8]) -> Self {
        Self(value)
    }
}

impl<'f> From<FileBytes<'f>> for &'f [u8] {
    #[inline]
    fn from(value: FileBytes<'f>) -> Self {
        value.0
    }
}

/// Whether the caller observed the file's executable permission bit as set.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum ExecutablePermission {
    /// Executable bit is set.
    Executable,
    /// Executable bit is not set.
    NotExecutable,
}

/// Diagnostic text describing why an input file or its metadata could not be read.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct InputReadFailure(String);

impl From<String> for InputReadFailure {
    #[inline]
    fn from(value: String) -> Self {
        Self(value)
    }
}

impl From<InputReadFailure> for String {
    #[inline]
    fn from(value: InputReadFailure) -> Self {
        value.0
    }
}

impl AsRef<str> for InputReadFailure {
    #[inline]
    fn as_ref(&self) -> &str {
        self.0.as_str()
    }
}

impl fmt::Display for InputReadFailure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.0.as_str())
    }
}

/// Pure in-memory file read outcome passed to `Scan::scan`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FileRead<'f> {
    /// The file bytes and executable permission were read successfully.
    Available {
        /// Raw file bytes.
        bytes: FileBytes<'f>,
        /// Executable bit observed on the file.
        executable: ExecutablePermission,
    },
    /// The file does not exist (`filesystem.file` becomes partial).
    Missing(&'f InputReadFailure),
    /// The file exists on disk but could not be read (`filesystem.file` stays complete).
    Unreadable(&'f InputReadFailure),
}

/// All call-wide immutable inputs passed once to `ScanWorkers::share`.
pub struct ScanInputs<'p, H> {
    /// Each declaration set and its own requirement cache.
    pub loads: &'p [ScanLoad<'p>],
    /// Canonical qualified bindings indexed by [`BindingPlace`].
    pub bindings: &'p [ScanBinding],
    /// Linked languages indexed by [`LanguageNumber`].
    pub languages: &'p [ScanLanguage<'p>],
    /// Partition of canonical bindings per target language (including unclaimed files).
    pub targets: &'p [ScanTarget<'p>],
    /// Run-wide repository paths indexed by [`FileId`].
    pub paths: &'p [SourcePath<'p>],
    /// Request-scoped host table providers indexed by `HostSource::supplier`.
    pub hosted: &'p [H],
}

impl<H> Clone for ScanInputs<'_, H> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<H> Copy for ScanInputs<'_, H> {}

impl<H> fmt::Debug for ScanInputs<'_, H> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct(stringify!(ScanInputs))
            .field(stringify!(loads), &self.loads.len())
            .field(stringify!(bindings), &self.bindings.len())
            .field(stringify!(languages), &self.languages.len())
            .field(stringify!(targets), &self.targets.len())
            .field(stringify!(paths), &self.paths.len())
            .field(stringify!(hosted), &self.hosted.len())
            .finish()
    }
}

/// One compatible rule load and its requirement screen cache.
#[derive(Clone, Copy, Debug)]
pub struct ScanLoad<'p> {
    /// Loaded programs for this declaration set.
    pub programs: &'p Programs,
    /// Shared requirement cache for this load.
    pub requirements: &'p ScreenRequirements,
}

/// Canonical qualified binding of one rule in one load, with its host sources and project layout.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScanBinding {
    /// Load ordinal in `ScanInputs.loads`.
    pub load: Count,
    /// Rule ordinal within that load's `Programs`.
    pub rule: RuleOrdinal,
    /// Selected execution slice (ordinary or project-provided).
    pub slice: BindingSlice,
    /// Host table sources referenced by this binding.
    pub hosted: Box<[HostSource]>,
    /// Selected project layout, if any.
    pub layout: BindingLayout,
    /// Given bases admitted into this binding.
    pub given: Box<[GivenBase]>,
}

/// Identifies one host table by supplier ordinal in `ScanInputs.hosted` and table number.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct HostSource {
    /// Supplier index in `ScanInputs.hosted`.
    pub supplier: Count,
    /// Table number within that supplier.
    pub table: HostedNumber,
}

/// Whether a binding reads from a selected project table layout during per-file visits.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum BindingLayout {
    /// No project tables are read by this binding.
    NoneNeeded,
    /// Project layout ordinal in `ScanFile.project_tables`.
    Selected(Count),
}

/// Group of canonical bindings prepared together for one file target language.
#[derive(Clone, Copy, Debug)]
pub struct ScanTarget<'p> {
    /// Target language or unclaimed marker.
    pub language: FileLanguage,
    /// Canonical bindings admitted for this target.
    pub bindings: &'p [BindingPlace],
}

/// Language metadata pair supplied at its linked ordinal in `ScanInputs.languages`.
#[derive(Clone, Copy, Debug)]
pub struct ScanLanguage<'p> {
    /// Connection providing walk engine, naming, and declared schemas.
    pub connection: &'p LanguageConnection,
    /// Programs' linked language metadata for binding.
    pub linked: &'p LinkedLanguage,
    /// Screen metadata (kinds, fields, extensions).
    pub screen: &'p ScreenLanguage<'p>,
}

/// Which language claims a file.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum FileLanguage {
    /// A linked language by its ordinal in `ScanInputs.languages`.
    Claimed(LanguageNumber),
    /// No language claims this file: only path and host rules run.
    Unclaimed,
}

/// Whether a file's project notes and manifest are sent to `CrossFileSink`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum ProjectNotes {
    /// Ask the language for notes and send them, plus manifest text when indicated.
    Wanted {
        /// Whether this file is also a manifest.
        manifest: ManifestRole,
    },
    /// Do not forward notes or manifest to the sink.
    Unwanted,
}

/// Whether a file is a manifest read by the project phase.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum ManifestRole {
    /// Forward its text to `CrossFileSink::manifest`.
    Manifest,
    /// Ordinary source file (notes only when requested).
    NotManifest,
}

/// One file version and its per-file enabled rules handed to `Scan::scan`.
pub struct ScanFile<'f, P> {
    /// Run-wide file identifier.
    pub file: FileId,
    /// Repository-relative path.
    pub path: SourcePath<'f>,
    /// Claiming language ordinal or unclaimed marker.
    pub language: FileLanguage,
    /// In-memory file read outcome.
    pub read: FileRead<'f>,
    /// Enabled rules for this file and their selection memoization mode.
    pub rules: EnabledRules<'f>,
    /// Whether the language was explicitly named or detected.
    pub naming: LanguageNaming,
    /// Read-only project observation view for this file.
    pub observe: &'f dyn FileProject,
    /// Project table providers indexed by `BindingLayout::Selected`.
    pub project_tables: &'f [P],
    /// Whether project notes and/or manifest text are requested for this file.
    pub project: ProjectNotes,
    /// Independent executable-permission check result for `filesystem.executable`.
    pub executable: Result<ExecutablePermission, &'f InputReadFailure>,
    /// Repository root path.
    pub root: &'f RootPath,
}

impl<P> Clone for ScanFile<'_, P> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<P> Copy for ScanFile<'_, P> {}

impl<P> fmt::Debug for ScanFile<'_, P> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct(stringify!(ScanFile))
            .field(stringify!(file), &self.file)
            .field(stringify!(path), &self.path)
            .field(stringify!(language), &self.language)
            .field(stringify!(read), &self.read)
            .field(stringify!(rules), &self.rules)
            .field(stringify!(project), &self.project)
            .finish_non_exhaustive()
    }
}

/// One enabled rule binding for a file visit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EnabledRule {
    /// Canonical binding place in `ScanInputs.bindings`.
    pub binding: BindingPlace,
    /// Whether syntax-rejected files skip this rule.
    pub syntax: SyntaxGate,
    /// Whether duplicate finding payloads are kept or deduplicated per key.
    pub rows: RowKeeping,
    /// Request ordinal carried on cut frontiers.
    pub request: RequestPlace,
}

/// Enabled rules for a single file visit and their demand memoization key.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EnabledRules<'f> {
    /// Whether this selection can be memoized across files on the worker.
    pub selection: Selection,
    /// Enabled rules in reporting order.
    pub rules: &'f [EnabledRule],
}

/// Whether an [`EnabledRules`] list is shared across files or unique to one file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Selection {
    /// Shared selection keyed by [`SelectionNumber`]; worker caches its demand.
    Common(SelectionNumber),
    /// One-off file selection; worker discards its demand at file end.
    Individual,
}

/// Dense identifier for a [`Selection::Common`] rule selection.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct SelectionNumber(u32);

impl From<u32> for SelectionNumber {
    #[inline]
    fn from(value: u32) -> Self {
        Self(value)
    }
}

impl From<SelectionNumber> for u32 {
    #[inline]
    fn from(value: SelectionNumber) -> Self {
        value.0
    }
}

/// Subset of canonical bindings active for a worker job, passed to `ScanWorkers::open`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct JobRules<'j>(pub &'j [BindingPlace]);

/// Whether a rule runs on files with incomplete syntax recovery.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum SyntaxGate {
    /// Skip the rule with `RuleAnswer::SyntaxRejected` when syntax is incomplete.
    AcceptedOnly,
    /// Run the rule even when syntax recovery was incomplete.
    AnySyntax,
}

/// Request ordinal carried alongside `BindingPlace` in `CrossFileSink::frontier`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct RequestPlace(u32);

impl From<u32> for RequestPlace {
    #[inline]
    fn from(value: u32) -> Self {
        Self(value)
    }
}

impl From<RequestPlace> for u32 {
    #[inline]
    fn from(value: RequestPlace) -> Self {
        value.0
    }
}
