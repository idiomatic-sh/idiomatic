//! Unit tests for `query::run`, `Linter`, `WorkerPool`, `LintEntryService`, refusal/headings
//! callbacks, `LanguageRegistrations`, and memory budget enforcement.

use super::super::cache::types::CacheAdapter;
use super::super::lint::errors::LintError as QueryError;
use super::super::lint::interface::LintEntryServicePort as _;
use super::super::lint::types::QueryRequests;
use super::super::lint::types::{
    ClosedInventory, Corpus, CorpusListing, Linter, NamedQuery, ProjectAuthorityInputs,
    QueryApplicability, QueryReport, QueryRequest, RepositorySource, RuleId, RuleIdSchema,
    SourceLanguage,
};
use super::super::report::types::ReportAdapter;
use super::super::types::{self as query_types, DeclaredLanguage};
use super::super::validate::types::QueryTextSchema;
use super::errors::{RegistrationError, RunError, SchedulerError};
use super::types::{
    BasisPoints, LanguageRegistrations, MemoryBudget, ProviderWiring, RepositoryRowsUseCaseImpl,
    RowLimit, RunReport, RunRequest, Runner, WorkerCount, WorkerPool, Workers,
};
use crate::cases::{Case, CaseName, Expect, Word};
use crate::domain::language::types::{WorkerFactories, WorkerNames};
use crate::domain::query::types::{Cell, CellNumber, RyoQlQuery, Slot};
use crate::query::{LanguageBundle as _, RelationLookup, RelationName, RelationReading};
use crate::{cases, factory};
use core::num::NonZeroUsize;
use instrumentation::{
    Instruments, MeasurementCount, Off as InstrumentsOff, OutcomeName, PointName,
};
use ryo_engine::rule_budget::types::BudgetCheck;
use ryo_language::author::concepts::symbol_table::interface::SymbolTableServicePort;
use ryo_language::author::concepts::symbol_table::types::Symbols;
use ryo_language::author::errors::FixedNamesError;
use ryo_language::author::types::{
    Bytes, FixedNames, FixedWord, GivenProjectInventory, ManifestName, ObservedEntries,
    PrimaryFileRole, ProjectEntries, ProjectSearchScope, SourcePath, SyntaxCompleteness,
};
use ryo_language::connection::concepts::fill_dispatch::interface::FillDispatchServicePort as FillDispatch;
use ryo_language::connection::concepts::fillers::interface::{
    FileNotes, FillersServicePort as Fillers, NamedFills,
};
use ryo_language::connection::concepts::fillers::types::NoSyntaxRenderer;
use ryo_language::connection::concepts::manifest::types::{
    PerFileSupport, ProjectRequest, Resolved,
};
use ryo_language::connection::concepts::parsed_file_visit::interface::ParsedVisitServicePort;
use ryo_language::connection::concepts::parsed_file_visit::types::ParsedFile;
use ryo_language::connection::concepts::project_rows::types::ProjectFileRows;
use ryo_language::connection::concepts::source_words::types::SourceWords;
use ryo_language::connection::concepts::vocabulary::types::{
    FieldNames, ParseConfigurationIdentity, SkippedDirectory, WalkKinds, WalkVocabulary, WordForm,
};
use ryo_language::connection::concepts::walk_engine::interface::WalkEngineServicePort;
use ryo_language::connection::errors::{ProjectError, WalkError};
use ryo_language::connection::interface::ConnectionServicePort as _;
use ryo_language::connection::types::{
    Coverage, FileColumn, FileCompleteness, FileRelation, Fill, FillCompleteness, LanguageBuild,
    LanguageConnection, ProjectUse, Recognition, WalkRequest,
};
use ryo_language::project::concepts::linked::interface::LinkedServicePort;
use ryo_language::walk::concepts::numbered::interface::NumberedServicePort;
use ryo_language::walk::concepts::numbered::schema::{CheckedVocabulary, ReaderParts};
use ryo_language::walk::concepts::registrar::interface::RegistrarServicePort as _;
use ryo_language::walk::concepts::walk_provider::interface::{
    WalkProviderServicePort, WalkServicePort,
};
use ryo_language::walk::concepts::walk_provider::types::EmptyScratchReader;
use ryo_language::{Function, FunctionRow};
use ryo_operators::prepare::types::Demand;
use ryo_operators::run::types::{StepCount, TextCarriage};
use ryo_plan::lower::schema::RuleId as CoreRuleId;
use ryo_query::inbound::use_cases::query::errors::QueryError as CoreQueryError;
use ryo_query::inbound::use_cases::query::interface::QueryUseCase;
use ryo_query::inbound::use_cases::query::types::BatchQueryOutcomes;
use ryo_query::inbound::use_cases::query::types::BatchQueryRequests;
use ryo_query::inbound::use_cases::query::types::QueryKeptScopes;
use ryo_query::inbound::use_cases::query::types::{
    BatchQueryRequest, DiskListing, FailedPort, MemorySelection, QueryBatchReport,
    QueryBuildIdentity, QueryCacheKeepOutcome, QueryCacheSnapshot, QueryCorpus, QueryDiagnostic,
    QueryLanguage, QueryMemoryBytes, QueryNumber, QueryProjectScope,
    QueryReport as CoreQueryReport, QueryRoundTally, QueryRule, RefusalAttribution,
    RuleApplicability, RulePathFilter, RunReport as CoreRunReport, RunRequest as CoreRunRequest,
    SessionReportOutput,
};
use ryo_relations::catalog::types::{
    Expansions, NameRef, OptionalCapability, Provenance, Relation,
};
use ryo_relations::cells::interface::CellsServicePort as _;
use ryo_relations::cells::types::FileId;
use ryo_relations::description::interface::DescriptionServicePort as _;
use ryo_relations::description::types::LanguageName;
use ryo_relations::rows::interface::RowsServicePort as Rows;
use ryo_relations::terms::types::{AbsenceCause, Symbol, UnknownName};
use ryo_ryoql::check::types::{RefusedKind, RefusedQuery};
use ryo_ryoql::query_tokens::types::{
    Attribution, ByteOffset, QueryOrigin, QuerySourceId, QuerySpan, QueryTrace, QueryTraceSite,
    QueryView, RefusalMessage,
};
use ryo_ryoql::ryo_ql_syntax::schema::RyoQlQuery as CoreRyoQlQuery;
use ryo_symbols::intern::interface::InternServicePort;
use ryo_symbols::intern::types::Dictionary;
use ryo_symbols::lookup::types::TextBytes;
use ryo_table::table::types::{CellKind, Count, NameText, Offset, Position};
use ryo_table::table_fill::interface::TableFillServicePort as TableFill;
use ryo_tree::tree_read::interface::TreeReadServicePort as TreeRead;
use ryo_tree::tree_read::types::{Element, FieldCode, FileColumns, FileSummary, KindBits};
use ryo_tree::trees::interface::TreesServicePort;
use ryo_validate::inbound::use_cases::validate::errors::ValidateError;
use ryo_validate::inbound::use_cases::validate::interface::ValidateUseCase;
use ryo_validate::inbound::use_cases::validate::types::{ValidateReport, ValidateRequest};
use std::collections::BTreeMap;
use std::fs;
use std::io::{Error as IoError, ErrorKind};
use std::panic::AssertUnwindSafe;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, LazyLock, Mutex, PoisonError};

/// Compile-time proof that `T: Send + Sync`.
const fn assert_send_sync<T>(_: &T)
where
    T: Send + Sync,
{
}

/// One completed instrumentation span captured by [`RecordingKit`].
#[derive(Clone, Debug, PartialEq, Eq)]
struct RecordedPoint {
    /// Name of the left measuring point.
    name: String,
    /// Ordered `(count_name, count_value)` pairs passed to `leave`.
    counts: Vec<(String, u64)>,
}

/// Local recording measurement kit capturing every left point and its row counts.
#[derive(Clone, Default)]
struct RecordingKit {
    /// Completed point entries in leave order.
    log: Arc<Mutex<Vec<RecordedPoint>>>,
}

impl Instruments for RecordingKit {
    type Start = PointName;

    fn enter(&self, point: PointName) -> Self::Start {
        point
    }

    fn leave(&self, start: Self::Start, counts: &[MeasurementCount]) {
        let pairs: Vec<(String, u64)> = counts
            .iter()
            .map(|entry| {
                (
                    String::from(<&str>::from(entry.name)),
                    u64::from(entry.value),
                )
            })
            .collect();
        self.log
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(RecordedPoint {
                name: String::from(<&str>::from(start)),
                counts: pairs,
            });
    }

    fn outcome(&self, _point: PointName, _outcome: OutcomeName) {}
}

/// Scripted `QueryUseCase` double counting invocations and returning one report then one refusal.
struct ScriptedQueryUseCase {
    /// Number of times `query_batch()` was invoked.
    calls: Arc<AtomicUsize>,
}

impl QueryUseCase for ScriptedQueryUseCase {
    fn query(&self, _request: BatchQueryRequest) -> Result<CoreQueryReport, CoreQueryError> {
        panic!("LintEntryService dispatches through query_batch")
    }

    fn query_batch(&self, requests: BatchQueryRequests) -> BatchQueryOutcomes<CoreQueryError> {
        let _prev = self.calls.fetch_add(1_usize, Ordering::Relaxed);
        BatchQueryOutcomes(
            requests
                .0
                .into_iter()
                .enumerate()
                .map(|(idx, _)| {
                    if idx == 0_usize {
                        Ok(CoreQueryReport::default())
                    } else {
                        Err(CoreQueryError::Execution {
                            reason: String::from("scripted refusal"),
                        })
                    }
                })
                .collect(),
        )
    }

    fn query_batch_with_tally(
        &self,
        requests: BatchQueryRequests,
    ) -> QueryBatchReport<CoreQueryError> {
        QueryBatchReport {
            results: self.query_batch(requests).0,
            round_tally: QueryRoundTally::default(),
        }
    }

    fn rows(&self, _request: CoreRunRequest) -> Result<CoreRunReport, CoreQueryError> {
        panic!("rows unused by scripted lint double")
    }

    fn check_budget(&self) -> Result<BudgetCheck, CoreQueryError> {
        panic!("check_budget unused by scripted lint double")
    }

    fn session_report(&self) -> SessionReportOutput {
        SessionReportOutput::Absent
    }

    fn cache_read(&self) -> Result<QueryCacheSnapshot, CoreQueryError> {
        panic!("cache_read unused by scripted lint double")
    }

    fn cache_keep(&self, _: QueryKeptScopes) -> Result<QueryCacheKeepOutcome, CoreQueryError> {
        panic!("cache_keep unused by scripted lint double")
    }

    fn cache_build_identity(&self) -> Result<QueryBuildIdentity, CoreQueryError> {
        panic!("cache_build_identity unused by scripted lint double")
    }

    fn verify_scheduler(&self) -> Result<(), CoreQueryError> {
        panic!("verify_scheduler unused by scripted lint double")
    }
}

/// Panicking `QueryUseCase` double verifying `LintEntryService`'s drop guard still leaves `sdk.linter.lint`.
struct PanickingQueryUseCase;

impl QueryUseCase for PanickingQueryUseCase {
    fn query(&self, _request: BatchQueryRequest) -> Result<CoreQueryReport, CoreQueryError> {
        panic!("simulated inner query panic")
    }

    fn query_batch(&self, _requests: BatchQueryRequests) -> BatchQueryOutcomes<CoreQueryError> {
        panic!("simulated inner query panic")
    }

    fn query_batch_with_tally(
        &self,
        _requests: BatchQueryRequests,
    ) -> QueryBatchReport<CoreQueryError> {
        panic!("simulated inner query panic")
    }

    fn rows(&self, _request: CoreRunRequest) -> Result<CoreRunReport, CoreQueryError> {
        panic!("simulated inner query panic")
    }

