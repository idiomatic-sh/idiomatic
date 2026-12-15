//! Pure in-memory request, input, target, rule selection, file-read, and closed-vocabulary
//! instrumentation types for per-file scanning.
use super::concepts::answers::types::RowKeeping;
use super::concepts::outcomes::types::BindingPlace;
use super::constants::{
    COUNT_ROWS_IN, COUNT_ROWS_OUT, POINT_EXECUTE_CARRY_GATHER, POINT_EXECUTE_CLOSE,
    POINT_EXECUTE_FACTS_FILL, POINT_EXECUTE_OPEN, POINT_EXECUTE_OPEN_HOST_TABLES,
    POINT_EXECUTE_OPEN_SEEDED, POINT_EXECUTE_OPEN_TREE, POINT_EXECUTE_RULE_CARRY,
    POINT_EXECUTE_RULE_COVERAGE, POINT_EXECUTE_RULE_EVALUATE, POINT_EXECUTE_RULE_FRAME,
    POINT_EXECUTE_RULE_FRONTIER, POINT_EXECUTE_RULE_LOCATE, POINT_EXECUTE_SCAN,
    POINT_EXECUTE_SCAN_BIND, POINT_EXECUTE_SCAN_CHECKS, POINT_EXECUTE_SCAN_CLEAR,
    POINT_EXECUTE_SCAN_CONTENTS, POINT_EXECUTE_SCAN_DEMAND, POINT_EXECUTE_SCAN_EVALUATION,
    POINT_EXECUTE_SCAN_FILL, POINT_EXECUTE_SCAN_GROUP_ENTRIES, POINT_EXECUTE_SCAN_NAMED,
    POINT_EXECUTE_SCAN_NEXT_FILE, POINT_EXECUTE_SCAN_PROJECT_TABLES, POINT_EXECUTE_SCAN_PUBLISH,
    POINT_EXECUTE_SCAN_READ_PARSE, POINT_EXECUTE_SCAN_RESET_FACTS, POINT_EXECUTE_SHARE,
    POINT_EXECUTE_SHARE_CATALOG, POINT_EXECUTE_SHARE_CROSSINGS, POINT_EXECUTE_SHARE_UPFRONT,
    WIRE_OUTCOME_CERTIFIED, WIRE_OUTCOME_COMPLETE, WIRE_OUTCOME_COMPUTED, WIRE_OUTCOME_EMPTY,
    WIRE_OUTCOME_NO_TABLE, WIRE_OUTCOME_PARTIAL, WIRE_OUTCOME_PRODUCTIVE, WIRE_OUTCOME_REFUSED,
    WIRE_OUTCOME_REUSED, WIRE_OUTCOME_SKIPPED,
};
use crate::screen::types::{ScreenLanguage, ScreenRequirements};
use core::fmt::{Debug, Display, Formatter, Result as FmtResult};
use instrumentation::{CountName, OutcomeName, PointName};
use ryo_language::{LanguageConnection, LanguageNaming, LanguageNumber, RootPath, SourcePath};
use ryo_operators::{HostedNumber, RuleOrdinal};
use ryo_plan::lower::types::{BindingSlice, GivenBase};
use ryo_programs::{LinkedLanguage, Programs};
use ryo_relations::cells::types::FileId;
use ryo_table::table::types::Count;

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

