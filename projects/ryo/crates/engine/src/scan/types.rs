//! Pure in-memory request, input, target, rule selection, file-read, and closed-vocabulary
//! instrumentation types for per-file scanning.
use super::concepts::file_relations::types::LanguageWalkSnapshot;
use super::errors::{FileRefusal, PartialCause, ScanError};
use crate::answers::types::AnswerWords;
use crate::screen::types::{ScreenLanguage, ScreenRequirements};
use ryo_operators::run::types::StepCount;
use ryo_symbols::intern::types::Dictionary;
use ryo_table::table::schema::ColumnNumber;

use ryo_language::author::types::RootPath;
use ryo_language::author::types::SourcePath;
use ryo_language::connection::concepts::language_port::types::LanguageNumber;
use ryo_language::connection::types::FileRelation;
use ryo_language::connection::types::LanguageNaming;
use ryo_operators::prepare::types::HostedNumber;
use ryo_operators::prepare::types::RuleOrdinal;
use ryo_operators::run::types::TextCarriage;
use ryo_plan::lower::types::{BindingSlice, GivenBase};
use ryo_programs::load::types::LinkedLanguage;
use ryo_programs::load::types::Programs;
use ryo_relations::catalog::types::Relation;
use ryo_relations::cells::types::FileId;
use ryo_relations::description::types::LanguageName;
use ryo_relations::description::types::RelationName;
use ryo_relations::row_writer::types::Missing;
use ryo_relations::terms::types::UnknownName;
use ryo_symbols::lookup::types::TextId;
use ryo_table::table::types::Count;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;

/// Closed vocabulary of per-file scanning measuring points mapped to `instrumentation::PointName`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum ScanPoint {
    /// Worker opening.
    Open,
    /// Host table population during worker open.
    OpenHostTables,
    /// Seeding worker dictionaries during open.
    OpenSeeded,
    /// Tree scratch initialization during open.
    OpenTree,
    /// Owner-side shared call preparation.
    Share,
    /// Fill one uncached catalog relation from a lent fact source.
    FactFill,
    /// Publish one split rule frontier and account for its local answer.
    RuleFrontier,
    /// Release the preceding file tables and reset lazy fill state for this group.
    ScanResetFacts,
    /// Group admitted file entries by load and language before screening.
    ScanGroupEntries,
    /// Register the shared crossing outputs of a split binding.
    ShareCrossings,
    /// Index the relations needed before group screening.
    ShareUpfront,
    /// Capture relation metadata once for all workers in a scan.
    ShareCatalog,
    /// Scanning one file.
    Scan,
    /// Binding programs and screens per compatible load and target.
    ScanBind,
    /// Computing per-file selection demand.
    ScanDemand,
    /// Lending and reading the file walk.
    ScanReadParse,
    /// Pre-fill contents screening pass.
    ScanContents,
    /// Up-front fact filling between screening passes.
    ScanFill,
    /// Post-fill witness checks screening pass.
    ScanChecks,
    /// Certified exact-candidate answer publication.
    ScanPublish,
    /// Reading language-declared named relations.
    ScanNamed,
    /// Outer per-file rule evaluation window.
    ScanEvaluation,
    /// Populating selected project layouts during the visit.
    ScanProjectTables,
    /// Clearing per-file symbol buffers at file boundary.
    ScanClear,
    /// Resetting the line locator between files.
    ScanNextFile,
    /// Preparing a rule's evaluation frame.
    RuleFrame,
    /// Collecting a rule's partial coverage.
    RuleCoverage,
    /// Evaluating one rule on one file.
    RuleEvaluate,
    /// Carrying one cut rule's crossing blocks.
    RuleCarry,
    /// Gathering one crossing step's rows.
    CarryGather,
    /// Locating published finding rows on lines and columns.
    RuleLocate,
    /// Closing one worker and releasing its state.
    Close,
}

/// Closed vocabulary of per-file scanning measurement count names mapped to `CountName`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum ScanCount {
    /// Input rules or items.
    RowsIn,
    /// Output rules or items.
    RowsOut,
}