    fn check_budget(&self) -> Result<BudgetCheck, CoreQueryError> {
        panic!("simulated inner query panic")
    }

    fn session_report(&self) -> SessionReportOutput {
        SessionReportOutput::Absent
    }

    fn cache_read(&self) -> Result<QueryCacheSnapshot, CoreQueryError> {
        panic!("simulated inner query panic")
    }

    fn cache_keep(&self, _: QueryKeptScopes) -> Result<QueryCacheKeepOutcome, CoreQueryError> {
        panic!("simulated inner query panic")
    }

    fn cache_build_identity(&self) -> Result<QueryBuildIdentity, CoreQueryError> {
        panic!("simulated inner query panic")
    }

    fn verify_scheduler(&self) -> Result<(), CoreQueryError> {
        panic!("simulated inner query panic")
    }
}

/// Scripted `ValidateUseCase` returning a fixed verdict for testing `SdkRefusal`.
struct ScriptedValidator {
    /// Canned response returned on every `validate()` call.
    response: Result<ValidateReport, ValidateError>,
}

impl ValidateUseCase for ScriptedValidator {
    fn validate(&self, _request: ValidateRequest) -> Result<ValidateReport, ValidateError> {
        self.response.clone()
    }
}

/// Scenario exercised by one `CASES` row.
#[derive(Clone, Copy, Debug)]
enum RunCase {
    /// Execute a join over one root with two token children.
    JoinedRows(&'static str),
    /// Execute multiple join queries in one pack over one root with two token children.
    JoinedPack(&'static [&'static str]),
    /// Both registered sources defer the same relation.
    DoubleElsewhere,
    /// Recorder coverage of the selected root and module grammars.
    Grammar,
    /// `Linter` and `WorkerPool` are `Send + Sync`, `default_with` uses host parallelism,
    /// `From<Workers>` clamps to host CPU count, and empty `lint` returns empty without entering
    /// `sdk.linter.lint`.
    SendSyncPoolSizingAndEmptyLint,
    /// `Linter::instrumented` with `WorkerPool::from(Workers(2))` binds the pool to `kit` so
    /// scheduler points are emitted.
    InstrumentedRebindsWorkersPool,
    /// `LintEntryService::lint` skips empty input, forwards one ordered batch with counts, and leaves its
    /// span even if the inner use case panics.
    MeasuredForwardingAndPanicGuard,
    /// `SdkRefusal` matches spec for `Refused`, root vs external vs traced `Uncompilable`,
    /// root vs external `UnknownKind`, and `Ok`.
    RefusalMappingSpecParity,
    /// `SdkHeadings` judges with an empty kind vocabulary and refuses conflicting named schemas.
    HeadingsSpecParity,
    /// `WorkerPool::current_thread`, `WorkerPool::from`, and `WorkerPool::unavailable` behave as contracted.
    WorkerPoolVariants,
    /// `Runner::new` and `Runner::instrumented` execute over a real temporary disk repository.
    RunSucceedsOverDiskRepo,
    /// `Runner::run` refuses zero queries via `RunRequestSchema`.
    RunRefusesEmptyQueries,
    /// `Runner::run` refuses a malformed query with `RowsError::Query`.
    RunRefusesInvalidQuery,
    /// A load refusal is validated on the instrumented linter's kit.
    LintRefusesUnknownRelation,
    /// `Runner::run` enforces the configured resident memory budget.
    RunEnforcesFixedBudget,
    /// `Runner::run` propagates a failing memory probe as `RowsError::Io { Memory }`.
    RunPropagatesMemoryProbeFailure,
    /// `LanguageRegistrations` rejects invalid vocabularies, duplicate language names, and conflicting named relations.
    RejectsDuplicateAndConflictingRegistrations,
    /// `RepositoryRowsUseCaseImpl::query_batch_with_tally` counts each refused slot and submitted rule.
    RepositoryRowsBatchTallyCountsRefusedSlotsAndRules,
}

/// Structured observation returned by each succeeding scenario.
#[derive(Clone, Debug, PartialEq, Eq)]
enum RunVerdict {
    /// The sole row returned the observed count.
    JoinCount(CellNumber),
    /// The bundle cannot read the requested relation.
    Unavailable,
    /// Recorder coverage of the selected root and module grammars.
    Grammar,
    /// `RepositoryRowsUseCaseImpl::query_batch_with_tally` refused-slot and rule counter check.
    BatchRefusalTally,
    /// Pool sizing, clamping, and empty-batch measurement check.
    PoolAndEmpty {
        /// `default_with` worker count matches `host_parallelism()`.
        default_matches_host: bool,
        /// `From<Workers(4096)>` clamped to `host_parallelism()`.
        clamped_matches_host: bool,
        /// Empty `lint` returned 0 items.
        empty_answers: usize,
        /// Exact count of `sdk.linter.new` points.
        new_points: usize,
        /// Exact count of `sdk.linter.lint` points.
        lint_points: usize,
    },
    /// Scheduler points observed when `From<Workers>` is passed into `Linter::instrumented`.
    ReboundScheduler {
        /// Whether `scheduler.on_owner` was recorded on the session kit.
        saw_on_owner: bool,
    },
    /// `LintEntryService` forwarding and panic drop-guard check.
    MeasuredCheck {
        /// Calls observed on inner `QueryUseCase`.
        inner_calls: usize,
        /// Answer count from 2-request batch.
        answer_len: usize,
        /// Exact name of the normal lint point.
        point_name: &'static str,
        /// Exact `rows_in` count.
        rows_in: u64,
        /// Exact `rows_out` count.
        rows_out: u64,
        /// Whether panic drop-guard still left `sdk.linter.lint`.
        panic_left_point: bool,
    },
    /// `SdkRefusal` spec-parity verdicts across all 8 branches.
    RefusalParity {
        /// `ValidateError::Refused` preserved verbatim.
        refused_exact: bool,
        /// Unlocated `Uncompilable` re-spanned to whole root.
        uncompilable_unlocated_whole: bool,
        /// Root-located `Uncompilable` re-spanned to whole root and unlocated.
        uncompilable_root_whole: bool,
        /// External-module `Uncompilable` preserved `Located` origin and inner span.
        uncompilable_external_located: bool,
        /// Traced `Uncompilable` preserved `Located` origin and inner span.
        uncompilable_traced_located: bool,
        /// Root-located `UnknownKind` stripped origin to `Unlocated` and preserved span.
        unknown_kind_root_unlocated: bool,
        /// External-module `UnknownKind` preserved `Located` origin and span.
        unknown_kind_external_located: bool,
        /// `Ok` mapped to `RefusalAttribution::Unspanned`.
        ok_unspanned: bool,
    },
    /// `SdkHeadings` parity verdicts.
    HeadingsParity {
        /// Unknown kind passed headings (empty kind vocabulary) with exact column count and names.
        unknown_kind_headings: (&'static str, &'static str),
        /// Conflicting named relation refused.
        conflicting_named_refused: bool,
    },
    /// Scheduler variant checks (`current_thread`, `Rayon`, `unavailable`).
    PoolVariants {
        /// `current_thread` emitted `scheduler.on_owner`.
        sequential_saw_owner: bool,
        /// `unavailable` failed `verify()` with the expected `SchedulerError`.
        unavailable_verify_failed: bool,
        /// `unavailable` returned `QueryError::Io { what: Port::Scheduler }` on runnable request.
        unavailable_lint_refused: bool,
    },
    /// Exact columns and row counts observed from `Runner::new` and `Runner::instrumented`.
    DiskRun {
        /// Exact projected column count matching `["name", "file", "span", "line", "column"]`.
        columns_match: bool,
        /// Total rows.
        total: usize,
        /// Returned rows.
        returned: usize,
        /// Whether `Runner::instrumented` emitted `query.rows` point on `kit`.
        instrumented_saw_rows: bool,
    },
}

/// Error kind checked for refusal, failure, and rejection cases.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum RunCaseError {
    /// Different projected rows collide on the ordered-match key.
    DuplicateOrder,
    /// Query validation or schema refusal (`RowsError::Query`).
    Query,
    /// Resident memory budget exceeded with exact enforced budget.
    MemoryBudgetExceeded {
        /// Budget enforced in `RowsError::MemoryBudgetExceeded`.
        enforced_budget: u64,
    },
    /// Memory probe I/O failure propagated as `RowsError::Io { what: Port::Memory }`.
    MemoryIoFailure,
    /// Registration bundle rejected invalid fixed names, duplicate language, and conflicting named relation.
    RegistrationRejected {
        /// Invalid empty fixed name rejected.
        fixed_names_rejected: bool,
        /// Duplicate language rejected.
        duplicate_rejected: bool,
        /// Conflicting named relation rejected.
        conflict_rejected: bool,
    },
}

/// Input type alias matching the `entry-test` template.
type Input = RunCase;
/// Output value type alias matching the `entry-test` template.
type Value = RunVerdict;
/// Failure type alias matching the `entry-test` template.
type Failure = RunCaseError;

