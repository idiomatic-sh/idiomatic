//! Unit tests for `query::run`, `Linter`, `WorkerPool`, `Measured`, `SdkRefusal`, `SdkHeadings`,
//! `LanguageRegistrations`, and single-probe memory enforcement.

use super::composition::{Measured, SdkCheckEnv, SdkLowerEnv, build_runner_with_memory};
use super::connections::{WorkerPool, connect, host_parallelism};
use super::corpus::{RootEntry, RootedQuery, RoundCorpus};
use super::headings::{SdkHeadings, SdkRefusal, collect_named_declarations};
use super::types::{Linter, Runner};
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::cache::types::CacheIdentity;
use crate::domain::capacity::types::Workers;
use crate::domain::language::errors::RegistrationError;
use crate::domain::language::types::LanguageRegistrations;
use crate::domain::wiring::types::{SdkSyntaxEnv, SharedCheck, SharedLower, SharedSyntax};
use core::num::NonZeroUsize;
use instrumentation::{
    Instruments, MeasurementCount, Off as InstrumentsOff, OutcomeName, PointName,
};
use ryo_language::walk::interface::{WalkScratch as _, WalkUseCase};
use ryo_language::{
    AbsenceCause, Bytes, Cells as _, CellsService, Coverage, Demand, Dictionary, ElementForm,
    Expansions, FieldNames, FileCompleteness, FileRelation, FileTree, FileTreeWriter, Fill,
    FillCompleteness, FillDispatch as _, Fillers, FixedNames, Function, FunctionRow,
    GivenProjectInventory, Intern as _, KindBits, LanguageBuild, LanguageName, ManifestName,
    NO_FIELD, NameText, NumberedWalk, ObservedEntries, Offset, OptionalCapability,
    ParseConfigurationIdentity, ParsedFile, ParsedVisit, Position, PrimaryFileRole, ProjectEngine,
    ProjectEntries, ProjectError, ProjectFileRows, ProjectRequest, ProjectSearchScope, ProjectUse,
    Recognition, Relation, Resolved, Rows, SkippedDirectory, SourcePath, SourceWords, Symbol,
    SyntaxCompleteness, TextBytes, TextCarriage, TreeRead as _, TreeWrite as _, UnknownName,
    WalkError, WalkKinds, WalkRequest, WalkVocabulary,
};
use ryo_operators::{CompareService, OperatorCatalogService};
use ryo_plan::LowerService;
use ryo_plan::lower::service::LowerParts;
use ryo_plan::partition::service::PartitionService;
use ryo_plan::passes::service::PassesService;
use ryo_query::inbound::use_cases::query::interface::QueryUseCase;
use ryo_query::outbound::memory::errors::MemoryError;
use ryo_query::outbound::memory::types::MemoryFailure;
use ryo_query::outbound::scheduler::types::{JobNumber, Spread};
use ryo_query::{
    ClosedInventory, Corpus, CorpusListing, MemoryBudget, MemoryBytes, MemoryPort, Port,
    ProjectAuthorityInputs, QueryError, QueryHeadingsPort as _, QueryReport, QueryRequest, Refusal,
    RefusalPort as _, RepositorySource, RowLimit, RowsError, RunRequest, SchedulerError,
    SchedulerPort, SourceLanguage, WorkerCount,
};
use ryo_relations::catalog::service::CatalogReader;
use ryo_relations::description::service::DescriptionReader;
use ryo_relations::{
    CatalogService, Description as _, DescriptionService, FileId, Provenance, RowWriter,
};
use ryo_ryoql::{
    Attribution, ByteOffset, CheckService, DocumentSyntaxService, QueryOrigin, QuerySourceId,
    QuerySpan, QueryText, QueryTrace, QueryTraceSite, QueryView, RefusalMessage, RefusedKind,
    RefusedQuery, RyoQlQuery,
};
use ryo_table::{CellKind, Count};
use ryo_tree::FieldCode;
use ryo_validate::inbound::use_cases::validate::interface::ValidateUseCase;
use ryo_validate::{ValidateError, ValidateReport, ValidateRequest};
use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

/// Compile-time proof that `T: Send + Sync`.
const fn assert_send_sync<T>()
where
    T: Send + Sync,
{
}

/// Local counting scheduler recording every dispatched job and owner callback.
#[derive(Clone, Default)]
struct CountingScheduler {
    /// Total jobs executed through `spread`.
    jobs: Arc<AtomicUsize>,
    /// Total owner-thread callbacks executed through `on_owner`.
    owner_calls: Arc<AtomicUsize>,
}

impl SchedulerPort for CountingScheduler {
    fn spread<J, T, F>(&self, jobs: Vec<J>, work: F) -> Result<Spread<T>, SchedulerError>
    where
        J: Send,
        T: Send,
        F: Fn(JobNumber, J) -> T + Sync,
    {
        let mut values = Vec::with_capacity(jobs.len());
        for (idx, job) in jobs.into_iter().enumerate() {
            let _prev = self.jobs.fetch_add(1_usize, Ordering::Relaxed);
            let num = JobNumber::from(u32::try_from(idx).unwrap_or(u32::MAX));
            values.push(work(num, job));
        }
        Ok(Spread { values })
    }

    fn on_owner<T, F>(&self, work: F) -> Result<T, SchedulerError>
    where
        T: Send,
        F: FnOnce() -> T + Send,
    {
        let _prev = self.owner_calls.fetch_add(1_usize, Ordering::Relaxed);
        Ok(work())
    }

    fn spread_workers<T, F>(
        &self,
        limit: ryo_query::JobCount,
        work: F,
    ) -> Result<Spread<T>, SchedulerError>
    where
        T: Send,
        F: Fn(JobNumber, ryo_query::JobCount) -> T + Sync,
    {
        let active = u32::from(limit).min(1_u32);
        let share = ryo_query::JobCount::from(active);
        let slots = vec![share; usize::try_from(active).unwrap_or(0_usize)];
        self.spread(slots, work)
    }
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
    /// Number of times `query()` was invoked.
    calls: Arc<AtomicUsize>,
}