/// Closed vocabulary of per-file scanning rule outcome labels mapped to `OutcomeName`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum ScanOutcome {
    /// Rule was skipped by screening or syntax gate.
    Skipped,
    /// Rule was certified directly from screen candidates.
    Certified,
    /// Rule produced finding rows or carried blocks.
    Productive,
    /// Rule produced zero rows after evaluation.
    Empty,
    /// No materialized emit table was available for row location.
    NoTable,
    /// Worker computed a new selection demand.
    Computed,
    /// Worker borrowed the interned selection demand.
    Reused,
    /// Carrying finished without partial reads.
    Complete,
    /// Carrying finished with partial reads.
    Partial,
    /// Rule ended in refusal.
    Refused,
}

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
        &self.0
    }
}

/// Pure in-memory file read outcome passed to `ScanServicePort::scan`.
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

/// All call-wide immutable inputs passed once to `ScanPreparationServicePort::share`.
#[derive(Clone, Copy)]
pub struct ScanInputs<'p> {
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

/// Identifies one host table by supplier ordinal in the bound host table slice and table number.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct HostSource {
    /// Supplier index in the bound host table slice.
    pub supplier: Count,
    /// Table number within that supplier.
    pub table: HostedNumber,
}

/// Whether a binding reads from a selected project table layout during per-file visits.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum BindingLayout {
    /// No project tables are read by this binding.
    NoneNeeded,
    /// Project layout ordinal among the bound project tables.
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

/// Immutable metadata shared by all groups using one language. The provider
/// itself stays at the edge and its reader is opened only for a claimed file.
#[derive(Clone, Debug)]
pub struct ScanVocabulary {
    /// Registered language name.
    pub(crate) name: LanguageName,
    /// Named declarations in provider order.
    pub(crate) declarations: &'static [FileRelation],
    /// Reserved unknown names in grammar order.
    pub(crate) unknowns: &'static [UnknownName],
    /// Text-carriage policy indexed by syntax kind.
    pub(crate) text_kinds: Vec<TextCarriage>,
    /// Stable provider facts before binding-specific additions.
    pub(crate) walk: LanguageWalkSnapshot,
}

/// Language metadata pair supplied at its linked ordinal in `ScanInputs.languages`.
#[derive(Clone, Copy)]
pub struct ScanLanguage<'p> {
    /// Metadata captured once from the registered language.
    pub vocabulary: &'p ScanVocabulary,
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

/// Whether a file's project notes and manifest are sent to `CrossFileSinkServicePort`.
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
    /// Forward its text to `CrossFileSinkServicePort::manifest`.
    Manifest,
    /// Ordinary source file (notes only when requested).
    NotManifest,
}

/// One file version and its per-file enabled rules handed to `ScanServicePort::scan`.
#[derive(Clone, Copy)]
pub struct ScanFile<'f> {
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
    /// Whether project notes and/or manifest text are requested for this file.
    pub project: ProjectNotes,
    /// Independent executable-permission check result for `filesystem.executable`.
    pub executable: Result<ExecutablePermission, &'f InputReadFailure>,
    /// Repository root path.
    pub root: &'f RootPath,
}

/// One enabled rule binding for a file visit.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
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

/// Enabled rules for a single file visit and their interned demand memoization key.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EnabledRules<'f> {
    /// Interned selection ordinal keyed per language on the worker.
    pub selection: SelectionNumber,
    /// Enabled rules in reporting order.
    pub rules: &'f [EnabledRule],
}

/// Dense identifier for an interned per-file rule selection.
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

/// Subset of canonical bindings active for a worker job, passed to `ScanWorkersServicePort::open`.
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

/// Request ordinal carried alongside `BindingPlace` in `CrossFileSinkServicePort::frontier`.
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

/// Whether finding publication keeps every row or deduplicates per subject and key.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum RowKeeping {
    /// Retain every admitted candidate row including duplicates.
    EveryRow,
    /// Retain only the lexicographically first typed payload per `(subject, key...)`.
    OnePerKey,
}

/// Identifies whether a source dictionary has a reserved absent word representing SQL-like NULL.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum AbsentWord {
    /// No absent word is reserved in the source dictionary.
    Missing,
    /// The reserved absent word identifier in the source dictionary.
    Known(TextId),
}

/// Canonical binding ordinal in `ScanInputs.bindings`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct BindingPlace(pub Count);