/// Rows proving `Runner`, `Linter`, `WorkerPool`, `LintEntryService`, `SdkRefusal`, `SdkHeadings`,
/// fixed memory budgeting, and `LanguageRegistrations`.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("group_count_keeps_both_join_matches_when_a_hidden_predicate_is_true"),
        word: Word::Succeeds,
        input: || {
            RunCase::JoinedRows(
                r#"
        let roots = select file from "syntax-tree" where kind = "root";
        let matches = select l.file as file, r.kind as kind from roots as l
            join "syntax-tree" as r on l.file = r.file where r.text != "";
        let counts = group-count(from=matches, keys=["file","kind"], count="n");
        emit counts subject file key(kind);
    "#,
            )
        },
        expect: Expect::Value(RunVerdict::JoinCount(CellNumber(2))),
    },
    Case {
        name: CaseName("group_count_keeps_both_join_matches_for_a_one_sided_projection"),
        word: Word::Succeeds,
        input: || {
            RunCase::JoinedRows(
                r#"
        let roots = select file from "syntax-tree" where kind = "root";
        let matches = select l.file as file from roots as l
            join "syntax-tree" as r on l.file = r.file where r.text != "";
        let counts = group-count(from=matches, keys=["file"], count="n");
        emit counts subject file key(n);
    "#,
            )
        },
        expect: Expect::Value(RunVerdict::JoinCount(CellNumber(2))),
    },
    Case {
        name: CaseName("ordered_match_shares_a_hidden_projection_with_group_count"),
        word: Word::Succeeds,
        input: || {
            RunCase::JoinedRows(
                r#"
        let roots = select file from "syntax-tree" where kind = "root";
        let starts = extend(from=roots, values={sequence: 1});
        let matches = select l.file as file, l.sequence as sequence, r.kind as kind from starts as l
            join "syntax-tree" as r on l.file = r.file where r.text != "";
        let counts = group-count(from=matches, keys=["file","kind"], count="n");
        let paired = ordered-match(left=matches, right=counts, left-on=[file,kind], right-on=[file,kind],
            left-order="sequence", right-order="n", output={file: [left,file], n: [right,n]});
        emit paired subject file key(n);
    "#,
            )
        },
        expect: Expect::Value(RunVerdict::JoinCount(CellNumber(2))),
    },
    Case {
        name: CaseName("ordered_match_shares_a_cross_alias_where_filter_with_group_count"),
        word: Word::Succeeds,
        input: || {
            RunCase::JoinedRows(
                r#"
        let roots = select file from "syntax-tree" where kind = "root";
        let starts = extend(from=roots, values={sequence: 1, wanted: "function"});
        let matches = select l.file as file, l.sequence as sequence from starts as l
            join "syntax-tree" as r on l.file = r.file where l.wanted = r.kind;
        let counts = group-count(from=matches, keys=["file"], count="n");
        let paired = ordered-match(left=matches, right=counts, left-on=[file], right-on=[file],
            left-order="sequence", right-order="n", output={file: [left,file], n: [right,n]});
        emit paired subject file key(n);
    "#,
            )
        },
        expect: Expect::Value(RunVerdict::JoinCount(CellNumber(2))),
    },
    Case {
        name: CaseName("ordered_match_isolates_where_and_join_on_in_one_pack"),
        word: Word::Refuses,
        input: || {
            RunCase::JoinedPack(&[
                r#"
        let roots = select file from "syntax-tree" where kind = "root";
        let starts = extend(from=roots, values={sequence: 1, wanted: "function"});
        let matches = select l.file as file, l.sequence as sequence from starts as l
            join "syntax-tree" as r on l.file = r.file where l.wanted = r.kind;
        let counts = group-count(from=matches, keys=["file"], count="n");
        let paired = ordered-match(left=matches, right=counts, left-on=[file], right-on=[file],
            left-order="sequence", right-order="n", output={file: [left,file], n: [right,n]});
        emit paired subject file key(n);
    "#,
                r#"
        let roots = select file from "syntax-tree" where kind = "root";
        let starts = extend(from=roots, values={sequence: 1, wanted: "function"});
        let matches = select l.file as file, l.sequence as sequence from starts as l
            join "syntax-tree" as r on l.file = r.file and l.wanted = r.kind;
        let counts = group-count(from=matches, keys=["file"], count="n");
        let paired = ordered-match(left=matches, right=counts, left-on=[file], right-on=[file],
            left-order="sequence", right-order="n", output={file: [left,file], n: [right,n]});
        emit paired subject file key(n);
    "#,
            ])
        },
        expect: Expect::Error(RunCaseError::DuplicateOrder),
    },
    Case {
        name: CaseName("ordered_match_rejects_distinct_projected_rows_with_the_same_order"),
        word: Word::Refuses,
        input: || {
            RunCase::JoinedRows(
                r#"
        let roots = select file from "syntax-tree" where kind = "root";
        let starts = extend(from=roots, values={sequence: 1});
        let matches = select l.file as file, l.sequence as sequence, r.text as token from starts as l
            join "syntax-tree" as r on l.file = r.file where r.kind != "root";
        let counts = group-count(from=matches, keys=["file"], count="n");
        let paired = ordered-match(left=matches, right=counts, left-on=[file], right-on=[file],
            left-order="sequence", right-order="n", output={file: [left,file], n: [right,n]});
        emit paired subject file key(n);
    "#,
            )
        },
        expect: Expect::Error(RunCaseError::DuplicateOrder),
    },
    Case {
        name: CaseName("double_elsewhere_is_unavailable_in_the_bundle_catalog"),
        word: Word::Succeeds,
        input: || RunCase::DoubleElsewhere,
        expect: Expect::Value(RunVerdict::Unavailable),
    },
    Case {
        name: CaseName("the_command_recorder_reaches_root_and_module_grammar_stages"),
        word: Word::Succeeds,
        input: || RunCase::Grammar,
        expect: Expect::Value(RunVerdict::Grammar),
    },
    Case {
        name: CaseName(
            "Linter/WorkerPool Send+Sync, default_with host sizing, From<Workers> clamp, empty lint",
        ),
        word: Word::Succeeds,
        input: || RunCase::SendSyncPoolSizingAndEmptyLint,
        expect: Expect::Value(RunVerdict::PoolAndEmpty {
            default_matches_host: true,
            clamped_matches_host: true,
            empty_answers: 0_usize,
            new_points: 1_usize,
            lint_points: 0_usize,
        }),
    },
    Case {
        name: CaseName("Linter::instrumented binds From<Workers> pool to session kit"),
        word: Word::Succeeds,
        input: || RunCase::InstrumentedRebindsWorkersPool,
        expect: Expect::Value(RunVerdict::ReboundScheduler { saw_on_owner: true }),
    },
    Case {
        name: CaseName("LintEntryService forwards one ordered batch and leaves span on panic"),
        word: Word::Succeeds,
        input: || RunCase::MeasuredForwardingAndPanicGuard,
        expect: Expect::Value(RunVerdict::MeasuredCheck {
            inner_calls: 1_usize,
            answer_len: 2_usize,
            point_name: "sdk.linter.lint",
            rows_in: 2_u64,
            rows_out: 2_u64,
            panic_left_point: true,
        }),
    },
    Case {
        name: CaseName("SdkRefusal matches spec for all ValidateError variants and origins"),
        word: Word::Succeeds,
        input: || RunCase::RefusalMappingSpecParity,
        expect: Expect::Value(RunVerdict::RefusalParity {
            refused_exact: true,
            uncompilable_unlocated_whole: true,
            uncompilable_root_whole: true,
            uncompilable_external_located: true,
            uncompilable_traced_located: true,
            unknown_kind_root_unlocated: true,
            unknown_kind_external_located: true,
            ok_unspanned: true,
        }),
    },
    Case {
        name: CaseName(
            "SdkHeadings uses empty kind vocabulary and refuses conflicting named schemas",
        ),
        word: Word::Succeeds,
        input: || RunCase::HeadingsSpecParity,
        expect: Expect::Value(RunVerdict::HeadingsParity {
            unknown_kind_headings: ("file", "span"),
            conflicting_named_refused: true,
        }),
    },
    Case {
        name: CaseName("WorkerPool sequential and unavailable variants enforce contracts"),
        word: Word::Succeeds,
        input: || RunCase::WorkerPoolVariants,
        expect: Expect::Value(RunVerdict::PoolVariants {
            sequential_saw_owner: true,
            unavailable_verify_failed: true,
            unavailable_lint_refused: true,
        }),
    },
    Case {
        name: CaseName("Runner::new and instrumented return tabular rows over disk repo"),
        word: Word::Succeeds,
        input: || RunCase::RunSucceedsOverDiskRepo,
        expect: Expect::Value(RunVerdict::DiskRun {
            columns_match: true,
            total: 2_usize,
            returned: 2_usize,
            instrumented_saw_rows: true,
        }),
    },
    Case {
        name: CaseName("Runner::run refuses empty queries via RunRequestSchema"),
        word: Word::Refuses,
        input: || RunCase::RunRefusesEmptyQueries,
        expect: Expect::Error(RunCaseError::Query),
    },
    Case {
        name: CaseName("Linter validates a refused rule on the caller's kit"),
        word: Word::Refuses,
        input: || RunCase::LintRefusesUnknownRelation,
        expect: Expect::Error(RunCaseError::Query),
    },
    Case {
        name: CaseName("Runner::run refuses an invalid query"),
        word: Word::Refuses,
        input: || RunCase::RunRefusesInvalidQuery,
        expect: Expect::Error(RunCaseError::Query),
    },
    Case {
        name: CaseName("Runner::run enforces fixed resident memory budget"),
        word: Word::Refuses,
        input: || RunCase::RunEnforcesFixedBudget,
        expect: Expect::Error(RunCaseError::MemoryBudgetExceeded {
            enforced_budget: 1_u64,
        }),
    },
    Case {
        name: CaseName("Runner::run propagates failing memory probe as RowsError::Io"),
        word: Word::Fails,
        input: || RunCase::RunPropagatesMemoryProbeFailure,
        expect: Expect::Error(RunCaseError::MemoryIoFailure),
    },
    Case {
        name: CaseName(
            "LanguageRegistrations rejects invalid vocabularies, duplicates, and conflicting named relations",
        ),
        word: Word::Rejects,
        input: || RunCase::RejectsDuplicateAndConflictingRegistrations,
        expect: Expect::Error(RunCaseError::RegistrationRejected {
            fixed_names_rejected: true,
            duplicate_rejected: true,
            conflict_rejected: true,
        }),
    },
    Case {
        name: CaseName(
            "RepositoryRowsUseCaseImpl batch tally counts each refused slot and all submitted rules",
        ),
        word: Word::Succeeds,
        input: || RunCase::RepositoryRowsBatchTallyCountsRefusedSlotsAndRules,
        expect: Expect::Value(RunVerdict::BatchRefusalTally),
    },
];

/// Builds a minimal `QueryRequest` targeting `root` and `corpus`.
fn empty_request(root: PathBuf, corpus: Corpus) -> QueryRequest {
    QueryRequest {
        project_inputs: ProjectAuthorityInputs {
            repository: RepositorySource::FromCorpus,
            inventory: ClosedInventory::FromCorpus,
        },
        given_project_inventory: GivenProjectInventory::default(),
        source_language: SourceLanguage::Recognized,
        root,
        project_search_scope: ProjectSearchScope::default(),
        rules: BTreeMap::new(),
        files: Vec::new(),
        hosted: Vec::new(),
        corpus,
        beside: Vec::new(),
    }
}

/// Checks `Send + Sync`, `default_with` host sizing, `From<Workers>` clamping, and empty lint.
fn check_send_sync_pool_sizing_and_empty_lint() -> RunVerdict {
    let host = super::types::host_worker_count();
    let kit = RecordingKit::default();
    let pool = WorkerPool::default_with(kit.clone());
    pool.verify().expect("default rayon pool");
    let default_matches_host = pool.workers() == host;

    let huge = Workers(NonZeroUsize::new(4096_usize).expect("non-zero"));
    let clamped = WorkerPool::from(huge);
    let clamped_matches_host = clamped.workers() == host;

    let checked_pool = WorkerPool::from(Workers(NonZeroUsize::new(1_usize).expect("non-zero")));
    assert_send_sync(&checked_pool);
    checked_pool.verify().expect("verified worker pool");
    assert_eq!(checked_pool.workers(), WorkerCount::from(1_u32));

    let with_kit = WorkerPool::with_workers(
        Workers(NonZeroUsize::new(1_usize).expect("non-zero")),
        kit.clone(),
    );
    with_kit.verify().expect("with_workers succeeds");
    assert_eq!(with_kit.workers(), WorkerCount::from(1_u32));

    let linter = Linter::instrumented(
        LanguageRegistrations::instrumented(kit.clone()),
        pool,
        CacheAdapter::off(),
        ReportAdapter::off(),
    );
    assert_send_sync(&linter);
    let answers = linter.lint(Vec::new());
    let events = kit.log.lock().unwrap_or_else(PoisonError::into_inner);
    let new_points = events
        .iter()
        .filter(|entry| entry.name == "sdk.linter.new")
        .count();
    let lint_points = events
        .iter()
        .filter(|entry| entry.name == "sdk.linter.lint")
        .count();
    RunVerdict::PoolAndEmpty {
        default_matches_host,
        clamped_matches_host,
        empty_answers: answers.len(),
        new_points,
        lint_points,
    }
}

/// Checks that `WorkerPool::from(Workers(2))` passed to `Linter::instrumented` reports scheduler
/// points on the caller's kit.
fn check_instrumented_rebinds_workers_pool() -> RunVerdict {
    let dir = tempfile::tempdir().expect("tempdir");
    fs::write(dir.path().join("a.txt"), "hello").expect("write");
    let kit = RecordingKit::default();
    let pool = WorkerPool::from(Workers(NonZeroUsize::new(2_usize).expect("non-zero")));
    let linter = Linter::instrumented(
        LanguageRegistrations::instrumented(kit.clone()),
        pool,
        CacheAdapter::off(),
        ReportAdapter::off(),
    );
    let answers = linter.lint(vec![empty_request(
        dir.path().to_path_buf(),
        Corpus::Disk(CorpusListing::Walked),
    )]);
    assert_eq!(answers.len(), 1_usize);
    assert_eq!(answers[0], Ok(QueryReport::default()));
    let saw_on_owner = kit
        .log
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .iter()
        .any(|entry| entry.name == "scheduler.on_owner");
    RunVerdict::ReboundScheduler { saw_on_owner }
}

