//! Plain data types, bounded session cache, and closed instrumentation vocabulary for the query
//! execution pipeline.

use super::constants::{
    COUNT_ROWS_IN, COUNT_ROWS_OUT, OUTCOME_EPOCH_COMPLETE, OUTCOME_FOUND, OUTCOME_MISSING,
    OUTCOME_REFUSED, POINT_QUERY, POINT_QUERY_ADMIT, POINT_QUERY_CROSS_FILE, POINT_QUERY_DECODE,
    POINT_QUERY_GLOBS, POINT_QUERY_JOB, POINT_QUERY_KEEP, POINT_QUERY_KEPT, POINT_QUERY_LOAD,
    POINT_QUERY_READ, POINT_QUERY_ROUTE, PORT_CORPUS, PORT_LANGUAGE, PORT_MEMORY, PORT_SCHEDULER,
    PORT_STORE,
};
use crate::domain::admit::types::{
    HostRelation, ObservationBinding, ParameterValue, QueryApplicability, SourceLanguage,
};
use crate::domain::answer_codec::types::DigestKey;
use crate::domain::decode::types::{EmittedRow, Skipped, Unknown};
use crate::domain::route::types::SourceText;
use crate::outbound::corpus::types::{
    CorpusListing, FileExecutable, ProjectAuthorityInputs, ReadFailure,
};
use crate::outbound::path_globs::types::Glob;
use core::fmt;
use instrumentation::{
    CountName, OutcomeName, PointName, count_literal, outcome_literal, point_literal,
};
use ryo_language::{FilePath, GivenProjectInventory, ProjectSearchScope};
use ryo_operators::ParameterName;
use ryo_plan::RuleId;
use ryo_programs::Programs;
use ryo_ryoql::RyoQlQuery;
use std::collections::{BTreeMap, VecDeque};
use std::path::PathBuf;
use std::sync::Mutex;

/// The outbound port named by an I/O failure.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Port {
    /// The repository corpus port.
    Corpus,
    /// A linked language provider port.
    Language,
    /// The host memory probe port.
    Memory,
    /// The worker scheduler port.
    Scheduler,
    /// The cache or findings store port.
    Store,
}

impl fmt::Display for Port {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Corpus => f.write_str(PORT_CORPUS),
            Self::Language => f.write_str(PORT_LANGUAGE),
            Self::Memory => f.write_str(PORT_MEMORY),
            Self::Scheduler => f.write_str(PORT_SCHEDULER),
            Self::Store => f.write_str(PORT_STORE),
        }
    }
}

/// One in-memory file source supplied directly or beside a disk corpus.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct CaseSource {
    /// Repository-relative file path.
    pub path: FilePath,
    /// Source file text.
    pub text: SourceText,
    /// Executable permission reported for this file.
    pub executable: FileExecutable,
}

/// Where a query request's source files come from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Corpus {
    /// Sources held in memory.
    Given(Vec<CaseSource>),
    /// A disk listing over the request root.
    Disk(CorpusListing),
}

/// One named query rule inside a [`QueryRequest`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NamedQuery {
    /// Observation bindings consumed by this rule.
    pub observations: Vec<ObservationBinding>,
    /// Bundled RyoQL query text and modules.
    pub query: RyoQlQuery,
    /// When the rule applies relative to syntax recovery.
    pub applicability: QueryApplicability,
    /// Rule parameters keyed by parameter name.
    pub parameters: BTreeMap<ParameterName, ParameterValue>,
    /// Include path globs narrowing this rule.
    pub include: Vec<Glob>,
    /// Exclude path globs omitting paths from this rule.
    pub exclude: Vec<Glob>,
}

/// Record of a file that could not be read during corpus walking or reading.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Unreadable {
    /// Repository-relative file path.
    pub path: FilePath,
    /// Original failure reason.
    pub reason: ReadFailure,
}

/// Record of an unread file included in a [`QueryReport`].
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Unread {
    /// Repository-relative file path.
    pub path: FilePath,
    /// Original failure reason.
    pub reason: ReadFailure,
}

/// One query execution request over a repository corpus.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CorpusQueryRequest {
    /// Independent authority and inventory for closed readers.
    pub project_inputs: ProjectAuthorityInputs,
    /// Supplied path kinds and completeness for given inventories.
    pub given_project_inventory: GivenProjectInventory,
    /// Active source language policy (`Recognized` or `Named`).
    pub source_language: SourceLanguage,
    /// Root folder that request paths are relative to.
    pub root: PathBuf,
    /// Project search scope for cross-file resolution.
    pub project_search_scope: ProjectSearchScope,
    /// Named query rules keyed by [`RuleId`].
    pub rules: BTreeMap<RuleId, NamedQuery>,
    /// Request-level path globs selecting candidate files.
    pub files: Vec<Glob>,
    /// Caller-supplied host relations and rows.
    pub hosted: Vec<HostRelation>,
    /// Source of repository files (`Given` or `Disk`).
    pub corpus: Corpus,
    /// Additional in-memory overlay files applied beside `corpus`.
    pub beside: Vec<CaseSource>,
}