impl From<ScanPoint> for PointName {
    fn from(value: ScanPoint) -> Self {
        match value {
            ScanPoint::Open => const { instrumentation::point_literal(POINT_EXECUTE_OPEN) },
            ScanPoint::OpenHostTables => {
                const { instrumentation::point_literal(POINT_EXECUTE_OPEN_HOST_TABLES) }
            }
            ScanPoint::OpenSeeded => {
                const { instrumentation::point_literal(POINT_EXECUTE_OPEN_SEEDED) }
            }
            ScanPoint::OpenTree => {
                const { instrumentation::point_literal(POINT_EXECUTE_OPEN_TREE) }
            }
            ScanPoint::ShareCatalog => {
                const { instrumentation::point_literal(POINT_EXECUTE_SHARE_CATALOG) }
            }
            ScanPoint::ShareUpfront => {
                const { instrumentation::point_literal(POINT_EXECUTE_SHARE_UPFRONT) }
            }
            ScanPoint::ShareCrossings => {
                const { instrumentation::point_literal(POINT_EXECUTE_SHARE_CROSSINGS) }
            }
            ScanPoint::ScanGroupEntries => {
                const { instrumentation::point_literal(POINT_EXECUTE_SCAN_GROUP_ENTRIES) }
            }
            ScanPoint::ScanResetFacts => {
                const { instrumentation::point_literal(POINT_EXECUTE_SCAN_RESET_FACTS) }
            }
            ScanPoint::RuleFrontier => {
                const { instrumentation::point_literal(POINT_EXECUTE_RULE_FRONTIER) }
            }
            ScanPoint::FactFill => {
                const { instrumentation::point_literal(POINT_EXECUTE_FACTS_FILL) }
            }
            ScanPoint::Share => const { instrumentation::point_literal(POINT_EXECUTE_SHARE) },
            ScanPoint::Scan => const { instrumentation::point_literal(POINT_EXECUTE_SCAN) },
            ScanPoint::ScanBind => {
                const { instrumentation::point_literal(POINT_EXECUTE_SCAN_BIND) }
            }
            ScanPoint::ScanDemand => {
                const { instrumentation::point_literal(POINT_EXECUTE_SCAN_DEMAND) }
            }
            ScanPoint::ScanReadParse => {
                const { instrumentation::point_literal(POINT_EXECUTE_SCAN_READ_PARSE) }
            }
            ScanPoint::ScanContents => {
                const { instrumentation::point_literal(POINT_EXECUTE_SCAN_CONTENTS) }
            }
            ScanPoint::ScanFill => {
                const { instrumentation::point_literal(POINT_EXECUTE_SCAN_FILL) }
            }
            ScanPoint::ScanChecks => {
                const { instrumentation::point_literal(POINT_EXECUTE_SCAN_CHECKS) }
            }
            ScanPoint::ScanPublish => {
                const { instrumentation::point_literal(POINT_EXECUTE_SCAN_PUBLISH) }
            }
            ScanPoint::ScanNamed => {
                const { instrumentation::point_literal(POINT_EXECUTE_SCAN_NAMED) }
            }
            ScanPoint::ScanEvaluation => {
                const { instrumentation::point_literal(POINT_EXECUTE_SCAN_EVALUATION) }
            }
            ScanPoint::ScanProjectTables => {
                const { instrumentation::point_literal(POINT_EXECUTE_SCAN_PROJECT_TABLES) }
            }
            ScanPoint::ScanClear => {
                const { instrumentation::point_literal(POINT_EXECUTE_SCAN_CLEAR) }
            }
            ScanPoint::ScanNextFile => {
                const { instrumentation::point_literal(POINT_EXECUTE_SCAN_NEXT_FILE) }
            }
            ScanPoint::RuleFrame => {
                const { instrumentation::point_literal(POINT_EXECUTE_RULE_FRAME) }
            }
            ScanPoint::RuleCoverage => {
                const { instrumentation::point_literal(POINT_EXECUTE_RULE_COVERAGE) }
            }
            ScanPoint::RuleEvaluate => {
                const { instrumentation::point_literal(POINT_EXECUTE_RULE_EVALUATE) }
            }
            ScanPoint::RuleCarry => {
                const { instrumentation::point_literal(POINT_EXECUTE_RULE_CARRY) }
            }
            ScanPoint::CarryGather => {
                const { instrumentation::point_literal(POINT_EXECUTE_CARRY_GATHER) }
            }
            ScanPoint::RuleLocate => {
                const { instrumentation::point_literal(POINT_EXECUTE_RULE_LOCATE) }
            }
            ScanPoint::Close => const { instrumentation::point_literal(POINT_EXECUTE_CLOSE) },
        }
    }
}