/// Exercise the production load refusal path through the SDK's validation port.
fn check_lint_refuses_unknown_relation() -> Result<RunVerdict, RunCaseError> {
    let dir = tempfile::tempdir().expect("tempdir");
    fs::write(dir.path().join("one.mini"), "fn_one").expect("write sample");
    let kit = RecordingKit::default();
    let linter = Linter::instrumented(
        mini_languages(kit.clone()),
        WorkerPool::current_thread(kit.clone()),
        CacheAdapter::off(),
        ReportAdapter::off(),
    );
    let mut request = empty_request(
        dir.path().to_path_buf(),
        Corpus::Disk(CorpusListing::Walked),
    );
    let id = RuleId::try_from(RuleIdSchema::from(String::from("bad-rule"))).expect("rule id");
    let query = RyoQlQuery::try_from(
        "let x = select id from \"unknown-relation\";\nemit x subject \"id\" key(\"id\");",
    )
    .expect("non-blank query");
    let _previous = request.rules.insert(
        id.clone(),
        NamedQuery {
            query,
            applicability: QueryApplicability::Always,
            parameters: BTreeMap::new(),
            include: Vec::new(),
            exclude: Vec::new(),
            observations: Vec::new(),
        },
    );
    let answers = linter.lint(vec![request]);
    let [Err(QueryError::Rule { id: refused, error })] = answers.as_slice() else {
        panic!("expected one spanned rule refusal, got {answers:?}");
    };
    assert_eq!(refused, &id);
    assert_eq!(error.kind, RefusedKind::UnknownRelation);
    let events = kit.log.lock().unwrap_or_else(PoisonError::into_inner);
    let expected = [
        "load.groups",
        "validate.validate.kinds",
        "validate.declarations",
        "validate.validate.check",
        "validate.validate",
        "sdk.linter.lint",
    ];
    let completed: Vec<_> = events
        .iter()
        .map(|event| event.name.as_str())
        .filter(|name| expected.contains(name))
        .collect();
    assert_eq!(completed, expected);
    Err(RunCaseError::Query)
}

/// Checks `LintEntryService::lint` empty bypass, ordered batch forwarding, and panic-safe leave guard.
fn check_measured_forwarding_and_panic_guard() -> RunVerdict {
    let calls = Arc::new(AtomicUsize::new(0_usize));
    let kit = RecordingKit::default();
    let measured = super::super::lint::composition::build(
        ScriptedQueryUseCase {
            calls: Arc::clone(&calls),
        },
        kit.clone(),
    );
    assert_eq!(measured.lint(QueryRequests(Vec::new())).0.len(), 0_usize);
    assert_eq!(calls.load(Ordering::Relaxed), 0_usize);

    let batch = vec![
        empty_request(PathBuf::from("."), Corpus::Given(Vec::new())),
        empty_request(PathBuf::from("."), Corpus::Given(Vec::new())),
    ];
    let answers = measured.lint(QueryRequests(batch)).0;
    assert_eq!(answers[0], Ok(QueryReport::default()));
    assert!(matches!(answers[1], Err(QueryError::Execution { .. })));

    let (point_name, rows_in, rows_out) = {
        let events = kit.log.lock().unwrap_or_else(PoisonError::into_inner);
        assert_eq!(events.len(), 1_usize);
        let name = if events[0].name == "sdk.linter.lint" {
            "sdk.linter.lint"
        } else {
            "unexpected"
        };
        assert_eq!(events[0].counts.len(), 2_usize);
        assert_eq!(events[0].counts[0].0, "rows_in");
        assert_eq!(events[0].counts[1].0, "rows_out");
        (name, events[0].counts[0].1, events[0].counts[1].1)
    };

    let panic_kit = RecordingKit::default();
    let panicking =
        super::super::lint::composition::build(PanickingQueryUseCase, panic_kit.clone());
    let caught = std::panic::catch_unwind(AssertUnwindSafe(|| {
        drop(panicking.lint(QueryRequests(vec![empty_request(
            PathBuf::from("."),
            Corpus::Given(Vec::new()),
        )])));
    }));
    assert!(
        matches!(&caught, Err(payload) if payload.downcast_ref::<&str>().is_some()),
        "panicking use case must unwind with string payload"
    );
    let panic_left_point = panic_kit
        .log
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .iter()
        .any(|entry| entry.name == "sdk.linter.lint");

    RunVerdict::MeasuredCheck {
        inner_calls: calls.load(Ordering::Relaxed),
        answer_len: answers.len(),
        point_name,
        rows_in,
        rows_out,
        panic_left_point,
    }
}

/// Evaluates refusal attribution with one canned `ValidateUseCase` response.
fn eval_refusal(
    query: &CoreRyoQlQuery,
    response: Result<ValidateReport, ValidateError>,
) -> RefusalAttribution {
    factory::make_refusal_fn(ScriptedValidator { response })(query, &[])
}

/// Builds a `QueryOrigin` for refusal-mapping tests.
fn make_origin(source: &'static str, span: QuerySpan, trace: Vec<QueryTraceSite>) -> QueryOrigin {
    QueryOrigin {
        source_id: QuerySourceId::from(QueryView::from(source)),
        span,
        trace: QueryTrace::from(trace),
    }
}

/// Evaluates `SdkRefusal` against a synthetic `ValidateError::Uncompilable`.
fn eval_uncompilable(
    query: &CoreRyoQlQuery,
    message: &str,
    span: QuerySpan,
    origin: Attribution,
) -> RefusalAttribution {
    eval_refusal(
        query,
        Err(ValidateError::Uncompilable {
            error: RefusedQuery {
                kind: RefusedKind::Invalid,
                message: RefusalMessage::from(String::from(message)),
                span,
                origin,
            },
        }),
    )
}

/// Evaluates `SdkRefusal` against a synthetic `ValidateError::UnknownKind`.
fn eval_unknown_kind(
    query: &CoreRyoQlQuery,
    origin: QueryOrigin,
    span: QuerySpan,
) -> RefusalAttribution {
    eval_refusal(
        query,
        Err(ValidateError::UnknownKind {
            reason: RefusalMessage::from(String::from("unknown kind")),
            origin: Attribution::Located(origin),
            span,
        }),
    )
}

/// Checks whether a `RefusalAttribution` is `Spanned` with `RefusedKind::Invalid` and expected span/origin.
fn is_invalid_refusal(res: &RefusalAttribution, span: QuerySpan, origin: &Attribution) -> bool {
    matches!(
        res,
        RefusalAttribution::Spanned(err)
            if err.kind == RefusedKind::Invalid && err.span == span && err.origin == *origin
    )
}

/// Checks `SdkRefusal` mapping parity across all `ValidateError` cases and origins.
fn check_refusal_mapping_spec_parity() -> RunVerdict {
    let text =
        "let f = select path from \"filesystem.file\";\nemit f subject \"path\" key(\"path\");";
    let query = CoreRyoQlQuery::from(
        RyoQlQuery::try_from(QueryTextSchema::from(String::from(text))).expect("valid query"),
    );
    let whole = QuerySpan {
        start: ByteOffset::from(0_usize),
        end: ByteOffset::from(text.len()),
    };
    let inner = QuerySpan {
        start: ByteOffset::from(4_usize),
        end: ByteOffset::from(10_usize),
    };
    let root = make_origin("<query>", inner, Vec::new());
    let external = make_origin("modules/helper.ryoql", inner, Vec::new());
    let traced = make_origin(
        "<query>",
        inner,
        vec![QueryTraceSite {
            source_id: QuerySourceId::from(QueryView::from("<query>")),
            target_id: QuerySourceId::from(QueryView::from("modules/helper.ryoql")),
            span: inner,
        }],
    );

    let refused = RefusedQuery {
        kind: RefusedKind::Type,
        message: RefusalMessage::from(String::from("type mismatch")),
        span: inner,
        origin: Attribution::Unlocated,
    };
    let from_refused = eval_refusal(
        &query,
        Err(ValidateError::Refused {
            error: refused.clone(),
        }),
    );
    let from_ok = eval_refusal(
        &query,
        Ok(ValidateReport {
            steps: StepCount::from(1_u64),
            relations: Vec::new(),
            operators: Vec::new(),
        }),
    );
    let unlocated = Attribution::Unlocated;
    let ext_attr = Attribution::Located(external.clone());
    let traced_attr = Attribution::Located(traced);

    RunVerdict::RefusalParity {
        refused_exact: from_refused == RefusalAttribution::Spanned(refused),
        uncompilable_unlocated_whole: is_invalid_refusal(
            &eval_uncompilable(&query, "unloc", inner, unlocated.clone()),
            whole,
            &unlocated,
        ),
        uncompilable_root_whole: is_invalid_refusal(
            &eval_uncompilable(&query, "plan", inner, Attribution::Located(root.clone())),
            whole,
            &unlocated,
        ),
        uncompilable_external_located: is_invalid_refusal(
            &eval_uncompilable(&query, "mod", inner, ext_attr.clone()),
            inner,
            &ext_attr,
        ),
        uncompilable_traced_located: is_invalid_refusal(
            &eval_uncompilable(&query, "trace", inner, traced_attr.clone()),
            inner,
            &traced_attr,
        ),
        unknown_kind_root_unlocated: is_invalid_refusal(
            &eval_unknown_kind(&query, root, inner),
            inner,
            &unlocated,
        ),
        unknown_kind_external_located: is_invalid_refusal(
            &eval_unknown_kind(&query, external, inner),
            inner,
            &ext_attr,
        ),
        ok_unspanned: from_ok == RefusalAttribution::Unspanned,
    }
}

/// Verifies a single language declaring conflicting schemas for the same named relation is rejected.
fn assert_self_conflict_rejected(name: &LanguageName, first: FileRelation, second: FileRelation) {
    let combined = [first, second];
    let refused = matches!(
        query_types::check_declared_compatible(
            &[],
            &DeclaredLanguage {
                name,
                relations: &combined,
            },
        ),
        Err(RegistrationError::ConflictingNamedRelation { relation, .. })
            if relation.as_ref() == "shared.rel"
    );
    assert!(
        refused,
        "single language declaring incompatible columns for the same named relation must be rejected"
    );
}