/// Relation identity carried by a [`PartialRead`].
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum PartialRelation {
    /// A catalog relation.
    Catalog(Relation),
    /// A language-declared named relation.
    Named(RelationName),
}

/// Evidence that a relation was only partially filled for the visited file.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct PartialRead {
    /// Which relation was partial.
    pub relation: PartialRelation,
    /// First reported explanation sentence.
    pub cause: PartialCause,
    /// Scope of rows that may be missing.
    pub lacking: Missing,
}

/// Outcome of one enabled binding on one file.
pub enum RuleAnswer<S>
where
    S: Tables,
{
    /// No rows found, with partial reads that emptiness depends on.
    Empty {
        /// Partial reads affecting this empty answer.
        partial: Vec<PartialRead>,
    },
    /// Rule could not be answered on this file.
    Refused(FileRefusal),
    /// Published finding rows plus the worker's word table for decoding.
    Rows {
        /// Published store-backed answer rows.
        rows: S::Answers,
        /// Shared word dictionary for decoding `Symbol` and `File` cells in `rows`.
        words: AnswerWords,
        /// Partial reads observed while producing these rows.
        partial: Vec<PartialRead>,
    },
    /// File syntax was rejected and the rule's `SyntaxGate` requires accepted syntax.
    SyntaxRejected,
}

/// Source identities borrowed for the duration of one `CrossFileSinkServicePort::carry` call.
#[derive(Clone, Copy)]
pub struct CarrySource<'a> {
    /// Run-wide paths for decoding source file numbers.
    pub paths: &'a [SourcePath<'a>],
    /// Dictionary that produced the carried blocks.
    pub symbols: &'a Dictionary,
    /// Reserved reason word IDs in canonical order for the source language.
    pub reserved: &'a [TextId],
    /// Source absent word identity before spelling lookup.
    pub absent: AbsentWord,
    /// Source language selecting destination reason vocabulary.
    pub language: FileLanguage,
}

/// One distinct carried crossing table and its retained column ordinals.
#[derive(Debug)]
pub struct CarryTable<'t, T> {
    /// Block number assigned within this file's handover.
    pub block: CarriedBlock,
    /// Borrowed materialized table for this crossing.
    pub table: &'t T,
    /// Retained column ordinals read by cross-file consumers.
    pub retained: &'t [ColumnNumber],
}

/// A carried block's dense number within one file's handover.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct CarriedBlock(u32);

impl From<u32> for CarriedBlock {
    #[inline]
    fn from(value: u32) -> Self {
        Self(value)
    }
}

impl From<CarriedBlock> for u32 {
    #[inline]
    fn from(value: CarriedBlock) -> Self {
        value.0
    }
}

/// What one crossing input of a cut rule carries from one file.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum CarriedInput {
    /// Packed block sent with this handover number.
    Block(CarriedBlock),
    /// No rows carried for this crossing in this file.
    Empty,
}

/// One cut rule's complete frontier contribution for one file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CutFrontier<'a> {
    /// Rule ran: one input per crossing in cut order, plus dependent partial reads.
    Rows {
        /// Ordered crossing inputs matching the cut's crossings.
        inputs: &'a [CarriedInput],
        /// Partial reads affecting this rule's contribution.
        partial: &'a [PartialRead],
    },
    /// Proved empty in this file, carrying any dependent partial reads.
    Empty {
        /// Partial reads affecting this empty contribution.
        partial: &'a [PartialRead],
    },
    /// Rule required accepted syntax and the file's syntax was rejected.
    SyntaxRejected,
    /// Rule could not run in this file.
    Refused(&'a FileRefusal),
}

/// Count of rules passing through one scan stage or outcome bucket.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct RuleCount(u64);

impl From<u64> for RuleCount {
    #[inline]
    fn from(value: u64) -> Self {
        Self(value)
    }
}

impl From<RuleCount> for u64 {
    #[inline]
    fn from(value: RuleCount) -> Self {
        value.0
    }
}

/// Reusable per-file container into which `ScanServicePort::scan` appends one [`RuleOutcome`] per enabled rule.
pub struct FileAnswers<S>
where
    S: Tables,
{
    /// One outcome per enabled rule in enabled-binding order.
    pub rules: Vec<RuleOutcome<S>>,
}