impl QueryUseCase for ScriptedQueryUseCase {
    fn query(&self, requests: Vec<QueryRequest>) -> Vec<Result<QueryReport, QueryError>> {
        let _prev = self.calls.fetch_add(1_usize, Ordering::Relaxed);
        requests
            .into_iter()
            .enumerate()
            .map(|(idx, _)| {
                if idx == 0_usize {
                    Ok(QueryReport::default())
                } else {
                    Err(QueryError::Execution {
                        reason: ryo_query::Message::from("scripted refusal"),
                    })
                }
            })
            .collect()
    }
}

/// Panicking `QueryUseCase` double verifying `Measured`'s drop guard still leaves `sdk.linter.lint`.
struct PanickingQueryUseCase;

impl QueryUseCase for PanickingQueryUseCase {
    fn query(&self, _requests: Vec<QueryRequest>) -> Vec<Result<QueryReport, QueryError>> {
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

/// Scripted `MemoryPort` counting `budget()` calls and returning configurable answers.
struct ScriptedMemoryPort {
    /// Number of times `budget()` has been invoked.
    budget_calls: Arc<AtomicUsize>,
    /// Whether `budget()` should return `Err(MemoryError::Unreadable)`.
    fail_budget: bool,
    /// First `budget()` return value in bytes.
    first_budget: u64,
    /// Subsequent `budget()` return value (used to prove second probe never happens).
    second_budget: u64,
    /// Resident bytes reported by `resident_bytes()`.
    resident: u64,
}

impl MemoryPort for ScriptedMemoryPort {
    fn budget(&self) -> Result<MemoryBytes, MemoryError> {
        let call = self.budget_calls.fetch_add(1_usize, Ordering::Relaxed);
        if self.fail_budget {
            return Err(MemoryError::Unreadable {
                reason: MemoryFailure::from(String::from("simulated sysinfo failure")),
            });
        }
        if call == 0_usize {
            Ok(MemoryBytes::from(self.first_budget))
        } else {
            Ok(MemoryBytes::from(self.second_budget))
        }
    }

    fn resident_bytes(&self) -> Result<MemoryBytes, MemoryError> {
        Ok(MemoryBytes::from(self.resident))
    }
}

/// Scenario exercised by one `CASES` row.
#[derive(Clone, Copy, Debug)]
enum RunCase {
    /// The same retained root must refresh its corpus and consult cache identity on each dispatch.
    RetainedRoot,
    /// `Linter` and `WorkerPool` are `Send + Sync`, `try_default` uses host parallelism,
    /// `From<Workers>` clamps to host CPU count, and empty `lint` returns empty without entering
    /// `sdk.linter.lint`.
    SendSyncPoolSizingAndEmptyLint,
    /// `Linter::instrumented` with `WorkerPool::from(Workers(2))` re-binds the pool to `kit` so
    /// scheduler points are emitted (M6).
    InstrumentedRebindsWorkersPool,
    /// `Measured::query` skips empty input, forwards one ordered batch with counts, and leaves its
    /// span even if the inner use case panics.
    MeasuredForwardingAndPanicGuard,
    /// `SdkRefusal` matches `fit.rs` for `Refused`, root vs external vs traced `Uncompilable`,
    /// root vs external `UnknownKind`, and `Ok`.
    RefusalMappingSpecParity,
    /// `SdkHeadings` judges with an empty kind vocabulary and formats errors through `RefusedQuery`.
    HeadingsSpecParity,
    /// `WorkerPool::over` and `WorkerPool::over_shared` dispatch work with exact call counts.
    WorkerPoolOverRunsOnCallerScheduler,
    /// `query::run` and `query::run_instrumented` execute over a real temporary disk repository.
    RunSucceedsOverDiskRepo,
    /// `query::run` refuses zero queries via `RunRequestSchema` (M5).
    RunRefusesEmptyQueries,
    /// `query::run` refuses a malformed query with `RowsError::Query`.
    RunRefusesInvalidQuery,
    /// A load refusal is validated on the instrumented linter's kit.
    LintRefusesUnknownRelation,
    /// `query::run` probes `memory.budget()` exactly once and enforces the captured limit.
    RunSingleProbeEnforcesCapturedBudget,
    /// `query::run` propagates a failing `memory.budget()` probe as `RowsError::Io { Memory }`.
    RunPropagatesMemoryProbeFailure,
    /// `LanguageRegistrations` rejects duplicate language names and conflicting named relations.
    RejectsDuplicateAndConflictingRegistrations,
}

/// Structured observation returned by each succeeding scenario (never a bare `bool`).
#[derive(Clone, Debug, PartialEq, Eq)]
enum RunVerdict {
    /// Retained root construction, refresh, and query counts.
    RetainedRoot {
        /// Times the root was built.
        builds: usize,
        /// Times the retained corpus was refreshed.
        rounds: usize,
        /// Times the retained query ran.
        queries: usize,
        /// Cumulative identity checks after the first and second queries.
        checks: [usize; 2],
        /// The first round returns the unmodified success.
        first_succeeded: bool,
        /// The second round replaces that success with the selected cache failure.
        second_refused: bool,
    },
    /// Pool sizing, clamping, and empty-batch measurement check.
    PoolAndEmpty {
        /// `try_default` worker count matches `host_parallelism()`.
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
    /// `Measured` forwarding and panic drop-guard check.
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
        /// `Ok` mapped to `Refusal::Unspanned`.
        ok_unspanned: bool,
    },
    /// `SdkHeadings` parity verdicts.
    HeadingsParity {
        /// Unknown kind passed headings (empty kind vocabulary) with exact column count and names.
        unknown_kind_headings: (&'static str, &'static str),
        /// Conflicting named relation refused.
        conflicting_named_refused: bool,
    },
    /// Exact scheduler counters observed on `WorkerPool::over` and `WorkerPool::over_shared`.
    SchedulerCounts {
        /// Exact `on_owner` count for 1-request `over` lint.
        over_owner_calls: usize,
        /// Exact `on_owner` count for 1-request `over_shared` lint.
        shared_owner_calls: usize,
    },
    /// Exact columns and row counts observed from `query::run` and `query::run_instrumented`.
    DiskRun {
        /// Exact projected column count matching `["name", "file", "span", "line", "column"]`.
        columns_match: bool,
        /// Total rows.
        total: usize,
        /// Returned rows.
        returned: usize,
        /// Whether `run_instrumented` emitted `rows` point on `kit`.
        instrumented_saw_rows: bool,
    },
}

/// Error kind checked for refusal, failure, and rejection cases.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum RunCaseError {
    /// Query validation or schema refusal (`RowsError::Query`).
    Query,
    /// Resident memory budget exceeded with exact single `budget()` probe.
    MemoryBudgetExceeded {
        /// Exact number of `budget()` probe invocations.
        budget_calls: usize,
        /// Budget enforced in `RowsError::MemoryBudgetExceeded`.
        enforced_budget: u64,
    },
    /// Memory probe I/O failure propagated as `RowsError::Io { what: Port::Memory }`.
    MemoryIoFailure {
        /// Exact number of `budget()` probe invocations.
        budget_calls: usize,
    },
    /// Registration bundle rejected duplicate language and conflicting named relation.
    RegistrationRejected {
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

/// Rows proving `query::run`, `Linter`, `WorkerPool`, `Measured`, `SdkRefusal`, `SdkHeadings`,
/// single memory probe, and `LanguageRegistrations`.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("a retained root refreshes and checks the selected cache on both rounds"),
        word: Word::Succeeds,
        input: || RunCase::RetainedRoot,
        expect: Expect::Value(RunVerdict::RetainedRoot {
            builds: 1_usize,
            rounds: 2_usize,
            queries: 2_usize,
            checks: [1_usize, 2_usize],
            first_succeeded: true,
            second_refused: true,
        }),
    },
    Case {
        name: CaseName(
            "Linter/WorkerPool Send+Sync, try_default host sizing, From<Workers> clamp, empty lint",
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
        name: CaseName("Linter::instrumented re-binds From<Workers> pool to session kit"),
        word: Word::Succeeds,
        input: || RunCase::InstrumentedRebindsWorkersPool,
        expect: Expect::Value(RunVerdict::ReboundScheduler { saw_on_owner: true }),
    },
    Case {
        name: CaseName("Measured forwards one ordered batch and leaves span on panic"),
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
        name: CaseName("SdkRefusal matches fit.rs for all ValidateError variants and origins"),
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
        name: CaseName("WorkerPool::over and over_shared dispatch exact owner calls"),
        word: Word::Succeeds,
        input: || RunCase::WorkerPoolOverRunsOnCallerScheduler,
        expect: Expect::Value(RunVerdict::SchedulerCounts {
            over_owner_calls: 1_usize,
            shared_owner_calls: 1_usize,
        }),
    },
    Case {
        name: CaseName("query::run and run_instrumented return tabular rows over disk repo"),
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
        name: CaseName("query::run refuses empty queries via RunRequestSchema"),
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
        name: CaseName("query::run refuses an invalid query"),
        word: Word::Refuses,
        input: || RunCase::RunRefusesInvalidQuery,
        expect: Expect::Error(RunCaseError::Query),
    },
    Case {
        name: CaseName("query::run probes memory.budget() once and enforces exact captured limit"),
        word: Word::Refuses,
        input: || RunCase::RunSingleProbeEnforcesCapturedBudget,
        expect: Expect::Error(RunCaseError::MemoryBudgetExceeded {
            budget_calls: 1_usize,
            enforced_budget: 1_u64,
        }),
    },
    Case {
        name: CaseName("query::run propagates failing memory.budget() probe as RowsError::Io"),
        word: Word::Fails,
        input: || RunCase::RunPropagatesMemoryProbeFailure,
        expect: Expect::Error(RunCaseError::MemoryIoFailure {
            budget_calls: 1_usize,
        }),
    },
    Case {
        name: CaseName(
            "LanguageRegistrations rejects duplicate languages and conflicting named relations",
        ),
        word: Word::Rejects,
        input: || RunCase::RejectsDuplicateAndConflictingRegistrations,
        expect: Expect::Error(RunCaseError::RegistrationRejected {
            duplicate_rejected: true,
            conflict_rejected: true,
        }),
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

/// A cache that loses its identity after the first corpus refresh.
#[derive(Clone, Default)]
struct RoundProbe {
    /// Number of refreshes observed by the shared probe.
    rounds: Arc<AtomicUsize>,
    /// Number of identity queries made by the router.
    checks: Arc<AtomicUsize>,
}

impl RoundCorpus for RoundProbe {
    fn begin_round(&self) {
        let _previous = self.rounds.fetch_add(1_usize, Ordering::Relaxed);
    }
}

impl CacheIdentity for RoundProbe {
    fn unidentified_reason(&self) -> Option<ryo_query::Message> {
        let _previous = self.checks.fetch_add(1_usize, Ordering::Relaxed);
        (self.rounds.load(Ordering::Relaxed) == 2_usize)
            .then(|| ryo_query::Message::from("identity lost"))
    }
}

/// A custom corpus and cache share one probe while the router reuses its original entry.
fn check_retained_root() -> RunVerdict {
    let probe = RoundProbe::default();
    let builds = AtomicUsize::default();
    let calls = Arc::new(AtomicUsize::default());
    let router = RootedQuery::new(
        PanickingQueryUseCase,
        |_| {
            let _previous = builds.fetch_add(1_usize, Ordering::Relaxed);
            RootEntry {
                use_case: ScriptedQueryUseCase {
                    calls: Arc::clone(&calls),
                },
                corpus: probe.clone(),
            }
        },
        probe.clone(),
    );
    let request = || empty_request(PathBuf::from("."), Corpus::Disk(CorpusListing::Walked));
    let first_succeeded = matches!(router.query(vec![request()]).as_slice(), [Ok(_)]);
    let first_checks = probe.checks.load(Ordering::Relaxed);
    let second_refused = matches!(
        router.query(vec![request()]).as_slice(),
        [Err(QueryError::Execution { reason })] if reason.as_ref() == "identity lost"
    );
    RunVerdict::RetainedRoot {
        builds: builds.load(Ordering::Relaxed),
        rounds: probe.rounds.load(Ordering::Relaxed),
        queries: calls.load(Ordering::Relaxed),
        checks: [first_checks, probe.checks.load(Ordering::Relaxed)],
        first_succeeded,
        second_refused,
    }
}

/// Checks `Send + Sync`, `try_default` host sizing, `From<Workers>` clamping, and empty lint.
fn check_send_sync_pool_sizing_and_empty_lint() -> RunVerdict {
    assert_send_sync::<Linter>();
    assert_send_sync::<Runner>();
    assert_send_sync::<WorkerPool>();
    let host = WorkerCount::from(u32::from(host_parallelism()));
    let kit = RecordingKit::default();
    let pool = WorkerPool::default_with(kit.clone());
    pool.verify().expect("default rayon pool");
    let default_matches_host = pool.workers() == host;

    let huge = Workers(NonZeroUsize::new(4096_usize).expect("non-zero"));
    let clamped = WorkerPool::from(huge);
    let clamped_matches_host = clamped.workers() == host;

    let checked_pool = WorkerPool::from(Workers(NonZeroUsize::new(1_usize).expect("non-zero")));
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
        crate::resources::query::cache::entry::off(),
        crate::resources::query::report::entry::off(),
    );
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
/// points on the caller's kit instead of dropping them via `InstrumentsOff`.
fn check_instrumented_rebinds_workers_pool() -> RunVerdict {
    let dir = tempfile::tempdir().expect("tempdir");
    fs::write(dir.path().join("a.txt"), "hello").expect("write");
    let kit = RecordingKit::default();
    let pool = WorkerPool::from(Workers(NonZeroUsize::new(2_usize).expect("non-zero")));
    let linter = Linter::instrumented(
        LanguageRegistrations::instrumented(kit.clone()),
        pool,
        crate::resources::query::cache::entry::off(),
        crate::resources::query::report::entry::off(),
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
        crate::resources::query::cache::entry::off(),
        crate::resources::query::report::entry::off(),
    );
    let mut request = empty_request(
        dir.path().to_path_buf(),
        Corpus::Disk(CorpusListing::Walked),
    );
    let id = ryo_plan::RuleId::try_from(ryo_plan::WrittenText::from(String::from("bad-rule")))
        .expect("rule id");
    let query = RyoQlQuery::try_from(QueryView::from(
        "let x = select id from \"unknown-relation\";\nemit x subject \"id\" key(\"id\");",
    ))
    .expect("non-blank query");
    let _previous = request.rules.insert(
        id.clone(),
        ryo_query::NamedQuery {
            query,
            applicability: ryo_query::QueryApplicability::Always,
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

/// Checks `Measured::query` empty bypass, ordered batch forwarding, and panic-safe leave guard.
fn check_measured_forwarding_and_panic_guard() -> RunVerdict {
    let calls = Arc::new(AtomicUsize::new(0_usize));
    let kit = RecordingKit::default();
    let measured = Measured {
        inner: ScriptedQueryUseCase {
            calls: Arc::clone(&calls),
        },
        kit: kit.clone(),
    };
    assert_eq!(measured.query(Vec::new()).len(), 0_usize);
    assert_eq!(calls.load(Ordering::Relaxed), 0_usize);

    let batch = vec![
        empty_request(PathBuf::from("."), Corpus::Given(Vec::new())),
        empty_request(PathBuf::from("."), Corpus::Given(Vec::new())),
    ];
    let answers = measured.query(batch);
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
    let panicking = Measured {
        inner: PanickingQueryUseCase,
        kit: panic_kit.clone(),
    };
    let caught = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        drop(panicking.query(vec![empty_request(
            PathBuf::from("."),
            Corpus::Given(Vec::new()),
        )]));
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

/// Evaluates `SdkRefusal` with one canned `ValidateUseCase` response.
fn eval_refusal(query: &RyoQlQuery, response: Result<ValidateReport, ValidateError>) -> Refusal {
    SdkRefusal::new(ScriptedValidator { response }).refusal(query, &[])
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
    query: &RyoQlQuery,
    message: &str,
    span: QuerySpan,
    origin: Attribution,
) -> Refusal {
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
fn eval_unknown_kind(query: &RyoQlQuery, origin: QueryOrigin, span: QuerySpan) -> Refusal {
    eval_refusal(
        query,
        Err(ValidateError::UnknownKind {
            reason: RefusalMessage::from(String::from("unknown kind")),
            origin: Attribution::Located(origin),
            span,
        }),
    )
}

/// Checks whether a `Refusal` is `Spanned` with `RefusedKind::Invalid` and expected span/origin.
fn is_invalid_refusal(res: &Refusal, span: QuerySpan, origin: &Attribution) -> bool {
    matches!(
        res,
        Refusal::Spanned(err)
            if err.kind == RefusedKind::Invalid && err.span == span && err.origin == *origin
    )
}

/// Checks `SdkRefusal` mapping parity with `fit.rs` across all `ValidateError` cases and origins.
fn check_refusal_mapping_spec_parity() -> RunVerdict {
    let text =
        "let f = select path from \"filesystem.file\";\nemit f subject \"path\" key(\"path\");";
    let query = RyoQlQuery::try_from(QueryText::from(String::from(text))).expect("valid query");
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
            steps: ryo_operators::StepCount::from(1_u64),
            relations: Vec::new(),
            operators: Vec::new(),
        }),
    );
    let unlocated = Attribution::Unlocated;
    let ext_attr = Attribution::Located(external.clone());
    let traced_attr = Attribution::Located(traced);

    RunVerdict::RefusalParity {
        refused_exact: from_refused == Refusal::Spanned(refused),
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
        ok_unspanned: from_ok == Refusal::Unspanned,
    }
}

/// Checks `SdkHeadings` judges with an empty kind vocabulary and refuses conflicting named schemas.
fn check_headings_spec_parity() -> RunVerdict {
    let kit = InstrumentsOff;
    let syntax = SharedSyntax(Arc::new(DocumentSyntaxService::<
        SdkSyntaxEnv<InstrumentsOff>,
    >::new(
        ryo_ryoql::ProgramTextService::new(
            ryo_ryoql::ProgramLineService::new(
                ryo_ryoql::QuerySyntaxService::new(ryo_ryoql::QueryTokensService::new(kit), kit),
                ryo_ryoql::QueryTokensService::new(kit),
                kit,
            ),
            ryo_ryoql::ProgramIdentityService::new(kit),
            kit,
        ),
        kit,
    )));
    let operators = OperatorCatalogService::new(ryo_operators::OperatorItems::all(), kit);
    let check = SharedCheck(Arc::new(CheckService::<SdkCheckEnv<InstrumentsOff>>::new(
        syntax,
        CatalogService,
        operators.clone(),
        ryo_ryoql::ConditionSitesService::new(kit),
        ryo_ryoql::ObservationInputsService::new(kit),
        ryo_ryoql::ValidationService::new(CatalogService, operators.clone(), kit),
        kit,
    )));
    let lower = SharedLower(Arc::new(LowerService::<SdkLowerEnv<InstrumentsOff>>::new(
        LowerParts {
            catalog: CatalogService,
            operators: operators.clone(),
            expand: super::composition::expansion(operators.clone(), kit),
            kind_check: ryo_plan::KindCheckService::new(
                CatalogService,
                CompareService::new(ryo_operators::FunctionItems::all(), kit),
                kit,
            ),
            typing: ryo_plan::TypingService::new(
                CatalogReader::new(CatalogService, kit),
                DescriptionReader::new(DescriptionService, kit),
                ryo_relations::terms::service::VocabularyReader::new(kit),
                kit,
            ),
            passes: PassesService::new(kit),
            partition: PartitionService::new(kit),
            instruments: kit,
        },
    )));
    let headings = SdkHeadings::new(check, lower, Vec::new());
    let unknown_kind_query = RyoQlQuery::try_from(QueryText::from(String::from(
        "let bad = select file, span from \"syntax-tree\" where kind = \"nonexistent-kind\";\nemit bad subject \"file\" key(\"span\");",
    )))
    .expect("query parses");
    let resolved_headings: Vec<String> = headings
        .headings(&unknown_kind_query)
        .expect("SdkHeadings uses empty kind vocabulary so unknown kind passes headings")
        .into_iter()
        .map(|heading| heading.as_ref().to_owned())
        .collect();
    let unknown_kind_headings = match resolved_headings.as_slice() {
        [first, second] if first == "file" && second == "span" => ("file", "span"),
        _ => ("unexpected", "unexpected"),
    };

    // Conflicting named declarations across two LanguageConnections must be refused.
    let conn_a = ryo_language::LanguageConnection::new(
        LanguageName::from(String::from("lang-a")),
        LanguageBuild::from(String::from("1.0")),
        NumberedWalk::from_walk(
            NamedWalkA,
            ryo_language::DictionaryFactory::new(InstrumentsOff),
            InstrumentsOff,
        )
        .expect("walk a"),
        MiniProjectEngine,
    );
    let conn_b = ryo_language::LanguageConnection::new(
        LanguageName::from(String::from("lang-b")),
        LanguageBuild::from(String::from("1.0")),
        NumberedWalk::from_walk(
            NamedWalkB,
            ryo_language::DictionaryFactory::new(InstrumentsOff),
            InstrumentsOff,
        )
        .expect("walk b"),
        MiniProjectEngine,
    );
    let conflicting_named_refused = matches!(
        &collect_named_declarations(&[conn_a, conn_b]),
        Err(reason) if !reason.as_ref().is_empty()
    );

    RunVerdict::HeadingsParity {
        unknown_kind_headings,
        conflicting_named_refused,
    }
}

/// Checks `WorkerPool::over` and `WorkerPool::over_shared` dispatch exact owner counts.
fn check_worker_pool_over() -> RunVerdict {
    let dir = tempfile::tempdir().expect("tempdir");
    fs::write(dir.path().join("hello.txt"), "hello").expect("write file");
    let sched_a = CountingScheduler::default();
    let linter_a = Linter::new(
        LanguageRegistrations::default(),
        WorkerPool::over(sched_a.clone(), WorkerCount::from(2_u32)),
        crate::resources::query::cache::entry::off(),
    );
    let request = empty_request(
        dir.path().to_path_buf(),
        Corpus::Disk(CorpusListing::Walked),
    );
    let ans_a = linter_a.lint(vec![request.clone()]);
    assert_eq!(ans_a, vec![Ok(QueryReport::default())]);

    let sched_b = CountingScheduler::default();
    let shared_pool = WorkerPool::over(sched_b.clone(), WorkerCount::from(2_u32));
    let linter_b = Linter::new(
        LanguageRegistrations::default(),
        shared_pool,
        crate::resources::query::cache::entry::off(),
    );
    let ans_b = linter_b.lint(vec![request]);
    assert_eq!(ans_b, vec![Ok(QueryReport::default())]);

    RunVerdict::SchedulerCounts {
        over_owner_calls: sched_a.owner_calls.load(Ordering::Relaxed),
        shared_owner_calls: sched_b.owner_calls.load(Ordering::Relaxed),
    }
}

/// Minimal real `WalkUseCase` recognizing `.mini` files and emitting one `FunctionRow` per
/// whitespace-delimited token.
#[derive(Clone, Copy)]
struct MiniWalk<K> {
    /// Worker instrumentation type for the fixture.
    fills: ryo_language::FillService<K, CatalogService>,
}

/// Per-file state lent to `MiniWalk`'s fillers.
struct MiniFileState<'f, K> {
    /// Finished syntax tree for this file.
    tree: &'f FileTree<K>,
    /// Stable file identifier.
    file: FileId,
    /// Raw source bytes.
    source: &'f [u8],
}

/// Filler writing `FunctionRow`s from every token of kind `2`.
struct MiniFunctionItem<K>(core::marker::PhantomData<K>);

ryo_language::fills! {
    MiniFunctionItem<K> => Function, walk(MiniWalk<K>) |file, words, rows| {
        for idx in 0_usize..usize::from(file.tree.element_count()) {
            let at = Position::from(u32::try_from(idx).unwrap_or(u32::MAX));
            if file.tree.form_of(at) == ElementForm::Token
                && file.tree.kind_of(at) == KindBits::from(2_u16)
            {
                let span = file.tree.span_of(at);
                let start = usize::try_from(u32::from(span.start)).unwrap_or(0_usize);
                let end = usize::try_from(u32::from(span.end)).unwrap_or(start);
                let text = file.source.get(start..end).unwrap_or(&[]);
                let sym = Symbol::from(u32::from(words.intern(TextBytes::from(text))));
                rows.write(FunctionRow {
                    id: CellsService.node_id(file.file, at),
                    name: sym,
                    file: file.file,
                    span,
                });
            }
        }
    }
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

impl<K: Instruments> Fillers for MiniWalk<K> {
    type Instruments = K;
    type File<'f> = MiniFileState<'f, K>;
    type Renderer = ryo_language::NoSyntaxRenderer;
    fn renderer(&self) -> &Self::Renderer {
        &ryo_language::NoSyntaxRenderer
    }
    ryo_language::each_relation!(all_but_mini);

    fn function(
        &self,
        file: &mut Self::File<'_>,
        words: &mut Dictionary<K>,
        demand: &Demand,
        rows: &mut impl Rows<FunctionRow>,
    ) -> Fill {
        self.fills
            .filled::<MiniFunctionItem<K>>(file, words, demand, rows)
    }

    fn completeness(&self, _file: &Self::File<'_>) -> FileCompleteness {
        FileCompleteness {
            syntax: SyntaxCompleteness::Complete,
            lexical: SyntaxCompleteness::Complete,
        }
    }

    fn coverage(&self, relation: Relation) -> Coverage {
        if relation == Relation::Function
            || DescriptionService.provenance_of(relation) == Provenance::Engine
        {
            Coverage::Answers
        } else {
            Coverage::Absent(AbsenceCause::NoSuchConstruct)
        }
    }

    fn fills_are_complete(&self, _file: &Self::File<'_>) -> FillCompleteness {
        FillCompleteness::Complete
    }

    fn named<Sink>(&self) -> ryo_language::NamedFills<Self, Sink>
    where
        Sink: ryo_language::TableFill + ?Sized,
    {
        ryo_language::NamedFills::Unsupported
    }

    fn notes(&self) -> ryo_language::FileNotes<Self> {
        ryo_language::FileNotes::FromFile(|_, out| {
            *out = Bytes::default();
        })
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

impl<K: Instruments> WalkUseCase for MiniWalk<K> {
    type Scratch = ();
    fn reset_after_file(&self, scratch: &mut Self::Scratch) {
        scratch.reset_after_file();
    }
    const KIND_COUNT: Count = ryo_table::table::service::count_from_le_bytes(3_usize.to_le_bytes());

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
        if std::path::Path::new(path.as_ref())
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

    fn unknown_reasons(&self) -> &'static [UnknownName] {
        &[]
    }

    fn uses_project(&self) -> ProjectUse {
        ProjectUse::Ignores
    }

    fn walk(
        &self,
        request: WalkRequest<'_>,
        tree: &mut FileTreeWriter<'_, K>,
        _scratch: &mut Self::Scratch,
        visit: &mut impl ParsedVisit<Self>,
    ) -> Result<(), WalkError> {
        let raw: &[u8] = request.source.into();
        let end = Offset::from(u32::try_from(raw.len()).unwrap_or(u32::MAX));
        tree.enter_node(KindBits::from(1_u16), NO_FIELD, Offset::from(0_u32));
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
        let finished = ryo_tree::tree_write::service::finished(tree);
        let mut state = MiniFileState {
            tree: finished,
            file: request.file,
            source: raw,
        };
        visit.visit(ParsedFile {
            file: request.file,
            path: request.path,
            tree: finished,
            source: request.source,
            state: &mut state,
        });
        Ok(())
    }
}

/// Named relation declaration A: `shared.rel(a: symbol)`.
static NAMED_A: std::sync::LazyLock<[FileRelation; 1]> = std::sync::LazyLock::new(|| {
    static COLS: std::sync::LazyLock<[ryo_language::FileColumn; 1]> =
        std::sync::LazyLock::new(|| {
            [ryo_language::FileColumn {
                name: ryo_relations::NameRef::from("a"),
                kind: CellKind::Symbol,
            }]
        });
    [FileRelation {
        name: ryo_relations::NameRef::from("shared.rel"),
        columns: &*COLS,
    }]
});

/// Named relation declaration B: `shared.rel(a: number)` (conflicting column type!).
static NAMED_B: std::sync::LazyLock<[FileRelation; 1]> = std::sync::LazyLock::new(|| {
    static COLS: std::sync::LazyLock<[ryo_language::FileColumn; 1]> =
        std::sync::LazyLock::new(|| {
            [ryo_language::FileColumn {
                name: ryo_relations::NameRef::from("a"),
                kind: CellKind::Number,
            }]
        });
    [FileRelation {
        name: ryo_relations::NameRef::from("shared.rel"),
        columns: &*COLS,
    }]
});

/// Helper walk declaring `NAMED_A`.
struct NamedWalkA;
/// Helper walk declaring `NAMED_B` (incompatible with `NAMED_A`).
struct NamedWalkB;

macro_rules! impl_named_stub_walk {
    ($ty:ident, $named:ident) => {
        impl Fillers for $ty {
            type Instruments = InstrumentsOff;
            type File<'f> = ();
            type Renderer = ryo_language::NoSyntaxRenderer;
            fn renderer(&self) -> &Self::Renderer {
                &ryo_language::NoSyntaxRenderer
            }
            ryo_language::each_relation!(ryo_language::no_fillers);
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
            fn named<Sink>(&self) -> ryo_language::NamedFills<Self, Sink>
            where
                Sink: ryo_language::TableFill + ?Sized,
            {
                ryo_language::NamedFills::Unsupported
            }
            fn notes(&self) -> ryo_language::FileNotes<Self> {
                ryo_language::FileNotes::FromFile(|_, out| {
                    *out = Bytes::default();
                })
            }
            fn spells(&self, _kind: KindBits) -> TextCarriage {
                TextCarriage::Omitted
            }
            fn vocabulary(&self) -> WalkVocabulary {
                WalkVocabulary {
                    kinds: WalkKinds(vec![NameText::from("blank")]),
                    fields: FieldNames(vec![NameText::from("")]),
                    fixed: FixedNames(Vec::new()),
                }
            }
        }
        impl WalkUseCase for $ty {
            type Scratch = ();
            fn reset_after_file(&self, scratch: &mut Self::Scratch) {
                scratch.reset_after_file();
            }
            const KIND_COUNT: Count =
                ryo_table::table::service::count_from_le_bytes(1_usize.to_le_bytes());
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
                &*$named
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
            fn unknown_reasons(&self) -> &'static [UnknownName] {
                &[]
            }
            fn uses_project(&self) -> ProjectUse {
                ProjectUse::Ignores
            }
            fn walk(
                &self,
                _request: WalkRequest<'_>,
                _tree: &mut FileTreeWriter<'_, InstrumentsOff>,
                _scratch: &mut Self::Scratch,
                _visit: &mut impl ParsedVisit<Self>,
            ) -> Result<(), WalkError> {
                Ok(())
            }
        }
    };
}

impl_named_stub_walk!(NamedWalkA, NAMED_A);
impl_named_stub_walk!(NamedWalkB, NAMED_B);

/// No-op [`ProjectEngine`] paired with [`MiniWalk`].
struct MiniProjectEngine;

impl ProjectEngine for MiniProjectEngine {
    fn coverage(&self, _relation: Relation) -> Coverage {
        Coverage::Absent(AbsenceCause::NoSuchConstruct)
    }

    fn per_file_support(&self) -> ryo_language::PerFileSupport {
        ryo_language::PerFileSupport::Unsupported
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
        _symbols: &mut ryo_language::Symbols,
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
        _symbols: &mut ryo_language::Symbols,
        _out: &mut dyn RowWriter,
    ) -> Result<Resolved, ProjectError> {
        Ok(Resolved::default())
    }

    fn project_entries(&self, _request: &ProjectRequest<'_>, _entries: &mut ProjectEntries) {}
}

/// Registers the disk fixture with the caller's measurement kit.
fn mini_languages<K>(kit: K) -> LanguageRegistrations<K>
where
    K: Instruments,
{
    let mut languages = LanguageRegistrations::instrumented(kit);
    let _ordinal = languages
        .register_provider(|worker, dictionaries, registrar| {
            let numbered = NumberedWalk::from_walk(
                MiniWalk {
                    fills: ryo_language::FillService::new(CatalogService, worker.clone()),
                },
                dictionaries,
                worker,
            )?;
            Ok(ryo_language::LanguageRegistration::register(
                registrar,
                LanguageName::from(String::from("mini")),
                LanguageBuild::from(String::from("mini-test")),
                numbered,
                MiniProjectEngine,
            ))
        })
        .expect("unique registration");
    languages
}

/// Checks `query::run` and `query::run_instrumented` over a real temporary disk repository.
fn check_run_over_disk_repo() -> RunVerdict {
    let dir = tempfile::tempdir().expect("tempdir");
    fs::write(dir.path().join("alpha.mini"), "fn_alpha").expect("write alpha");
    fs::write(dir.path().join("beta.mini"), "fn_beta").expect("write beta");
    let query = RyoQlQuery::try_from(QueryText::from(String::from(
        "let fns = select name, file, span from \"function\";\nemit fns subject \"file\" key(\"span\");",
    )))
    .expect("valid query");
    let runner = Runner::new(
        mini_languages(InstrumentsOff),
        WorkerPool::current_thread(InstrumentsOff),
        MemoryBudget::Unbounded,
    );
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
        MemoryBudget::Unbounded,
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
    let instrumented_saw_rows = events.iter().any(|entry| entry.name == "query.rows");

    let cols: Vec<&str> = report.columns.iter().map(AsRef::as_ref).collect();
    RunVerdict::DiskRun {
        columns_match: cols == vec!["name", "file", "span", "line", "column"],
        total: usize::from(report.total),
        returned: report.rows.len(),
        instrumented_saw_rows,
    }
}

/// Exercises single-probe memory budget enforcement and probe-failure propagation.
fn check_memory_probe_case(fail_budget: bool) -> Result<RunVerdict, RunCaseError> {
    let dir = tempfile::tempdir().expect("tempdir");
    fs::write(dir.path().join("sample.txt"), "content").expect("write sample");
    let query = RyoQlQuery::try_from(QueryText::from(String::from(
        "let files = select path from \"filesystem.file\";\nemit files subject \"path\" key(\"path\");",
    )))
    .expect("valid query");
    let budget_calls = Arc::new(AtomicUsize::new(0_usize));
    let memory_double = ScriptedMemoryPort {
        budget_calls: Arc::clone(&budget_calls),
        fail_budget,
        first_budget: 1_u64,
        second_budget: u64::MAX,
        resident: 64_u64,
    };
    let pool = WorkerPool::current_thread(InstrumentsOff);
    let runner = build_runner_with_memory(
        connect(),
        LanguageRegistrations::<InstrumentsOff>::default(),
        pool,
        memory_double,
    );
    let result = runner.run(RunRequest {
        root: dir.path().to_path_buf(),
        queries: vec![query],
        limit: RowLimit::default(),
    });
    match result {
        Err(RowsError::MemoryBudgetExceeded { budget, .. }) => {
            Err(RunCaseError::MemoryBudgetExceeded {
                budget_calls: budget_calls.load(Ordering::Relaxed),
                enforced_budget: u64::from(budget),
            })
        }
        Err(RowsError::Io {
            what: Port::Memory, ..
        }) => Err(RunCaseError::MemoryIoFailure {
            budget_calls: budget_calls.load(Ordering::Relaxed),
        }),
        other => panic!("unexpected memory probe outcome: {other:?}"),
    }
}

/// Checks duplicate language and conflicting named-relation rejection in `LanguageRegistrations`.
fn check_registration_rejections() -> Result<RunVerdict, RunCaseError> {
    let mut bundle = LanguageRegistrations::<InstrumentsOff>::default();
    let invalid = ryo_language::FixedNamesError::Empty {
        place: ryo_language::FixedWord::from(0_u32),
    };
    assert_eq!(
        bundle.register_provider(|_, _, _| Err(invalid)),
        Err(RegistrationError::FixedNames(invalid))
    );
    let first = bundle.register_walk(
        LanguageName::from(String::from("lang-a")),
        LanguageBuild::from(String::from("1.0")),
        |_| NamedWalkA,
        |_| MiniProjectEngine,
    );
    assert!(
        matches!(first, Ok(number) if u32::from(number) == 0_u32),
        "first registration must yield ordinal 0"
    );

    let duplicate = bundle.register_walk(
        LanguageName::from(String::from("lang-a")),
        LanguageBuild::from(String::from("2.0")),
        |_| NamedWalkA,
        |_| MiniProjectEngine,
    );
    let duplicate_rejected = matches!(
        &duplicate,
        Err(RegistrationError::DuplicateLanguage { name }) if name.as_ref() == "lang-a"
    );

    let conflict = bundle.register_walk(
        LanguageName::from(String::from("lang-b")),
        LanguageBuild::from(String::from("1.0")),
        |_| NamedWalkB,
        |_| MiniProjectEngine,
    );
    let conflict_rejected = matches!(
        &conflict,
        Err(RegistrationError::ConflictingNamedRelation { relation, .. })
            if relation.as_ref() == "shared.rel"
    );

    Err(RunCaseError::RegistrationRejected {
        duplicate_rejected,
        conflict_rejected,
    })
}

/// Runs one test scenario.
fn subject(case: RunCase) -> Result<RunVerdict, RunCaseError> {
    match case {
        RunCase::RetainedRoot => Ok(check_retained_root()),
        RunCase::SendSyncPoolSizingAndEmptyLint => Ok(check_send_sync_pool_sizing_and_empty_lint()),
        RunCase::InstrumentedRebindsWorkersPool => Ok(check_instrumented_rebinds_workers_pool()),
        RunCase::MeasuredForwardingAndPanicGuard => Ok(check_measured_forwarding_and_panic_guard()),
        RunCase::RefusalMappingSpecParity => Ok(check_refusal_mapping_spec_parity()),
        RunCase::HeadingsSpecParity => Ok(check_headings_spec_parity()),
        RunCase::WorkerPoolOverRunsOnCallerScheduler => Ok(check_worker_pool_over()),
        RunCase::RunSucceedsOverDiskRepo => Ok(check_run_over_disk_repo()),
        RunCase::RunRefusesEmptyQueries => {
            let dir = tempfile::tempdir().expect("tempdir");
            let pool = WorkerPool::current_thread(InstrumentsOff);
            let runner = Runner::new(
                LanguageRegistrations::<InstrumentsOff>::default(),
                pool,
                MemoryBudget::Unbounded,
            );
            match runner.run(RunRequest {
                root: dir.path().to_path_buf(),
                queries: Vec::new(),
                limit: RowLimit::default(),
            }) {
                Err(RowsError::Query { .. }) => Err(RunCaseError::Query),
                other => panic!("expected RowsError::Query for 0 queries, got {other:?}"),
            }
        }
        RunCase::LintRefusesUnknownRelation => check_lint_refuses_unknown_relation(),
        RunCase::RunRefusesInvalidQuery => {
            let dir = tempfile::tempdir().expect("tempdir");
            let query = RyoQlQuery::try_from(QueryText::from(String::from(
                "let bad = select path from \"no-such-relation\";\nemit bad subject \"path\" key(\"path\");",
            )))
            .expect("non-blank");
            let pool = WorkerPool::current_thread(InstrumentsOff);
            let runner = Runner::new(
                LanguageRegistrations::<InstrumentsOff>::default(),
                pool,
                MemoryBudget::Unbounded,
            );
            match runner.run(RunRequest {
                root: dir.path().to_path_buf(),
                queries: vec![query],
                limit: RowLimit::default(),
            }) {
                Err(RowsError::Query { .. }) => Err(RunCaseError::Query),
                other => panic!("expected RowsError::Query, got {other:?}"),
            }
        }
        RunCase::RunSingleProbeEnforcesCapturedBudget => check_memory_probe_case(false),
        RunCase::RunPropagatesMemoryProbeFailure => check_memory_probe_case(true),
        RunCase::RejectsDuplicateAndConflictingRegistrations => check_registration_rejections(),
    }
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, subject);
}

#[test]
fn refuses() {
    run(CASES, Word::Refuses, subject);
}

#[test]
fn fails() {
    run(CASES, Word::Fails, subject);
}

#[test]
fn rejects() {
    run(CASES, Word::Rejects, subject);
}

/// Verify the actual worker graph chosen by this composition root. Every
/// handle borrowing worker storage must stay on the worker that owns it.
type LocalStore = <<super::composition::SdkScanEnv<InstrumentsOff> as ryo_engine::ScanEnv>::Stores as ryo_table::StoreFactory>::Store;
static_assertions::assert_not_impl_any!(LocalStore: Send);
static_assertions::assert_not_impl_any!(<LocalStore as ryo_table::PackTables>::Table: Send);
static_assertions::assert_not_impl_any!(<LocalStore as ryo_table::Tables>::Reader<'static>: Send);
static_assertions::assert_not_impl_any!(<LocalStore as ryo_table::Tables>::Writer: Send);
static_assertions::assert_not_impl_any!(<LocalStore as ryo_table::Tables>::Filler: Send);
static_assertions::assert_not_impl_any!(<LocalStore as ryo_table::Tables>::Prepared: Send);
static_assertions::assert_not_impl_any!(<LocalStore as ryo_table::Tables>::Validated: Send);
static_assertions::assert_not_impl_any!(<LocalStore as ryo_table::Tables>::DistinctKeys: Send);
static_assertions::assert_not_impl_any!(<LocalStore as ryo_table::Tables>::Pieces<'static>: Send);
static_assertions::assert_impl_all!(<LocalStore as ryo_table::PackTables>::Packed: Send, Sync);
static_assertions::assert_impl_all!(<LocalStore as ryo_table::Tables>::Answers: Send, Sync);