/// Checks headings resolution judges with an empty kind vocabulary and refuses conflicting named schemas.
fn check_headings_spec_parity() -> RunVerdict {
    let kit = InstrumentsOff;
    let reader = factory::syntax(kit);
    let check = factory::checker(reader, kit);
    let lower = factory::lowering(kit);
    let headings = factory::make_headings_fn(check, lower, Vec::new());
    let unknown_kind_query = CoreRyoQlQuery::from(
        RyoQlQuery::try_from(QueryTextSchema::from(String::from(
            "let bad = select file, span from \"syntax-tree\" where kind = \"nonexistent-kind\";\nemit bad subject \"file\" key(\"span\");",
        )))
        .expect("query parses"),
    );
    let resolved_headings: Vec<String> = headings(&unknown_kind_query)
        .expect("headings uses empty kind vocabulary so unknown kind passes headings")
        .into_iter()
        .map(|heading| heading.as_ref().to_owned())
        .collect();
    let unknown_kind_headings = match resolved_headings.as_slice() {
        [first, second] if first == "file" && second == "span" => ("file", "span"),
        _ => ("unexpected", "unexpected"),
    };

    // Conflicting named declarations across two LanguageConnections must be refused.
    let (bundle_a, _) = LanguageRegistrations::instrumented(InstrumentsOff)
        .with_walk(
            LanguageName::from(String::from("lang-a")),
            LanguageBuild::from(String::from("1.0")),
            |_, _| || NamedWalkA,
            |_| MiniProjectEngine,
        )
        .expect("walk a");
    let (bundle_b, _) = LanguageRegistrations::instrumented(InstrumentsOff)
        .with_walk(
            LanguageName::from(String::from("lang-b")),
            LanguageBuild::from(String::from("1.0")),
            |_, _| || NamedWalkB,
            |_| MiniProjectEngine,
        )
        .expect("walk b");
    let conn_a = bundle_a.connections.into_iter().next().expect("conn a");
    let conn_b = bundle_b.connections.into_iter().next().expect("conn b");
    let reg_a = conn_a.as_ref();
    let reg_b = conn_b.as_ref();
    let decl_a = DeclaredLanguage {
        name: &reg_a.identity.name,
        relations: reg_a.walk.named_declarations(),
    };
    let decl_b = DeclaredLanguage {
        name: &reg_b.identity.name,
        relations: reg_b.walk.named_declarations(),
    };
    let conflicting_named_refused = matches!(
        query_types::collect_declared_relations(&[DeclaredLanguage {
            name: decl_a.name,
            relations: decl_a.relations,
        }]),
        Ok(decls) if decls.len() == 1
    ) && matches!(
        query_types::collect_declared_relations(&[DeclaredLanguage {
            name: decl_b.name,
            relations: decl_b.relations,
        }]),
        Ok(decls) if decls.len() == 1
    ) && matches!(
        query_types::collect_declared_relations(&[decl_a, decl_b]),
        Err(msg) if msg.as_ref().contains("shared.rel")
    );
    assert_self_conflict_rejected(
        &reg_a.identity.name,
        reg_a.walk.named_declarations()[0],
        reg_b.walk.named_declarations()[0],
    );
    // Also verify `with_walk` catches the conflict directly between A and B.
    let (bundle_with_a, _) = LanguageRegistrations::instrumented(InstrumentsOff)
        .with_walk(
            LanguageName::from(String::from("lang-a")),
            LanguageBuild::from(String::from("1.0")),
            |_, _| || NamedWalkA,
            |_| MiniProjectEngine,
        )
        .expect("walk a");
    let conflict_err = bundle_with_a.with_walk(
        LanguageName::from(String::from("lang-b")),
        LanguageBuild::from(String::from("1.0")),
        |_, _| || NamedWalkB,
        |_| MiniProjectEngine,
    );
    let conflicting_named_refused = conflicting_named_refused
        && matches!(
            conflict_err,
            Err(RegistrationError::ConflictingNamedRelation { .. })
        );

    RunVerdict::HeadingsParity {
        unknown_kind_headings,
        conflicting_named_refused,
    }
}

/// Checks `WorkerPool::current_thread` and `WorkerPool::unavailable` contracts.
fn check_worker_pool_variants() -> RunVerdict {
    let dir = tempfile::tempdir().expect("tempdir");
    fs::write(dir.path().join("hello.txt"), "hello").expect("write file");
    let kit = RecordingKit::default();
    let seq_linter = Linter::instrumented(
        LanguageRegistrations::instrumented(kit.clone()),
        WorkerPool::current_thread(kit.clone()),
        CacheAdapter::off(),
        ReportAdapter::off(),
    );
    let request = empty_request(
        dir.path().to_path_buf(),
        Corpus::Disk(CorpusListing::Walked),
    );
    let ans = seq_linter.lint(vec![request.clone()]);
    assert_eq!(ans, vec![Ok(QueryReport::default())]);
    let sequential_saw_owner = kit
        .log
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .iter()
        .any(|entry| entry.name == "scheduler.on_owner");

    let unavail = WorkerPool::unavailable("pool init refused");
    let unavailable_verify_failed = matches!(
        unavail.verify(),
        Err(SchedulerError { reason }) if reason.as_ref() == "pool init refused"
    );
    let unavail_linter = Linter::new(
        LanguageRegistrations::instrumented(InstrumentsOff),
        unavail,
        CacheAdapter::off(),
    );
    let unavail_ans = unavail_linter.lint(vec![request]);
    let unavailable_lint_refused = matches!(
        unavail_ans.as_slice(),
        [Err(QueryError::Execution { reason })] if reason.as_ref().contains("pool init refused")
    );

    RunVerdict::PoolVariants {
        sequential_saw_owner,
        unavailable_verify_failed,
        unavailable_lint_refused,
    }
}

/// Per-file state lent to `MiniWalk`'s fillers.
struct MiniFileState<'f> {
    /// Finished syntax tree for this file.
    tree: &'f FileColumns,
    /// Stable file identifier.
    file: FileId,
    /// Raw source bytes.
    source: &'f [u8],
}

/// Filler writing `FunctionRow`s from every token of kind `2`.
#[derive(Clone)]
struct MiniFunctionItem<I, Words> {
    /// Measuring kit.
    instruments: I,
    /// Shared dictionary service.
    dictionaries: Words,
}

ryo_language::fills! {
    MiniFunctionItem<I, Words: InternServicePort> => Function, file<'f>(MiniFileState<'f>) |file, words, rows, kit, worker| {
        let summary = FileSummary::from(file.tree);
        let cells = ryo_relations::cells::factory::new(kit.clone());
        for idx in usize::from(summary.nodes)..usize::from(summary.elements) {
            let at = Position::from(u32::try_from(idx).unwrap_or(u32::MAX));
            let element = Element::from((file.tree, at));
            if element.kind == KindBits::from(2_u16) {
                let span = element.span;
                let start = usize::try_from(u32::from(span.start)).unwrap_or(0_usize);
                let end = usize::try_from(u32::from(span.end)).unwrap_or(start);
                let text = file.source.get(start..end).unwrap_or(&[]);
                let sym = Symbol::from(u32::from(worker.dictionaries.intern(words, TextBytes::from(text))));
                rows.write(FunctionRow {
                    id: cells.node_id(file.file, at),
                    name: sym,
                    file: file.file,
                    span,
                });
            }
        }
    }
}

/// Minimal real `WalkProviderServicePort` recognizing `.mini` files and emitting one `FunctionRow` per
/// whitespace-delimited token.
#[derive(Clone)]
struct MiniWalk<K, Words> {
    /// Measurement kit.
    kit: K,
    /// Function relation filler.
    function: MiniFunctionItem<K, Words>,
}

macro_rules! all_but_mini_entry {
    (function $row:ident) => {};
    ($module:ident $row:ident) => {
        ryo_language::no_fillers!(@entry $module $row);
    };
}

macro_rules! all_but_mini {
    ( $( $group:ident { $( $variant:ident $module:ident $row:ident $column:ident ; )* } )* ) => {
        $( $( all_but_mini_entry!($module $row); )* )*
    };
}

impl<K: Instruments, Words: InternServicePort<Instruments = K>> Fillers for MiniWalk<K, Words> {
    type Instruments = K;
    fn instruments(&self) -> &Self::Instruments {
        &self.kit
    }
    type File<'f> = MiniFileState<'f>;
    type Renderer = NoSyntaxRenderer;
    ryo_relations::each_relation!(all_but_mini);

    fn function(
        &self,
        file: &mut Self::File<'_>,
        words: &mut Dictionary,
        demand: &Demand,
        rows: &mut impl Rows<FunctionRow>,
    ) -> Fill {
        FillDispatch::filled(
            &mut ryo_language::fills!(@bind &self.function, rows),
            file,
            words,
            demand,
        )
    }

    fn completeness(&self, _file: &Self::File<'_>) -> FileCompleteness {
        FileCompleteness {
            syntax: SyntaxCompleteness::Complete,
            lexical: SyntaxCompleteness::Complete,
        }
    }

    fn coverage(&self, relation: Relation) -> Coverage {
        if relation == Relation::Comment {
            return Coverage::Elsewhere;
        }
        if relation == Relation::Function
            || ryo_relations::description::factory::new(self.kit.clone()).provenance_of(relation)
                == Provenance::Engine
        {
            Coverage::Answers
        } else {
            Coverage::Absent(AbsenceCause::NoSuchConstruct)
        }
    }

    fn fills_are_complete(&self, _file: &Self::File<'_>) -> FillCompleteness {
        FillCompleteness::Complete
    }

    fn named<Sink>(&self) -> NamedFills<Self, Sink>
    where
        Sink: TableFill + ?Sized,
    {
        NamedFills::Unsupported
    }

    fn notes(&self) -> FileNotes<Self> {
        FileNotes::Absent
    }

    fn spells(&self, kind: KindBits) -> TextCarriage {
        if kind == KindBits::from(2_u16) {
            TextCarriage::Carries
        } else {
            TextCarriage::Omitted
        }
    }

    fn vocabulary(&self) -> WalkVocabulary {
        WalkVocabulary {
            grammar: Vec::new(),
            roots: Vec::new(),
            node_kinds: 0_usize.into(),
            kinds: WalkKinds(vec![
                NameText::from("blank"),
                NameText::from("root"),
                NameText::from("function"),
            ]),
            fields: FieldNames(vec![NameText::from(""), NameText::from("name")]),
            fixed: FixedNames(vec![NameText::from("fn")]),
        }
    }
}

/// Borrows the provider, tree writer, scratch and visitor for one file.
struct WalkUseCaseImpl<T>(
    /// Dependencies supplied by the walk factory.
    T,
);

impl<T> From<T> for WalkUseCaseImpl<T> {
    fn from(dependencies: T) -> Self {
        Self(dependencies)
    }
}

impl<K: Instruments, Words: InternServicePort<Instruments = K>> WalkProviderServicePort
    for MiniWalk<K, Words>
{
    type Scratch = EmptyScratchReader;
    fn parser_scratch(&self) -> Self::Scratch {
        EmptyScratchReader
    }
    type UseCase<'a, Tree: TreeRead, V: ParsedVisitServicePort<Self> + 'a> =
        WalkUseCaseImpl<(&'a Self, &'a mut Tree, &'a mut Self::Scratch, &'a mut V)>;
    const KIND_COUNT: Count = Count(3_usize);

    fn capabilities(&self) -> &'static [OptionalCapability] {
        &[]
    }

    fn configuration_identity(&self) -> ParseConfigurationIdentity<'_> {
        ParseConfigurationIdentity::literal(b"mini-v1")
    }

    fn includes_expansions(&self, _relation: Relation) -> Expansions {
        Expansions::Excluded
    }

    fn named_declarations(&self) -> &'static [FileRelation] {
        &[]
    }

    fn recognizes(&self, path: SourcePath<'_>) -> Recognition {
        if Path::new(path.as_ref())
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("mini"))
        {
            Recognition::Reads
        } else {
            Recognition::Declines
        }
    }

    fn skips(&self) -> &'static [SkippedDirectory] {
        &[]
    }

    fn source_words(&self) -> SourceWords {
        SourceWords::Undeclared
    }

    fn classify_source_words(&self, texts: &[NameText<'_>], out: &mut [WordForm]) {
        for (_, slot) in texts.iter().zip(out) {
            *slot = WordForm::NotIdentifier;
        }
    }

    fn unknown_reasons(&self) -> &'static [UnknownName] {
        &[]
    }

    fn uses_project(&self) -> ProjectUse {
        ProjectUse::Ignores
    }
}

impl<
    K: Instruments,
    Words: InternServicePort<Instruments = K>,
    Tree: TreeRead,
    V: ParsedVisitServicePort<MiniWalk<K, Words>>,
> WalkServicePort
    for WalkUseCaseImpl<(
        &MiniWalk<K, Words>,
        &mut Tree,
        &mut EmptyScratchReader,
        &mut V,
    )>
{
    fn walk(&mut self, request: WalkRequest<'_>) -> Result<(), WalkError> {
        let (_, tree, _, visit) = &mut self.0;
        let raw: &[u8] = request.source.into();
        let end = Offset::from(u32::try_from(raw.len()).unwrap_or(u32::MAX));
        tree.enter_node(
            KindBits::from(1_u16),
            FieldCode::NO_FIELD,
            Offset::from(0_u32),
        );
        let mut idx = 0_usize;
        while idx < raw.len() {
            while raw.get(idx).is_some_and(u8::is_ascii_whitespace) {
                idx += 1_usize;
            }
            let start = idx;
            while raw.get(idx).is_some_and(|byte| !byte.is_ascii_whitespace()) {
                idx += 1_usize;
            }
            if let Some(token) = raw.get(start..idx)
                && !token.is_empty()
            {
                tree.token(
                    KindBits::from(2_u16),
                    FieldCode::from(1_u16),
                    Offset::from(u32::try_from(start).unwrap_or(u32::MAX)),
                    Offset::from(u32::try_from(idx).unwrap_or(u32::MAX)),
                );
            }
        }
        tree.leave_node(end);
        let finished = tree.finished().as_ref();
        let mut state = MiniFileState {
            tree: finished,
            file: request.file,
            source: raw,
        };
        visit.visit(ParsedFile {
            tree: finished,
            request,
            model: &mut state,
        });
        Ok(())
    }
}