/// Closed vocabulary of per-file scanning measurement count names mapped to `CountName`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum ScanCount {
    /// Input rules or items.
    RowsIn,
    /// Output rules or items.
    RowsOut,
}

impl From<ScanCount> for CountName {
    fn from(value: ScanCount) -> Self {
        match value {
            ScanCount::RowsIn => const { instrumentation::count_literal(COUNT_ROWS_IN) },
            ScanCount::RowsOut => const { instrumentation::count_literal(COUNT_ROWS_OUT) },
        }
    }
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

impl From<ScanOutcome> for OutcomeName {
    fn from(value: ScanOutcome) -> Self {
        match value {
            ScanOutcome::Skipped => {
                const { instrumentation::outcome_literal(WIRE_OUTCOME_SKIPPED) }
            }
            ScanOutcome::Certified => {
                const { instrumentation::outcome_literal(WIRE_OUTCOME_CERTIFIED) }
            }
            ScanOutcome::Productive => {
                const { instrumentation::outcome_literal(WIRE_OUTCOME_PRODUCTIVE) }
            }
            ScanOutcome::Empty => const { instrumentation::outcome_literal(WIRE_OUTCOME_EMPTY) },
            ScanOutcome::Computed => {
                const { instrumentation::outcome_literal(WIRE_OUTCOME_COMPUTED) }
            }
            ScanOutcome::Reused => const { instrumentation::outcome_literal(WIRE_OUTCOME_REUSED) },
            ScanOutcome::NoTable => {
                const { instrumentation::outcome_literal(WIRE_OUTCOME_NO_TABLE) }
            }
            ScanOutcome::Complete => {
                const { instrumentation::outcome_literal(WIRE_OUTCOME_COMPLETE) }
            }
            ScanOutcome::Partial => {
                const { instrumentation::outcome_literal(WIRE_OUTCOME_PARTIAL) }
            }
            ScanOutcome::Refused => {
                const { instrumentation::outcome_literal(WIRE_OUTCOME_REFUSED) }
            }
        }
    }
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
        self.0.as_str()
    }
}

impl Display for InputReadFailure {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.write_str(self.0.as_str())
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

impl<H> Debug for ScanInputs<'_, H> {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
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
#[derive(Clone, Copy)]
pub struct ScanLanguage<'p> {
    /// Connection providing walk engine, naming, and declared schemas.
    pub connection: &'p LanguageConnection,
    /// Programs' linked language metadata for binding.
    pub linked: &'p LinkedLanguage,
    /// Screen metadata (kinds, fields, extensions).
    pub screen: &'p ScreenLanguage<'p>,
}

impl Debug for ScanLanguage<'_> {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.debug_struct(stringify!(ScanLanguage))
            .field(stringify!(connection), &self.connection)
            .field(stringify!(linked), &self.linked)
            .field(stringify!(screen), &self.screen)
            .finish()
    }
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

/// One file version and its per-file enabled rules handed to `ScanServicePort::scan`.
pub struct ScanFile<'f, P, O> {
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
    pub observe: &'f O,
    /// Project table providers indexed by `BindingLayout::Selected`.
    pub project_tables: &'f [P],
    /// Whether project notes and/or manifest text are requested for this file.
    pub project: ProjectNotes,
    /// Independent executable-permission check result for `filesystem.executable`.
    pub executable: Result<ExecutablePermission, &'f InputReadFailure>,
    /// Repository root path.
    pub root: &'f RootPath,
}

impl<P, O> Clone for ScanFile<'_, P, O> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<P, O> Copy for ScanFile<'_, P, O> {}

impl<P, O> Debug for ScanFile<'_, P, O> {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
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