/// One enabled binding's outcome for a visited file.
pub struct RuleOutcome<S>
where
    S: Tables,
{
    /// Canonical binding answered.
    pub binding: BindingPlace,
    /// Answer produced for this binding.
    pub answer: RuleAnswer<S>,
}

/// Setup counters reported once per worker after `open`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct OpenCounters {
    /// Requirement bindings prepared across active targets.
    pub requirement_bindings: Count,
    /// Requirement programs inserted on cache misses.
    pub requirement_programs: Count,
    /// Certified exact witness roots proved during screen preparation.
    pub bound_proofs: Count,
}

/// Accumulated per-file counters returned by `ScanServicePort::scan` on both `Ok` and `Err` statuses.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ScanCounters {
    /// Number of files lent from a language reader (0 or 1 per scan call).
    pub files_lent: Count,
    /// Rules skipped by screening or syntax gate.
    pub skipped: RuleCount,
    /// Rules certified directly from screen candidates without running operators.
    pub certified: RuleCount,
    /// Rules evaluated through the operator graph.
    pub evaluated: RuleCount,
    /// Rules that produced at least one finding row or carried block.
    pub productive: RuleCount,
    /// Rules that produced zero rows after evaluation.
    pub empty: RuleCount,
    /// Rules that ended in `RuleAnswer::Refused`.
    pub refused: RuleCount,
    /// Operator step runs executed during this file scan.
    pub step_runs: StepCount,
    /// Operator nodes materialized during this file scan.
    pub nodes_made: StepCount,
    /// Distinct literal pairs scanned during contents screening.
    pub distinct_pairs: Count,
    /// Literal positions inspected during contents screening.
    pub literal_positions: Count,
    /// In-visit project layout reads counted for this file.
    pub visit_projects: Count,
}

/// Result returned by `ScanServicePort::scan`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScanResult {
    /// Counters accumulated before return (merged by caller on both `Ok` and `Err`).
    pub counters: ScanCounters,
    /// File-level status (`Err` only for reader non-delivery, walk failure, or project-table fault).
    pub status: Result<(), ScanError>,
}

impl PartialRelation {
    /// Returns the underlying catalog relation when this is a catalog partial.
    #[must_use = "Inspect the returned catalog relation if present."]
    pub(crate) fn catalog_relation(&self) -> Option<Relation> {
        match *self {
            Self::Catalog(rel) => Some(rel),
            Self::Named(_) => None,
        }
    }

    /// Returns the underlying relation name when this is a named partial.
    #[must_use = "Inspect the returned relation name if present."]
    pub(crate) fn named_relation(&self) -> Option<&RelationName> {
        match self {
            Self::Catalog(_) => None,
            Self::Named(name) => Some(name),
        }
    }
}

impl PartialRead {
    /// Constructs a catalog [`PartialRead`].
    #[must_use = "Record the PartialRead in the file cache or rule answer."]
    pub(crate) fn catalog(relation: Relation, cause: PartialCause, lacking: Missing) -> Self {
        Self {
            relation: relation.into(),
            cause,
            lacking,
        }
    }

    /// Constructs a named [`PartialRead`].
    #[must_use = "Record the PartialRead in the named read result."]
    pub(crate) fn named(name: RelationName, cause: PartialCause, lacking: Missing) -> Self {
        Self {
            relation: name.into(),
            cause,
            lacking,
        }
    }

    /// Returns the catalog relation if this partial read refers to one.
    #[must_use = "Check the returned catalog relation against plan inputs."]
    pub(crate) fn catalog_relation(&self) -> Option<Relation> {
        self.relation.catalog_relation()
    }

    /// Returns the named relation if this partial read refers to one.
    #[must_use = "Check the returned named relation against plan inputs."]
    pub(crate) fn named_relation(&self) -> Option<&RelationName> {
        self.relation.named_relation()
    }
}

impl<S> FileAnswers<S>
where
    S: Tables,
{
    /// Clears previously recorded rule outcomes while retaining vector capacity across files.
    pub fn clear(&mut self) {
        self.rules.clear();
    }
}

impl RuleCount {
    /// Keep telemetry monotone even when a counter has reached its maximum.
    pub(crate) fn increment(&mut self) {
        self.0 = self.0.saturating_add(1);
    }
}