/// Named relation declaration A: `shared.rel(a: symbol)`.
static NAMED_A: LazyLock<[FileRelation; 1]> = LazyLock::new(|| {
    static COLS: LazyLock<[FileColumn; 1]> = LazyLock::new(|| {
        [FileColumn {
            name: NameRef::from("a"),
            kind: CellKind::Symbol,
        }]
    });
    [FileRelation {
        name: NameRef::from("shared.rel"),
        columns: &*COLS,
    }]
});

/// Named relation declaration B: `shared.rel(a: number)` (conflicting column type!).
static NAMED_B: LazyLock<[FileRelation; 1]> = LazyLock::new(|| {
    static COLS: LazyLock<[FileColumn; 1]> = LazyLock::new(|| {
        [FileColumn {
            name: NameRef::from("a"),
            kind: CellKind::Number,
        }]
    });
    [FileRelation {
        name: NameRef::from("shared.rel"),
        columns: &*COLS,
    }]
});

/// Helper walk declaring `NAMED_A`.
struct NamedWalkA;
/// Helper walk declaring `NAMED_B` (incompatible with `NAMED_A`).
struct NamedWalkB;
/// Helper walk declaring an empty fixed word to exercise `RegistrationError::EmptyFixedName`.
struct BlankFixedWalk;
/// Helper walk declaring duplicate fixed words to exercise `RegistrationError::DuplicateFixedName`.
struct DuplicateFixedWalk;

macro_rules! impl_named_stub_walk {
    ($ty:ident, $named:expr, $fixed:expr) => {
        impl Fillers for $ty {
            type Instruments = InstrumentsOff;
            fn instruments(&self) -> &Self::Instruments {
                &InstrumentsOff
            }
            type File<'f> = ();
            type Renderer = NoSyntaxRenderer;
            ryo_relations::each_relation!(ryo_language::no_fillers);
            fn completeness(&self, _file: &Self::File<'_>) -> FileCompleteness {
                FileCompleteness {
                    syntax: SyntaxCompleteness::Complete,
                    lexical: SyntaxCompleteness::Complete,
                }
            }
            fn coverage(&self, _relation: Relation) -> Coverage {
                Coverage::Absent(AbsenceCause::NoSuchConstruct)
            }
            fn fills_are_complete(&self, _file: &Self::File<'_>) -> FillCompleteness {
                FillCompleteness::Complete
            }
            fn named<Sink>(&self) -> NamedFills<Self, Sink>
            where
                Sink: TableFill + ?Sized,
            {
                NamedFills::Unsupported
            }
            fn notes(&self) -> FileNotes<Self> {
                FileNotes::Absent
            }
            fn spells(&self, _kind: KindBits) -> TextCarriage {
                TextCarriage::Omitted
            }
            fn vocabulary(&self) -> WalkVocabulary {
                WalkVocabulary {
                    grammar: Vec::new(),
                    roots: Vec::new(),
                    node_kinds: 0_usize.into(),
                    kinds: WalkKinds(vec![NameText::from("blank")]),
                    fields: FieldNames(vec![NameText::from("")]),
                    fixed: FixedNames($fixed),
                }
            }
        }
        impl WalkProviderServicePort for $ty {
            type Scratch = EmptyScratchReader;
            fn parser_scratch(&self) -> Self::Scratch {
                EmptyScratchReader
            }
            type UseCase<'a, Tree: TreeRead, V: ParsedVisitServicePort<Self> + 'a> =
                WalkUseCaseImpl<(&'a Self, &'a mut Tree, &'a mut Self::Scratch, &'a mut V)>;
            const KIND_COUNT: Count = Count(1_usize);
            fn capabilities(&self) -> &'static [OptionalCapability] {
                &[]
            }
            fn configuration_identity(&self) -> ParseConfigurationIdentity<'_> {
                ParseConfigurationIdentity::literal(b"stub-v1")
            }
            fn includes_expansions(&self, _relation: Relation) -> Expansions {
                Expansions::Excluded
            }
            fn named_declarations(&self) -> &'static [FileRelation] {
                $named
            }
            fn recognizes(&self, _path: SourcePath<'_>) -> Recognition {
                Recognition::Declines
            }
            fn skips(&self) -> &'static [SkippedDirectory] {
                &[]
            }
            fn source_words(&self) -> SourceWords {
                SourceWords::Undeclared
            }
            fn classify_source_words(&self, texts: &[NameText<'_>], out: &mut [WordForm]) {
                for (_, slot) in texts.iter().zip(out) {
                    *slot = WordForm::NotIdentifier;
                }
            }
            fn unknown_reasons(&self) -> &'static [UnknownName] {
                &[]
            }
            fn uses_project(&self) -> ProjectUse {
                ProjectUse::Ignores
            }
        }

        impl<Tree: TreeRead, V: ParsedVisitServicePort<$ty>> WalkServicePort
            for WalkUseCaseImpl<(&$ty, &mut Tree, &mut EmptyScratchReader, &mut V)>
        {
            fn walk(&mut self, _request: WalkRequest<'_>) -> Result<(), WalkError> {
                Ok(())
            }
        }
    };
}

impl_named_stub_walk!(NamedWalkA, &*NAMED_A, Vec::new());
impl_named_stub_walk!(NamedWalkB, &*NAMED_B, Vec::new());
impl_named_stub_walk!(BlankFixedWalk, &[], vec![NameText::from("")]);
impl_named_stub_walk!(
    DuplicateFixedWalk,
    &[],
    vec![NameText::from("fn"), NameText::from("fn")]
);

/// No-op [`LinkedServicePort`] paired with [`MiniWalk`].
struct MiniProjectEngine;

impl LinkedServicePort for MiniProjectEngine {
    fn coverage(&self, relation: Relation) -> Coverage {
        if relation == Relation::Comment {
            return Coverage::Elsewhere;
        }
        Coverage::Absent(AbsenceCause::NoSuchConstruct)
    }

    fn per_file_support(&self) -> PerFileSupport {
        PerFileSupport::Unsupported
    }

    fn per_file_relations(&self) -> &'static [Relation] {
        &[]
    }

    fn file_entries(
        &self,
        _request: &ProjectRequest<'_>,
        _file: FileId,
        _bytes: &Bytes,
        _entries: &mut ProjectEntries,
    ) {
    }

    fn file_rows(
        &self,
        _request: &ProjectRequest<'_>,
        _file: FileId,
        _bytes: &Bytes,
        _observed: &ObservedEntries,
        _symbols: &mut Symbols,
        _rows: &mut ProjectFileRows,
    ) -> Result<Resolved, ProjectError> {
        Err(ProjectError::Unsupported)
    }

    fn manifest_names(&self) -> &'static [ManifestName] {
        &[]
    }

    fn primary_role(&self, _path: SourcePath<'_>) -> PrimaryFileRole {
        PrimaryFileRole::Source
    }

    fn project(
        &self,
        _request: &ProjectRequest<'_>,
        _symbols: &mut Symbols,
        _out: &mut ProjectFileRows,
    ) -> Result<Resolved, ProjectError> {
        Ok(Resolved::default())
    }

    fn project_entries(&self, _request: &ProjectRequest<'_>, _entries: &mut ProjectEntries) {}
}

/// Registers the disk fixture with the caller's measurement kit.
fn mini_languages<K>(
    kit: K,
) -> LanguageRegistrations<
    ProviderWiring<
        K,
        WorkerFactories<
            impl TreesServicePort,
            WorkerNames<
                impl InternServicePort<Instruments = K>,
                impl SymbolTableServicePort + Clone + Send + Sync + 'static,
            >,
        >,
    >,
    LanguageConnection<impl WalkEngineServicePort + 'static, impl LinkedServicePort + 'static>,
>
where
    K: Instruments,
{
    let (languages, _ordinal) = LanguageRegistrations::instrumented(kit)
        .with_walk(
            LanguageName::from(String::from("mini")),
            LanguageBuild::from(String::from("mini-test")),
            |worker, dictionaries| {
                let selected = worker.clone();
                let words = dictionaries.clone();
                move || MiniWalk {
                    kit: selected.clone(),
                    function: MiniFunctionItem {
                        instruments: selected.clone(),
                        dictionaries: words.clone(),
                    },
                }
            },
            |_| MiniProjectEngine,
        )
        .expect("unique registration");
    languages
}

/// Verifies every `RunError` variant maps faithfully from `CoreQueryError`.
fn verify_rows_error_mapping() {
    assert!(matches!(
        RunError::from(CoreQueryError::Execution {
            reason: String::from("exec"),
        }),
        RunError::Execution { .. }
    ));
    assert!(matches!(
        RunError::from(CoreQueryError::Io {
            what: FailedPort::Memory,
            reason: String::from("io"),
        }),
        RunError::Io { .. }
    ));
    assert!(matches!(
        RunError::from(CoreQueryError::Language {
            reason: String::from("lang"),
        }),
        RunError::Language { .. }
    ));
    assert!(matches!(
        RunError::from(CoreQueryError::MemoryBudgetExceeded {
            used: 2_u64,
            budget: 1_u64,
            plans: Vec::new(),
        }),
        RunError::MemoryBudgetExceeded { .. }
    ));
    assert!(matches!(
        RunError::from(CoreQueryError::PathNotText {
            path: PathBuf::from("non_utf8"),
        }),
        RunError::PathNotText { .. }
    ));
    assert!(matches!(
        RunError::from(CoreQueryError::Query {
            reason: String::from("bad query"),
        }),
        RunError::Query { .. }
    ));
    let unrunnable_rule = CoreRuleId::from(
        RuleId::try_from(RuleIdSchema::from("unrunnable-rule")).expect("valid rule id"),
    );
    assert!(matches!(
        RunError::from(CoreQueryError::Unrunnable {
            id: unrunnable_rule,
            reason: String::from("cannot execute"),
        }),
        RunError::Query { reason } if reason.as_ref() == "cannot execute"
    ));
}