/// One query request's completed answer report.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct QueryReport {
    /// Rows emitted by admitted rules.
    pub rows: Vec<EmittedRow>,
    /// Files that could not be read.
    pub unread: Vec<Unread>,
    /// Partial-evidence unknowns reported by rules.
    pub unknowns: Vec<Unknown>,
    /// Rules skipped on specific files.
    pub skipped: Vec<Skipped>,
}

/// One admitted rule/schema group cached across calls in [`SessionCache`].
#[derive(Debug)]
pub(crate) struct CachedAdmission {
    /// Digest key identifying the rule pack, host schema, and linked languages.
    pub(crate) key: DigestKey,
    /// Lowered shared programs for this compatible group.
    pub(crate) programs: Programs,
}

/// Mutable FIFO ring state guarded inside [`SessionCache`].
#[derive(Debug, Default)]
pub(crate) struct SessionCacheState {
    /// Retained admissions ordered oldest-first, bounded by [`super::constants::SESSION_CACHE`].
    pub(crate) entries: VecDeque<CachedAdmission>,
}

/// Bounded in-session admission cache owned by [`super::service::PipelineService`].
#[derive(Debug, Default)]
pub(crate) struct SessionCache {
    /// Synchronized FIFO cache state capped at [`super::constants::SESSION_CACHE`].
    pub(crate) state: Mutex<SessionCacheState>,
}

/// Closed vocabulary of pipeline measuring points mapped to `instrumentation::PointName`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum QueryPoint {
    /// `query.query`: whole call.
    Query,
    /// `query.query.admit`: request admission.
    Admit,
    /// `query.query.globs`: glob compilation.
    Globs,
    /// `query.query.kept`: kept-run lookup.
    Kept,
    /// `query.query.load`: missing-group load envelope.
    Load,
    /// `query.query.route`: file weighting and shard packing.
    Route,
    /// `query.query.job`: worker shard job.
    Job,
    /// `query.query.read`: cold file read.
    Read,
    /// `query.query.cross_file`: cross-file evaluation.
    CrossFile,
    /// `query.query.keep`: kept-run publication.
    Keep,
    /// `query.query.decode`: answer decoding.
    Decode,
}

impl From<QueryPoint> for PointName {
    fn from(value: QueryPoint) -> Self {
        match value {
            QueryPoint::Query => const { point_literal(POINT_QUERY) },
            QueryPoint::Admit => const { point_literal(POINT_QUERY_ADMIT) },
            QueryPoint::Globs => const { point_literal(POINT_QUERY_GLOBS) },
            QueryPoint::Kept => const { point_literal(POINT_QUERY_KEPT) },
            QueryPoint::Load => const { point_literal(POINT_QUERY_LOAD) },
            QueryPoint::Route => const { point_literal(POINT_QUERY_ROUTE) },
            QueryPoint::Job => const { point_literal(POINT_QUERY_JOB) },
            QueryPoint::Read => const { point_literal(POINT_QUERY_READ) },
            QueryPoint::CrossFile => const { point_literal(POINT_QUERY_CROSS_FILE) },
            QueryPoint::Keep => const { point_literal(POINT_QUERY_KEEP) },
            QueryPoint::Decode => const { point_literal(POINT_QUERY_DECODE) },
        }
    }
}

/// Closed vocabulary of pipeline measurement count names mapped to `instrumentation::CountName`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum QueryCount {
    /// Input count (`rows_in`).
    RowsIn,
    /// Output count (`rows_out`).
    RowsOut,
}

impl From<QueryCount> for CountName {
    fn from(value: QueryCount) -> Self {
        match value {
            QueryCount::RowsIn => const { count_literal(COUNT_ROWS_IN) },
            QueryCount::RowsOut => const { count_literal(COUNT_ROWS_OUT) },
        }
    }
}

/// Closed vocabulary of pipeline measurement outcomes mapped to `instrumentation::OutcomeName`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum QueryOutcome {
    /// Completed nonempty epoch (`epoch_complete`).
    EpochComplete,
    /// Kept-run scope hit (`found`).
    Found,
    /// Kept-run scope miss (`missing`).
    Missing,
    /// Request or rule refused (`refused`).
    Refused,
}

impl From<QueryOutcome> for OutcomeName {
    fn from(value: QueryOutcome) -> Self {
        match value {
            QueryOutcome::EpochComplete => const { outcome_literal(OUTCOME_EPOCH_COMPLETE) },
            QueryOutcome::Found => const { outcome_literal(OUTCOME_FOUND) },
            QueryOutcome::Missing => const { outcome_literal(OUTCOME_MISSING) },
            QueryOutcome::Refused => const { outcome_literal(OUTCOME_REFUSED) },
        }
    }
}