/// Checks `Runner::new` and `Runner::instrumented` over a real temporary disk repository.
fn check_run_over_disk_repo() -> RunVerdict {
    verify_rows_error_mapping();
    let dir = tempfile::tempdir().expect("tempdir");
    fs::write(dir.path().join("alpha.mini"), "fn_alpha").expect("write alpha");
    fs::write(dir.path().join("beta.mini"), "fn_beta").expect("write beta");
    let query = RyoQlQuery::try_from(QueryTextSchema::from(String::from(
        "let fns = select name, file, span from \"function\";\nemit fns subject \"file\" key(\"span\");",
    )))
    .expect("valid query");
    let runner = Runner::new(
        mini_languages(InstrumentsOff),
        WorkerPool::current_thread(InstrumentsOff),
        MemoryBudget::Unbounded,
    );
    assert_send_sync(&runner);
    let report = runner
        .run(RunRequest {
            root: dir.path().to_path_buf(),
            queries: vec![query.clone()],
            limit: RowLimit::default(),
        })
        .expect("Runner::run succeeds");

    let kit = RecordingKit::default();
    let inst_runner = Runner::instrumented(
        mini_languages(kit.clone()),
        WorkerPool::current_thread(kit.clone()),
        MemoryBudget::FractionOfTotal(BasisPoints(10_000_u16)),
    );
    let inst_report = inst_runner
        .run(RunRequest {
            root: dir.path().to_path_buf(),
            queries: vec![query],
            limit: RowLimit::default(),
        })
        .expect("Runner::instrumented succeeds");
    assert_eq!(inst_report.rows, report.rows);
    let events = kit.log.lock().unwrap_or_else(PoisonError::into_inner);
    for point in [
        "language.connection.register",
        "language.walk",
        "symbols.intern",
        "tree.numbering.postings",
    ] {
        assert!(
            events.iter().any(|entry| entry.name == point),
            "missing {point}"
        );
    }
    let budget_calls = events
        .iter()
        .filter(|entry| entry.name == "memory.budget")
        .count();
    assert_eq!(
        budget_calls, 1_usize,
        "Runner::run must probe host memory.budget() exactly once per run"
    );
    let instrumented_saw_rows = events.iter().any(|entry| entry.name == "query.rows");

    let cols: Vec<&str> = report.columns.iter().map(AsRef::as_ref).collect();
    RunVerdict::DiskRun {
        columns_match: cols == vec!["name", "file", "span", "line", "column"],
        total: usize::from(report.total),
        returned: report.rows.len(),
        instrumented_saw_rows,
    }
}

/// Exercises fixed memory budget enforcement and probe-failure propagation.
fn check_memory_probe_case(fail_budget: bool) -> Result<RunVerdict, RunCaseError> {
    let dir = tempfile::tempdir().expect("tempdir");
    fs::write(dir.path().join("sample.txt"), "content").expect("write sample");
    let query = RyoQlQuery::try_from(QueryTextSchema::from(String::from(
        "let files = select path from \"filesystem.file\";\nemit files subject \"path\" key(\"path\");",
    )))
    .expect("valid query");
    let memory = if fail_budget {
        MemorySelection::Fixed {
            budget: Err(QueryDiagnostic::from("simulated sysinfo failure")),
            resident: Ok(QueryMemoryBytes(64_u64)),
        }
    } else {
        MemorySelection::Fixed {
            budget: Ok(QueryMemoryBytes(1_u64)),
            resident: Ok(QueryMemoryBytes(64_u64)),
        }
    };
    let pool = WorkerPool::current_thread(InstrumentsOff);
    let runner = factory::runner_with_memory(
        LanguageRegistrations::instrumented(InstrumentsOff),
        pool,
        memory,
    );
    let result = runner.run(RunRequest {
        root: dir.path().to_path_buf(),
        queries: vec![query],
        limit: RowLimit::default(),
    });
    match result {
        Err(RunError::MemoryBudgetExceeded { budget, .. }) => {
            Err(RunCaseError::MemoryBudgetExceeded {
                enforced_budget: budget,
            })
        }
        Err(RunError::Io {
            what: FailedPort::Memory,
            ..
        }) => Err(RunCaseError::MemoryIoFailure),
        other => panic!("unexpected memory probe outcome: {other:?}"),
    }
}

/// A narrower host cannot represent a connection count beyond the final ordinal.
#[cfg(target_pointer_width = "64")]
fn check_registration_capacity() {
    let last = usize::try_from(u32::MAX).expect("a 64-bit host can represent every ordinal");
    assert_eq!(
        super::super::types::registration_number(Count::from(last)).map(u32::from),
        Ok(u32::MAX)
    );
    assert_eq!(
        super::super::types::registration_number(Count::from(last + 1)),
        Err(RegistrationError::CapacityExceeded)
    );
}

/// Checks invalid vocabulary, duplicate language, and conflicting named-relation rejection.
fn check_registration_rejections() -> Result<RunVerdict, RunCaseError> {
    #[cfg(target_pointer_width = "64")]
    check_registration_capacity();
    let fixed_err = LanguageRegistrations::instrumented(InstrumentsOff).with_walk(
        LanguageName::from(String::from("bad-fixed")),
        LanguageBuild::from(String::from("1.0")),
        |_, _| || BlankFixedWalk,
        |_| MiniProjectEngine,
    );
    let dup_fixed_err = LanguageRegistrations::instrumented(InstrumentsOff).with_walk(
        LanguageName::from(String::from("dup-fixed")),
        LanguageBuild::from(String::from("1.0")),
        |_, _| || DuplicateFixedWalk,
        |_| MiniProjectEngine,
    );
    let fixed_names_rejected = matches!(
        fixed_err,
        Err(RegistrationError::EmptyFixedName { place }) if place == FixedWord::from(0_u32)
    ) && matches!(
        dup_fixed_err,
        Err(RegistrationError::DuplicateFixedName { first, again })
            if first == FixedWord::from(0_u32) && again == FixedWord::from(1_u32)
    );

    let (bundle, first_ordinal) = LanguageRegistrations::instrumented(InstrumentsOff)
        .with_walk(
            LanguageName::from(String::from("lang-a")),
            LanguageBuild::from(String::from("1.0")),
            |_, _| || NamedWalkA,
            |_| MiniProjectEngine,
        )
        .expect("first registration succeeds");
    assert_eq!(
        u32::from(first_ordinal),
        0_u32,
        "first registration must yield ordinal 0"
    );

    let duplicate = bundle.clone().with_walk(
        LanguageName::from(String::from("lang-a")),
        LanguageBuild::from(String::from("2.0")),
        |_, _| || NamedWalkA,
        |_| MiniProjectEngine,
    );
    let duplicate_rejected = matches!(
        &duplicate,
        Err(RegistrationError::DuplicateLanguage { name }) if name.as_ref() == "lang-a"
    );

    let conflict = bundle.with_walk(
        LanguageName::from(String::from("lang-b")),
        LanguageBuild::from(String::from("1.0")),
        |_, _| || NamedWalkB,
        |_| MiniProjectEngine,
    );
    let conflict_rejected = matches!(
        &conflict,
        Err(RegistrationError::ConflictingNamedRelation { relation, .. })
            if relation.as_ref() == "shared.rel"
    );

    check_with_provider_wires_and_validates();
    check_with_connections_wires_and_validates();
    Err(RunCaseError::RegistrationRejected {
        fixed_names_rejected,
        duplicate_rejected,
        conflict_rejected,
    })
}

/// Runs one test scenario.
fn subject(case: RunCase) -> Result<RunVerdict, RunCaseError> {
    match case {
        RunCase::DoubleElsewhere => {
            let languages = mini_languages(InstrumentsOff).into_bundle();
            let comment = languages.describe_relation(&RelationName::from(String::from("comment")));
            assert!(matches!(comment, RelationLookup::Found(relation)
                if relation.languages.len() == 1 && matches!(relation.languages[0].reading, RelationReading::DoesNotRead { .. })));
            Ok(RunVerdict::Unavailable)
        }
        RunCase::JoinedRows(source) => {
            let report = run_two_tokens(&[source]).map_err(|error| {
                assert!(matches!(&error, RunError::Execution { reason } if reason.as_ref() == "operator fault: duplicate order"), "{error}");
                RunCaseError::DuplicateOrder
            })?;
            assert_eq!(report.rows.len(), 1);
            let count = report
                .columns
                .iter()
                .position(|column| column.as_ref() == "n")
                .expect("count heading");
            let Some(Slot::Value(Cell::Number(value))) = report.rows[0].cells.get(count) else {
                return Err(RunCaseError::Query);
            };
            Ok(RunVerdict::JoinCount(*value))
        }
        RunCase::JoinedPack(sources) => {
            let _report = run_two_tokens(sources).map_err(|error| {
                assert!(matches!(&error, RunError::Execution { reason } if reason.as_ref() == "operator fault: duplicate order"), "{error}");
                RunCaseError::DuplicateOrder
            })?;
            Ok(RunVerdict::JoinCount(CellNumber(0)))
        }
        RunCase::Grammar => {
            cases::check_grammar(factory::syntax);
            Ok(RunVerdict::Grammar)
        }
        RunCase::SendSyncPoolSizingAndEmptyLint => Ok(check_send_sync_pool_sizing_and_empty_lint()),
        RunCase::InstrumentedRebindsWorkersPool => Ok(check_instrumented_rebinds_workers_pool()),
        RunCase::MeasuredForwardingAndPanicGuard => Ok(check_measured_forwarding_and_panic_guard()),
        RunCase::RefusalMappingSpecParity => Ok(check_refusal_mapping_spec_parity()),
        RunCase::HeadingsSpecParity => Ok(check_headings_spec_parity()),
        RunCase::WorkerPoolVariants => Ok(check_worker_pool_variants()),
        RunCase::RunSucceedsOverDiskRepo => Ok(check_run_over_disk_repo()),
        RunCase::RunRefusesEmptyQueries => {
            let dir = tempfile::tempdir().expect("tempdir");
            let pool = WorkerPool::current_thread(InstrumentsOff);
            let runner = Runner::new(
                LanguageRegistrations::instrumented(InstrumentsOff),
                pool,
                MemoryBudget::Unbounded,
            );
            match runner.run(RunRequest {
                root: dir.path().to_path_buf(),
                queries: Vec::new(),
                limit: RowLimit::default(),
            }) {
                Err(RunError::Query { .. }) => Err(RunCaseError::Query),
                other => panic!("expected RunError::Query for 0 queries, got {other:?}"),
            }
        }
        RunCase::LintRefusesUnknownRelation => check_lint_refuses_unknown_relation(),
        RunCase::RunRefusesInvalidQuery => {
            let dir = tempfile::tempdir().expect("tempdir");
            let query = RyoQlQuery::try_from(QueryTextSchema::from(String::from(
                "let bad = select path from \"no-such-relation\";\nemit bad subject \"path\" key(\"path\");",
            )))
            .expect("non-blank");
            let pool = WorkerPool::current_thread(InstrumentsOff);
            let runner = Runner::new(
                LanguageRegistrations::instrumented(InstrumentsOff),
                pool,
                MemoryBudget::Unbounded,
            );
            match runner.run(RunRequest {
                root: dir.path().to_path_buf(),
                queries: vec![query],
                limit: RowLimit::default(),
            }) {
                Err(RunError::Query { .. }) => Err(RunCaseError::Query),
                other => panic!("expected RunError::Query, got {other:?}"),
            }
        }
        RunCase::RunEnforcesFixedBudget => check_memory_probe_case(false),
        RunCase::RunPropagatesMemoryProbeFailure => check_memory_probe_case(true),
        RunCase::RejectsDuplicateAndConflictingRegistrations => check_registration_rejections(),
        RunCase::RepositoryRowsBatchTallyCountsRefusedSlotsAndRules => {
            Ok(check_repository_rows_batch_tally())
        }
    }
}

#[test]
fn succeeds() {
    cases::run(CASES, Word::Succeeds, subject);
}

#[test]
fn refuses() {
    cases::run(CASES, Word::Refuses, subject);
}

#[test]
fn fails() {
    cases::run(CASES, Word::Fails, subject);
}

#[test]
fn rejects() {
    cases::run(CASES, Word::Rejects, subject);
}

/// Builds a [`LanguageConnection`] from a [`WalkProviderServicePort`] using [`ProviderWiring`],
/// exercising every public wiring accessor (`kit`, `dictionaries`, `trees`, `symbols`, `cells`,
/// `catalog`, `description`, `terms`, `registrar`) just as official language crates do.
fn build_connection_from_wiring<K, Words, Trees, Syms, Wk, F>(
    wiring: &ProviderWiring<K, WorkerFactories<Trees, WorkerNames<Words, Syms>>>,
    name: &str,
    make_worker: F,
) -> Result<
    LanguageConnection<
        impl NumberedServicePort + 'static + use<K, Words, Trees, Syms, Wk, F>,
        MiniProjectEngine,
    >,
    FixedNamesError,
>
where
    K: Instruments,
    Words: InternServicePort<Instruments = K>,
    Trees: TreesServicePort,
    Syms: SymbolTableServicePort + Clone + Send + Sync + 'static,
    Wk: WalkProviderServicePort<Instruments = K> + 'static,
    F: Fn() -> Wk + Send + Sync + 'static,
{
    let registrar = wiring.registrar();
    let _terms = wiring.terms();
    let _trees = wiring.trees();
    let _symbols = wiring.symbols();
    let author =
        ryo_language::author::factory::new(wiring.dictionaries().clone(), wiring.kit().clone());
    let checked = CheckedVocabulary::try_from((make_worker, author, wiring.kit()))?;
    let writers = ryo_language::connection::concepts::filler_writer::factory::new(
        wiring.cells(),
        wiring.kit().clone(),
    );
    let facts =
        ryo_language::connection::concepts::facts::factory::new(writers, wiring.kit().clone());
    let visits = ryo_language::connection::concepts::parsed_file_visit::factory::new(
        facts,
        wiring.kit().clone(),
    );
    let walk = ryo_language::walk::concepts::numbered::factory::new(
        checked,
        ReaderParts {
            tokens: registrar.symbol_table(),
            trees: registrar.trees().clone(),
            visits,
        },
        wiring.kit().clone(),
        wiring.catalog(),
        wiring.description(),
    );
    Ok(
        ryo_language::connection::factory::new(walk, MiniProjectEngine, wiring.kit().clone())
            .connect(
                LanguageName::from(String::from(name)),
                LanguageBuild::from(String::from("1.0")),
            ),
    )
}

fn check_with_provider_wires_and_validates() {
    let (single, first_num) = LanguageRegistrations::instrumented(InstrumentsOff)
        .with_provider(|wiring| build_connection_from_wiring(&wiring, "prov-a", || NamedWalkA))
        .expect("single provider registration succeeds");
    assert_eq!(u32::from(first_num), 0_u32);

    let dup_provider = single
        .clone()
        .with_provider(|wiring| build_connection_from_wiring(&wiring, "prov-a", || NamedWalkA));
    assert!(matches!(
        dup_provider,
        Err(RegistrationError::DuplicateLanguage { name }) if name.as_ref() == "prov-a"
    ));

    let conflict_provider = single
        .with_provider(|wiring| build_connection_from_wiring(&wiring, "prov-b", || NamedWalkB));
    assert!(matches!(
        conflict_provider,
        Err(RegistrationError::ConflictingNamedRelation { relation, .. })
            if relation.as_ref() == "shared.rel"
    ));

    let blank_provider =
        LanguageRegistrations::instrumented(InstrumentsOff).with_provider(|wiring| {
            build_connection_from_wiring(&wiring, "bad-blank", || BlankFixedWalk)
        });
    assert!(matches!(
        blank_provider,
        Err(RegistrationError::EmptyFixedName { place }) if place == FixedWord::from(0_u32)
    ));
    let dup_fixed_provider =
        LanguageRegistrations::instrumented(InstrumentsOff).with_provider(|wiring| {
            build_connection_from_wiring(&wiring, "bad-dup", || DuplicateFixedWalk)
        });
    assert!(matches!(
        dup_fixed_provider,
        Err(RegistrationError::DuplicateFixedName { first, again })
            if first == FixedWord::from(0_u32) && again == FixedWord::from(1_u32)
    ));
}

fn check_with_connections_wires_and_validates() {
    let make_named_a: fn() -> NamedWalkA = || NamedWalkA;
    let (_empty_after, empty_nums) = LanguageRegistrations::instrumented(InstrumentsOff)
        .with_connections(|wiring| {
            let debug_text = format!("{wiring:?}");
            assert!(debug_text.contains("ProviderWiring"));
            let cloned = wiring.clone();
            let _kit = cloned.kit();
            let rebound = cloned.with_kit(InstrumentsOff);
            let _deps = rebound.project_dependencies();
            let _svc = rebound.project_service(|| {}, |_: InstrumentsOff| {});
            let _roles = (
                rebound.target_roles(),
                rebound.terms_roles(),
                rebound.base_roles(),
                rebound.decoded_roles(),
                rebound.targets_roles(),
                rebound.reader_roles(()),
                rebound.expansion_roles(),
                rebound.text_roles(),
                rebound.flow_roles(),
            );
            let mut batch = Vec::new();
            if false {
                batch.push(build_connection_from_wiring(
                    &wiring,
                    "never",
                    make_named_a,
                )?);
            }
            Ok(batch)
        })
        .expect("empty with_connections batch succeeds");
    assert_eq!(empty_nums.len(), 0_usize);

    let (two_langs, batch_nums) = LanguageRegistrations::instrumented(InstrumentsOff)
        .with_connections(|wiring| {
            Ok(vec![
                build_connection_from_wiring(&wiring, "batch-1", make_named_a)?,
                build_connection_from_wiring(&wiring, "batch-2", make_named_a)?,
            ])
        })
        .expect("multi-connection batch succeeds");
    assert_eq!(
        batch_nums
            .iter()
            .map(|num| u32::from(*num))
            .collect::<Vec<_>>(),
        vec![0_u32, 1_u32]
    );

    let dup_within_batch =
        LanguageRegistrations::instrumented(InstrumentsOff).with_connections(|wiring| {
            Ok(vec![
                build_connection_from_wiring(&wiring, "same", make_named_a)?,
                build_connection_from_wiring(&wiring, "same", make_named_a)?,
            ])
        });
    assert!(matches!(
        dup_within_batch,
        Err(RegistrationError::DuplicateLanguage { name }) if name.as_ref() == "same"
    ));

    let dup_cross_batch = two_langs.clone().with_connections(|wiring| {
        Ok(vec![build_connection_from_wiring(
            &wiring,
            "batch-2",
            make_named_a,
        )?])
    });
    assert!(matches!(
        dup_cross_batch,
        Err(RegistrationError::DuplicateLanguage { name }) if name.as_ref() == "batch-2"
    ));

    let conflict_cross_batch = two_langs.with_connections(|wiring| {
        Ok(vec![build_connection_from_wiring(
            &wiring,
            "batch-conflict",
            || NamedWalkB,
        )?])
    });
    assert!(matches!(
        conflict_cross_batch,
        Err(RegistrationError::ConflictingNamedRelation { relation, .. })
            if relation.as_ref() == "shared.rel"
    ));

    let bad_batch =
        LanguageRegistrations::instrumented(InstrumentsOff).with_connections(|wiring| {
            Ok(vec![build_connection_from_wiring(
                &wiring,
                "bad-batch",
                || BlankFixedWalk,
            )?])
        });
    assert!(matches!(
        bad_batch,
        Err(RegistrationError::EmptyFixedName { place }) if place == FixedWord::from(0_u32)
    ));
}

fn run_two_tokens(sources: &[&str]) -> Result<RunReport, RunError> {
    let dir = tempfile::tempdir().expect("tempdir");
    fs::write(dir.path().join("two.mini"), "alpha beta").expect("write tokens");
    let queries = sources
        .iter()
        .map(|source| RyoQlQuery::try_from(*source).expect("valid query"))
        .collect();
    factory::runner_with_memory(
        mini_languages(InstrumentsOff),
        WorkerPool::current_thread(InstrumentsOff),
        MemorySelection::Fixed {
            budget: Ok(QueryMemoryBytes(u64::MAX)),
            resident: Ok(QueryMemoryBytes(64)),
        },
    )
    .run(RunRequest {
        root: dir.path().to_path_buf(),
        queries,
        limit: RowLimit::default(),
    })
}

struct EchoValidBatch;

impl QueryUseCase for EchoValidBatch {
    fn query(&self, _: BatchQueryRequest) -> Result<CoreQueryReport, CoreQueryError> {
        panic!("query unused by batch tally test")
    }
    fn query_batch(&self, _: BatchQueryRequests) -> BatchQueryOutcomes<CoreQueryError> {
        panic!("query_batch unused by batch tally test")
    }
    fn query_batch_with_tally(
        &self,
        requests: BatchQueryRequests,
    ) -> QueryBatchReport<CoreQueryError> {
        let calls = i64::try_from(requests.len()).expect("calls");
        let rules: usize = requests.iter().map(|req| req.rules.len()).sum();
        let rules = i64::try_from(rules).expect("rules");
        QueryBatchReport {
            results: vec![Ok(CoreQueryReport::default()); requests.len()],
            round_tally: QueryRoundTally {
                calls: QueryNumber(calls),
                requests: QueryNumber(rules),
                ..QueryRoundTally::default()
            },
        }
    }
    fn rows(&self, _: CoreRunRequest) -> Result<CoreRunReport, CoreQueryError> {
        panic!("rows unused by batch tally test")
    }
    fn check_budget(&self) -> Result<BudgetCheck, CoreQueryError> {
        panic!("check_budget unused by batch tally test")
    }
    fn session_report(&self) -> SessionReportOutput {
        SessionReportOutput::Absent
    }
    fn cache_read(&self) -> Result<QueryCacheSnapshot, CoreQueryError> {
        panic!("cache_read unused by batch tally test")
    }
    fn cache_keep(&self, _: QueryKeptScopes) -> Result<QueryCacheKeepOutcome, CoreQueryError> {
        panic!("cache_keep unused by batch tally test")
    }
    fn cache_build_identity(&self) -> Result<QueryBuildIdentity, CoreQueryError> {
        panic!("cache_build_identity unused by batch tally test")
    }
    fn verify_scheduler(&self) -> Result<(), CoreQueryError> {
        panic!("verify_scheduler unused by batch tally test")
    }
}

fn check_repository_rows_batch_tally() -> RunVerdict {
    let dir = tempfile::tempdir().expect("tempdir");
    let existing = dir.path().join("existing");
    fs::create_dir_all(&existing).expect("create existing");
    let invalid = dir.path().join("missing/../existing");
    let make_req = |root: PathBuf, rule_names: &[&str]| {
        let mut rules = BTreeMap::new();
        for name in rule_names {
            let _old = rules.insert(
                CoreRuleId::from(RuleId::try_from(*name).expect("id")),
                QueryRule {
                    observations: Vec::new(),
                    query: CoreRyoQlQuery::from(
                        RyoQlQuery::try_from("let f = source(); emit f subject file key(file);")
                            .expect("query"),
                    ),
                    applicability: RuleApplicability::default(),
                    parameters: BTreeMap::new(),
                    path_filter: RulePathFilter::default(),
                },
            );
        }
        BatchQueryRequest {
            root,
            corpus: QueryCorpus::Disk(DiskListing::Walked),
            overlay: Vec::new(),
            rules,
            file_globs: Vec::new(),
            host_tables: Vec::new(),
            language: QueryLanguage::Recognized,
            project: QueryProjectScope::default(),
        }
    };

    let wrapper = RepositoryRowsUseCaseImpl {
        inner: Ok(EchoValidBatch),
    };
    let report = wrapper.query_batch_with_tally(BatchQueryRequests(vec![
        make_req(invalid.clone(), &["r1", "r2"]),
        make_req(existing, &["r3"]),
        make_req(invalid, &["r4"]),
    ]));
    let missing = IoError::from(ErrorKind::NotFound).to_string();
    assert!(matches!(report.results.as_slice(), [Err(_), Ok(_), Err(_)]));
    assert_eq!(report.round_tally.calls, QueryNumber(3));
    assert_eq!(report.round_tally.requests, QueryNumber(4));
    assert_eq!(report.round_tally.failed_calls, QueryNumber(2));
    assert_eq!(report.round_tally.refused, QueryNumber(2));
    assert_eq!(
        report
            .round_tally
            .reasons
            .get(&QueryDiagnostic::from(missing)),
        Some(&QueryNumber(2))
    );
    RunVerdict::BatchRefusalTally
}
