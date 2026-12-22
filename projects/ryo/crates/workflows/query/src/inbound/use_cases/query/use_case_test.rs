//! Pipeline lifecycle, multi-worker determinism, cache invalidation, tabular rows projection,
//! and behavioral proofs for the unified [`super::interface::QueryUseCase`].

use super::errors::QueryError;
use super::fixtures;
use super::fixtures::contract::{self, CASES};
use super::fixtures::{CountingKernelLoad, DummyMissing, FakeScan, HarnessOptions, ScanBehavior};
use super::interface::QueryUseCase;
use super::types::BatchQueryRequests;
use super::types::{
    BatchQueryRequest, Boundary, CacheSelection, ClosedWorkersLimit, CorpusSelection, DiskListing,
    ExecutableMode, FailedPort, InlineSource, MaxRows, MemorySelection, PackCacheSelection,
    ProjectInventory, ProjectRepository, QueryBuildIdentity, QueryBuildTag, QueryCacheKeepOutcome,
    QueryCachePersistence, QueryCell, QueryConfig, QueryCorpus, QueryCrossFileWiring,
    QueryDiagnostic, QueryEvaluateWiring, QueryEvaluation, QueryFiles, QueryHeadingsSelection,
    QueryKeptScope, QueryLanguage, QueryLanguages, QueryLocations, QueryMemoryBytes, QueryNumber,
    QueryPacks, QueryPrograms, QueryProjectAuthority, QueryProjectScope, QueryProjects,
    QueryReaders, QueryReport, QueryScopeKey, QuerySlot, QuerySourceBody, QuerySources,
    QueryTransfer, QueryValueText, QueryWiring, QueryWorkers, QueryWorkersSetup,
    RefusalAttribution, RefusalSelection, RuleObservation, RuleProducers, RunRequest,
    SchedulerSelection, SelectedHeadings, SessionReportOutput, SessionReportSelection,
    UnclaimedFiles, UnspannedRefusal,
};
use crate::application::budget::factory as budget_factory;
use crate::application::budget::types::BudgetLimit;
use crate::application::pipeline::concepts::slot_observer::factory as slot_observer_factory;
use crate::application::pipeline::errors::PipelineError;
use crate::application::pipeline::factory as pipeline_factory;
use crate::application::pipeline::types::{
    CorePipelineParts, Engines, Inventory, Loading, Port as InternalPort, Reporting, RuleSelection,
    SelectedCache, SelectedCorpus, SelectedRefusal, SelectedRuntime, SelectedSessionReport,
    SelectedStorage, UnclaimedPolicy,
};
use crate::application::spread::factory as spread_factory;
use crate::application::spread::types::ShardCap;
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::cases_test::catalog as catalog_factory;
use crate::cases_test::cross_file_parts;
use crate::cases_test::full_stack;
use crate::cases_test::full_stack::FullProgramsLoad;
use crate::cases_test::language::EmptyLanguage;
use crate::cases_test::loader as loader_factory;
use crate::cases_test::plan as plan_factory;
use crate::cases_test::route as route_factory;
use crate::cases_test::snapshots as snapshots_factory;
use crate::cases_test::tables::Store as FakeStore;
use crate::cases_test::visit as visit_factory;
use crate::domain::admit::types::HostRowNumber;
use crate::domain::decode::factory as decode_factory;
use crate::domain::decode::types::QueryPlurality;
use crate::domain::route::factory as domain_route_factory;
use crate::domain::route::interface::RouteServicePort;
use crate::outbound::cache::errors::CacheError;
use crate::outbound::cache::fixtures::fake::CacheFake;
use crate::outbound::cache::types::{CacheDirectory, CacheFailure};
use crate::outbound::corpus::adapters::ignore::factory as ignore_corpus;
use crate::outbound::corpus::fixtures::fake::CorpusFake;
use crate::outbound::corpus::types::{
    CorpusFile, FileExecutable, OwnedFileBytes, ReadFailure, SkippedDirectories,
};
use crate::outbound::load::adapters::programs::factory as programs_load;
use crate::outbound::load::interface::LoadOutboundPort;
use crate::outbound::load::types::{LoadPackFault, PackCachePolicy, PackKeyBytes};
use crate::outbound::memory::errors::MemoryError;
use crate::outbound::memory::fixtures::fake::MemoryFake;
use crate::outbound::memory::interface::MemoryOutboundPort;
use crate::outbound::memory::types::{MemoryBytes, MemoryFailure, SelectedMemory};
use crate::outbound::path_globs::adapters::globset::factory as globset_globs;
use crate::outbound::query_headings::adapters::empty::factory as empty_headings;
use crate::outbound::query_headings::fixtures::fake::QueryHeadingsFake;
use crate::outbound::query_headings::types::Message;
use crate::outbound::refusal::fixtures::fake::RefusalFake;
use crate::outbound::refusal::types::Refusal;
use crate::outbound::scheduler::adapters::{
    rayon_over::factory as rayon_scheduler, sequential::factory as sequential_scheduler,
};
use crate::outbound::scheduler::fixtures::fake::SchedulerFake;
use crate::outbound::scheduler::types::{SelectedScheduler, WorkerCount, WorkersAsked};
use crate::outbound::session_report::fixtures::events::Events;
use crate::outbound::session_report::fixtures::fake::SessionReportFake;
use instrumentation::recording::Recorder;
use instrumentation::{Instruments, Off};
use ryo_engine::answers::types::RowKeeping;
use ryo_engine::completeness::types::CompletenessParts;
use ryo_engine::cross_file::interface::CrossFileServicePort;
use ryo_engine::cross_file::types::CrossFileWorkers;
use ryo_engine::file_visit::interface::FileVisitServicePort;
use ryo_engine::rule_budget::interface::RuleBudgetServicePort;
use ryo_engine::rule_budget::types::BudgetCheck;
use ryo_engine::scan_family::interface::ScanFamilyServicePort;
use ryo_engine::whole_file_openers::interface::WholeFileOpenersServicePort;
use ryo_language::author::types::{Bytes, FilePath, GivenProjectInventory, RootPath};
use ryo_plan::lower::errors::WrittenText;
use ryo_programs::load::interface::LoadServicePort as _;
use ryo_relations::description::types::{
    HostColumnName, HostKind, HostRelationName, HostedRelation, LanguageName,
};
use ryo_ryoql::check::types::{RefusedKind, RefusedQuery};
use ryo_ryoql::query_tokens::types::{
    Attribution, ByteOffset, ObservationName, QuerySpan, QueryView, RefusalMessage,
};
use ryo_ryoql::ryo_ql_syntax::schema::RyoQlQuery;
use ryo_symbols::intern::interface::InternServicePort;
use ryo_table::table::types::{ColumnName, Count, RowCount};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use tempfile::TempDir;

/// Distinct lifecycle scenario executed by [`run_scenario`].
#[derive(Clone, Copy, Debug)]
enum Scenario {
    ColdRunEmitsRows,
    WarmReplaySkipsLoadAndScan,
    SingleFileEditInvalidatesCache,
    FailedPublishReturnsComputedRows,
    RayonMultiWorkerDeterminism,
    CacheLookupDegradesToMiss,
    UnknownSourceLanguageRefused,
    SpannedRuleRefusal,
    RefusedDiskRequests,
    SchedulerFailure,
    ProjectOnlyFilesystemFile,
    MixedClaimedAndUnclaimedLanguageFilled,
    RowsWithinBudgetTruncatesToLimit,
    RowsZeroFilesPreservesHeadings,
    RowsOverBudgetBeforeRun,
    RowsOverBudgetAfterRun,
    RowsRefusedSecondQuerySkipsMemory,
    RowsTwelveQueriesKeepInputOrder,
    RowsMemoryProbeFailure,
    BudgetAndSessionReportDelegation,
    CrateFactoryEndToEnd,
    FixedBudgetProbeErrorPropagates,
    MidExecutionCrossFileBudgetViolation,
    RowsDuplicateKeyRetentionAndCacheIsolation,
    MismatchedDiskRootRejected,
    DynamicDiskMultiRoot,
    PersistentCacheRoundTripAndErrors,
    SchedulerVerifyAndClosedWorkersCap,
    TypedRoundTallyAndNodeCountersEvent,
    SingleProbeMemoryBudgetAcrossCrossFileRun,
    MapDuplicateHostRelation,
    MapHostCellKind,
    MapHostRowWidth,
    MapIo,
    MapMissingParameter,
    MapObservationBindings,
    MapPathNotText,
    MapRowsLanguageRefusal,
    MapUnrunnable,
}

/// Observable summary compared by value in `Expect::Value`.
#[derive(Clone, Debug, PartialEq, Eq)]
struct OutcomeSummary {
    numbers: Vec<i64>,
    load_calls: usize,
    scan_calls: usize,
}

/// Extracts sorted integer subjects from a [`QueryReport`].
fn sorted_numbers(report: &QueryReport) -> Vec<i64> {
    let mut out: Vec<i64> = report
        .rows
        .iter()
        .filter_map(|row| match row.subject {
            QuerySlot::Value(QueryCell::Number(QueryNumber(num))) => Some(num),
            QuerySlot::Value(
                QueryCell::File(_)
                | QueryCell::Node(_)
                | QueryCell::Span(_)
                | QueryCell::Symbol(_)
                | QueryCell::Flag(_),
            )
            | QuerySlot::Nothing => None,
        })
        .collect();
    out.sort_unstable();
    out
}

/// Builds the canonical spanned [`RefusedQuery`] used for refusal cases.
fn spanned_refusal() -> RefusedQuery {
    RefusedQuery {
        kind: RefusedKind::Syntax,
        message: RefusalMessage::from("syntax fault".to_owned()),
        span: QuerySpan {
            start: ByteOffset::from(0_usize),
            end: ByteOffset::from(6_usize),
        },
        origin: Attribution::Unlocated,
    }
}

/// Builds an uncached `LoadOutboundPort` over `full_stack::FullProgramsLoad`.
fn uncached_full_load() -> impl LoadOutboundPort {
    programs_load::new(
        |req| FullProgramsLoad.load(req),
        PackCachePolicy::Disabled,
        |_, _| PackKeyBytes(Vec::new()),
        |_, _, _| Err(LoadPackFault::InvalidPayload),
        |_, _, _| Err(LoadPackFault::InvalidPayload),
        Off,
    )
}

/// Builds a disk [`BatchQueryRequest`] with a single named rule.
fn full_disk_query_request(repo: &Path, rule_name: &str, query: RyoQlQuery) -> BatchQueryRequest {
    let mut rules = BTreeMap::new();
    let _prev = rules.insert(
        fixtures::rule_id(WrittenText::from(rule_name.to_owned())),
        fixtures::named_query(query),
    );
    BatchQueryRequest {
        root: repo.to_path_buf(),
        corpus: QueryCorpus::Disk(DiskListing::Walked),
        overlay: Vec::new(),
        rules,
        file_globs: Vec::new(),
        host_tables: Vec::new(),
        language: QueryLanguage::Recognized,
        project: QueryProjectScope::default(),
    }
}

/// Builds a full-stack disk `QueryUseCase` over `repo` using Rayon workers.
fn build_full_disk_use_case(repo: &Path) -> impl QueryUseCase {
    let route = route_factory::new(Off);
    let domain = fixtures::test_domain(route, Off);
    let core = CorePipelineParts {
        engines: Engines {
            scan: full_stack::build_scan_service(),
            cross_file: full_stack::build_cross_file_service(),
        },
        rules: RuleSelection {
            language: full_stack::ext_language_port(),
            loading: Loading {
                load: uncached_full_load(),
                path_globs: globset_globs::new(Off),
            },
        },
    };
    let corpus = Arc::new(SelectedCorpus::<_, CorpusFake>::Disk(
        ignore_corpus::new(
            RootPath::from(repo.to_string_lossy().into_owned()),
            Vec::new(),
            SkippedDirectories::default(),
            Off,
        ),
        RootPath::from(repo.to_string_lossy().into_owned()),
    ));
    let observer_host = slot_observer_factory::new(
        Arc::clone(&corpus),
        Arc::clone(&domain.admission.keys.answer_codec),
        Off,
    );
    let storage = SelectedStorage {
        inventory: Inventory {
            corpus,
            observer_host,
        },
        cache: SelectedCache::<CacheFake, CacheFake, CacheFake>::Memory(CacheFake::new()),
    };
    let runtime = SelectedRuntime {
        reporting: Reporting {
            session_report: SelectedSessionReport::<
                SessionReportFake,
                SessionReportFake,
                SessionReportFake,
            >::Off(SessionReportFake::default()),
            refusal:
                SelectedRefusal::<RefusalFake, fn(&RyoQlQuery, &[HostedRelation]) -> Refusal>::Port(
                    RefusalFake::unspanned(),
                ),
        },
        scheduler: SelectedScheduler::<Arc<SchedulerFake>, _>::Rayon(Arc::new(
            rayon_scheduler::new(WorkersAsked::from(2_u32), Off),
        )),
    };
    let pipeline = pipeline_factory::new(
        core,
        storage,
        runtime,
        domain,
        RowKeeping::OnePerKey,
        UnclaimedPolicy::Ignore,
        Off,
    );
    let memory = MemoryFake::with_bytes(MemoryBytes::from(u64::MAX), MemoryBytes::from(0_u64));
    let decode = decode_factory::new(ryo_engine::answers::factory::new(Off), Off);
    let budget = budget_factory::new(
        SelectedMemory::Port(memory),
        MemoryBytes::from(u64::MAX),
        Off,
    );
    super::factory::new(
        pipeline,
        SelectedHeadings::<_, fn(&RyoQlQuery) -> Result<Vec<ColumnName>, QueryDiagnostic>>::Port(
            empty_headings::new(Off),
        ),
        decode,
        budget,
        Off,
    )
}

/// Executes one lifecycle scenario and answers its typed [`OutcomeSummary`] or [`QueryError`].
fn run_scenario(scenario: Scenario) -> Result<OutcomeSummary, QueryError> {
    match scenario {
        Scenario::ColdRunEmitsRows => run_cold_scenario(),
        Scenario::WarmReplaySkipsLoadAndScan => run_warm_replay_scenario(),
        Scenario::SingleFileEditInvalidatesCache => run_single_file_edit_scenario(),
        Scenario::FailedPublishReturnsComputedRows => run_failed_publish_scenario(),
        Scenario::RayonMultiWorkerDeterminism => run_rayon_determinism_scenario(),
        Scenario::CacheLookupDegradesToMiss => run_cache_lookup_degraded_scenario(),
        Scenario::UnknownSourceLanguageRefused => run_unknown_language_scenario(),
        Scenario::SpannedRuleRefusal => run_spanned_refusal_scenario(),
        Scenario::RefusedDiskRequests => run_refused_disk_requests_scenario(),
        Scenario::SchedulerFailure => run_scheduler_failure_scenario(),
        Scenario::ProjectOnlyFilesystemFile => run_project_only_filesystem_file_scenario(),
        Scenario::MixedClaimedAndUnclaimedLanguageFilled => {
            run_mixed_claimed_and_unclaimed_scenario()
        }
        Scenario::RowsWithinBudgetTruncatesToLimit => run_rows_within_budget_scenario(),
        Scenario::RowsZeroFilesPreservesHeadings => run_rows_zero_files_scenario(),
        Scenario::RowsOverBudgetBeforeRun => run_rows_over_budget_before_scenario(),
        Scenario::RowsOverBudgetAfterRun => run_rows_over_budget_after_scenario(),
        Scenario::RowsRefusedSecondQuerySkipsMemory => run_rows_second_refused_scenario(),
        Scenario::RowsTwelveQueriesKeepInputOrder => run_rows_twelve_queries_scenario(),
        Scenario::RowsMemoryProbeFailure => run_rows_memory_failure_scenario(),
        Scenario::BudgetAndSessionReportDelegation => run_budget_and_session_report_scenario(),
        Scenario::CrateFactoryEndToEnd => run_crate_factory_end_to_end_scenario(),
        Scenario::FixedBudgetProbeErrorPropagates => Ok(run_fixed_budget_probe_error_scenario()),
        Scenario::MidExecutionCrossFileBudgetViolation => {
            Ok(run_mid_execution_cross_file_budget_scenario())
        }
        Scenario::RowsDuplicateKeyRetentionAndCacheIsolation => {
            run_rows_duplicate_key_and_cache_isolation_scenario()
        }
        Scenario::MismatchedDiskRootRejected => Ok(run_mismatched_disk_root_scenario()),
        Scenario::DynamicDiskMultiRoot => run_dynamic_disk_multi_root_scenario(),
        Scenario::PersistentCacheRoundTripAndErrors => run_persistent_cache_round_trip_scenario(),
        Scenario::SchedulerVerifyAndClosedWorkersCap => {
            run_scheduler_verify_and_closed_workers_scenario()
        }
        Scenario::TypedRoundTallyAndNodeCountersEvent => {
            Ok(run_typed_round_tally_and_node_counters_scenario())
        }
        Scenario::SingleProbeMemoryBudgetAcrossCrossFileRun => {
            run_single_probe_memory_budget_scenario()
        }
        Scenario::MapDuplicateHostRelation => {
            Err(Boundary::from(PipelineError::DuplicateHostRelation {
                name: HostRelationName::from("dup".to_owned()),
            })
            .0)
        }
        Scenario::MapHostCellKind => Err(Boundary::from(PipelineError::HostCellKind {
            relation: HostRelationName::from("rel".to_owned()),
            row: HostRowNumber::from(0_usize),
            column: HostColumnName::from("col".to_owned()),
            expected: HostKind::Number,
        })
        .0),
        Scenario::MapHostRowWidth => Err(Boundary::from(PipelineError::HostRowWidth {
            relation: HostRelationName::from("rel".to_owned()),
            row: HostRowNumber::from(0_usize),
            expected: Count::from(2_usize),
            given: Count::from(1_usize),
        })
        .0),
        Scenario::MapIo => Err(Boundary::from(PipelineError::Io {
            what: InternalPort::Corpus,
            reason: ReadFailure::from("denied".to_owned()),
        })
        .0),
        Scenario::MapMissingParameter => Err(Boundary::from(PipelineError::MissingParameter {
            id: fixtures::rule_id(WrittenText::from("r1".to_owned())),
        })
        .0),
        Scenario::MapObservationBindings => {
            Err(Boundary::from(PipelineError::ObservationBindings {
                reason: Message::from("obs bind"),
            })
            .0)
        }
        Scenario::MapPathNotText => Err(Boundary::from(PipelineError::PathNotText {
            path: PathBuf::from("/bad"),
        })
        .0),
        Scenario::MapRowsLanguageRefusal => Err(Boundary::from((
            PipelineError::SourceLanguage {
                name: LanguageName::from("unknown".to_owned()),
            },
            QueryPlurality::One,
        ))
        .0),
        Scenario::MapUnrunnable => Err(Boundary::from(PipelineError::Unrunnable {
            id: fixtures::rule_id(WrittenText::from("r1".to_owned())),
            reason: Message::from("unrunnable"),
        })
        .0),
    }
}

fn run_cold_scenario() -> Result<OutcomeSummary, QueryError> {
    let harness = fixtures::build_use_case(
        CacheFake::new(),
        RefusalAttribution::Unspanned,
        ScanBehavior::EmitByteLength,
    );
    let req = fixtures::single_rule_request(vec![("a.txt", "hello"), ("b.txt", "world!")]);
    let report = harness.use_case.query(req)?;
    Ok(OutcomeSummary {
        numbers: sorted_numbers(&report),
        load_calls: harness.loads.load(Ordering::SeqCst),
        scan_calls: harness.scans.load(Ordering::SeqCst),
    })
}

fn run_warm_replay_scenario() -> Result<OutcomeSummary, QueryError> {
    let cache = CacheFake::new();
    let req = fixtures::single_rule_request(vec![("a.txt", "abc"), ("b.txt", "defgh")]);
    let first = fixtures::build_use_case(
        cache.clone(),
        RefusalAttribution::Unspanned,
        ScanBehavior::EmitByteLength,
    );
    let _cold = first.use_case.query(req.clone())?;

    let warm = fixtures::build_use_case(
        cache,
        RefusalAttribution::Unspanned,
        ScanBehavior::EmitByteLength,
    );
    let report = warm.use_case.query(req)?;
    Ok(OutcomeSummary {
        numbers: sorted_numbers(&report),
        load_calls: warm.loads.load(Ordering::SeqCst),
        scan_calls: warm.scans.load(Ordering::SeqCst),
    })
}

fn run_single_file_edit_scenario() -> Result<OutcomeSummary, QueryError> {
    let cache = CacheFake::new();
    let first = fixtures::build_use_case(
        cache.clone(),
        RefusalAttribution::Unspanned,
        ScanBehavior::EmitByteLength,
    );
    let _cold = first.use_case.query(fixtures::single_rule_request(vec![
        ("a.txt", "abc"),
        ("b.txt", "def"),
    ]))?;

    let second = fixtures::build_use_case(
        cache,
        RefusalAttribution::Unspanned,
        ScanBehavior::EmitByteLength,
    );
    let edited = second.use_case.query(fixtures::single_rule_request(vec![
        ("a.txt", "abc"),
        ("b.txt", "def1234567"),
    ]))?;
    Ok(OutcomeSummary {
        numbers: sorted_numbers(&edited),
        load_calls: second.loads.load(Ordering::SeqCst),
        scan_calls: second.scans.load(Ordering::SeqCst),
    })
}

fn run_failed_publish_scenario() -> Result<OutcomeSummary, QueryError> {
    let failing_keep = CacheFake::failing_keep(CacheError::Unwritable {
        directory: CacheDirectory::from(PathBuf::from("/readonly")),
        reason: CacheFailure::from("disk full"),
    });
    let harness = fixtures::build_use_case(
        failing_keep,
        RefusalAttribution::Unspanned,
        ScanBehavior::EmitByteLength,
    );
    let req = fixtures::single_rule_request(vec![("only.txt", "1234")]);
    let report = harness.use_case.query(req)?;
    Ok(OutcomeSummary {
        numbers: sorted_numbers(&report),
        load_calls: harness.loads.load(Ordering::SeqCst),
        scan_calls: harness.scans.load(Ordering::SeqCst),
    })
}

fn run_rayon_workers(files: &[(String, String)], workers: u32) -> Result<QueryReport, QueryError> {
    let rec = Recorder::default();
    let route = route_factory::new(rec.clone());
    let cross_file = fixtures::fake_cross_file(rec.clone());
    let scan = FakeScan::for_ports(&cross_file, &route, ScanBehavior::Rich, rec.clone());
    let scans = Arc::clone(&scan.scans);
    let domain = fixtures::test_domain(route, rec.clone());
    let core = CorePipelineParts {
        engines: Engines { scan, cross_file },
        rules: RuleSelection {
            language: EmptyLanguage::default(),
            loading: Loading {
                load: CountingKernelLoad::new(),
                path_globs: globset_globs::new(rec.clone()),
            },
        },
    };
    let corpus = Arc::new(SelectedCorpus::<CorpusFake, CorpusFake>::Memory(
        CorpusFake::from_files(Vec::new()),
    ));
    let observer_host = slot_observer_factory::new(
        Arc::clone(&corpus),
        Arc::clone(&domain.admission.keys.answer_codec),
        rec.clone(),
    );
    let storage = SelectedStorage {
        inventory: Inventory {
            corpus,
            observer_host,
        },
        cache: SelectedCache::<CacheFake, CacheFake, CacheFake>::Memory(CacheFake::new()),
    };
    let runtime = SelectedRuntime {
        reporting: Reporting {
            session_report: SelectedSessionReport::<
                SessionReportFake,
                SessionReportFake,
                SessionReportFake,
            >::Off(SessionReportFake::default()),
            refusal:
                SelectedRefusal::<RefusalFake, fn(&RyoQlQuery, &[HostedRelation]) -> Refusal>::Port(
                    RefusalFake::unspanned(),
                ),
        },
        scheduler: SelectedScheduler::<Arc<SchedulerFake>, _>::Rayon(Arc::new(
            rayon_scheduler::new(WorkersAsked::from(workers), rec.clone()),
        )),
    };
    let pipeline = pipeline_factory::new(
        core,
        storage,
        runtime,
        domain,
        RowKeeping::OnePerKey,
        UnclaimedPolicy::Ignore,
        rec.clone(),
    );
    let memory = MemoryFake::with_bytes(MemoryBytes::from(u64::MAX), MemoryBytes::from(0_u64));
    let decode = decode_factory::new(ryo_engine::answers::factory::new(rec.clone()), rec.clone());
    let budget = budget_factory::new(
        SelectedMemory::Port(memory),
        MemoryBytes::from(u64::MAX),
        rec.clone(),
    );
    let uc = super::factory::new(
        pipeline,
        SelectedHeadings::<_, fn(&RyoQlQuery) -> Result<Vec<ColumnName>, QueryDiagnostic>>::Port(
            empty_headings::new(rec.clone()),
        ),
        decode,
        budget,
        rec,
    );
    let pairs: Vec<(&str, &str)> = files
        .iter()
        .map(|(path, body)| (path.as_str(), body.as_str()))
        .collect();
    let rep = uc.query(fixtures::single_rule_request(pairs))?;
    assert_eq!(scans.load(Ordering::SeqCst), 60_usize);
    Ok(rep)
}

fn run_rayon_determinism_scenario() -> Result<OutcomeSummary, QueryError> {
    let files: Vec<(String, String)> = (0_usize..60_usize)
        .map(|idx| {
            (
                format!("dir_{:02}/file_{:02}.txt", idx % 5_usize, idx),
                "x".repeat(idx.saturating_add(1_usize)),
            )
        })
        .collect();
    let baseline = run_rayon_workers(&files, 1_u32)?;
    assert!(
        !baseline.rows.is_empty() && !baseline.skipped.is_empty() && !baseline.unknowns.is_empty()
    );
    for run_idx in 0_usize..15_usize {
        let parallel = run_rayon_workers(&files, 4_u32)?;
        assert_eq!(parallel.rows, baseline.rows, "run {run_idx}: rows diverged");
        assert_eq!(
            parallel.skipped, baseline.skipped,
            "run {run_idx}: skipped diverged"
        );
        assert_eq!(
            parallel.unknowns, baseline.unknowns,
            "run {run_idx}: unknowns diverged"
        );
    }
    Ok(OutcomeSummary {
        numbers: vec![
            i64::try_from(baseline.rows.len()).unwrap_or(i64::MAX),
            i64::try_from(baseline.skipped.len()).unwrap_or(i64::MAX),
            i64::try_from(baseline.unknowns.len()).unwrap_or(i64::MAX),
        ],
        load_calls: 15_usize,
        scan_calls: 60_usize,
    })
}

fn run_unknown_language_scenario() -> Result<OutcomeSummary, QueryError> {
    let harness = fixtures::build_use_case(
        CacheFake::new(),
        RefusalAttribution::Unspanned,
        ScanBehavior::EmitByteLength,
    );
    let mut bad_req = fixtures::single_rule_request(vec![("a.txt", "hi")]);
    bad_req.language = QueryLanguage::Named(LanguageName::from("unknown".to_owned()));
    let good_req = fixtures::single_rule_request(vec![("b.txt", "ok")]);
    let mut results = harness
        .use_case
        .query_batch(BatchQueryRequests(vec![good_req, bad_req]));
    let _good = results.0.remove(0_usize)?;
    let bad = results.0.remove(0_usize)?;
    Ok(OutcomeSummary {
        numbers: sorted_numbers(&bad),
        load_calls: 0_usize,
        scan_calls: 0_usize,
    })
}

fn run_spanned_refusal_scenario() -> Result<OutcomeSummary, QueryError> {
    let harness = fixtures::build_use_case(
        CacheFake::new(),
        RefusalAttribution::Spanned(spanned_refusal()),
        ScanBehavior::EmitByteLength,
    );
    let mut rules = BTreeMap::new();
    let _prev = rules.insert(
        fixtures::rule_id(WrittenText::from("bad_rule".to_owned())),
        fixtures::named_query(fixtures::broken_query()),
    );
    let req = fixtures::given_request(
        rules,
        vec![InlineSource {
            path: FilePath::from("a.txt".to_owned()),
            source: QuerySourceBody("x".to_owned()),
            permission: ExecutableMode::PosixNotExecutable,
        }],
    );
    let report = harness.use_case.query(req)?;
    Ok(OutcomeSummary {
        numbers: sorted_numbers(&report),
        load_calls: 0_usize,
        scan_calls: 0_usize,
    })
}

fn run_cache_lookup_degraded_scenario() -> Result<OutcomeSummary, QueryError> {
    let failing = CacheFake::failing_read(CacheError::Unreadable {
        directory: CacheDirectory::from(PathBuf::from("/broken")),
        reason: CacheFailure::from("cache store unreadable"),
    });
    let harness = fixtures::build_use_case(
        failing,
        RefusalAttribution::Unspanned,
        ScanBehavior::EmitByteLength,
    );
    let req = fixtures::single_rule_request(vec![("a.txt", "hi")]);
    let report = harness.use_case.query(req)?;
    Ok(OutcomeSummary {
        numbers: sorted_numbers(&report),
        load_calls: harness.loads.load(Ordering::SeqCst),
        scan_calls: harness.scans.load(Ordering::SeqCst),
    })
}

fn run_scheduler_failure_scenario() -> Result<OutcomeSummary, QueryError> {
    let harness = fixtures::build_custom_use_case(
        HarnessOptions {
            fail_scheduler: true,
            behavior: ScanBehavior::Rich,
            ..HarnessOptions::default()
        },
        None::<fn(&RyoQlQuery) -> Result<Vec<ColumnName>, QueryDiagnostic>>,
    );
    let report = harness
        .use_case
        .query(fixtures::single_rule_request(vec![("a.txt", "hi")]))?;
    Ok(OutcomeSummary {
        numbers: sorted_numbers(&report),
        load_calls: 0_usize,
        scan_calls: 0_usize,
    })
}

fn assert_disk_refusal_point_counts(kit: &Recorder) {
    let snapshot = kit.snapshot().expect("balanced point scopes");
    for name in ["corpus.inventory", "corpus.read", "query.query.read"] {
        let calls = snapshot
            .threads
            .values()
            .filter_map(|thread| thread.points.get(name))
            .map(|point| point.calls)
            .sum::<u64>();
        let expected = if name == "corpus.inventory" {
            2_u64
        } else {
            0_u64
        };
        assert_eq!(calls, expected, "{name}");
    }
}

fn run_refused_disk_requests_scenario() -> Result<OutcomeSummary, QueryError> {
    let directory = disk_repository();
    let root = directory.path();
    let kit = Recorder::default();
    let route = route_factory::new(kit.clone());
    let cross_file = fixtures::fake_cross_file(kit.clone());
    let scan = FakeScan::for_ports(&cross_file, &route, ScanBehavior::Rich, kit.clone());
    let scans = Arc::clone(&scan.scans);
    let domain = fixtures::test_domain(route, kit.clone());
    let core = CorePipelineParts {
        engines: Engines { scan, cross_file },
        rules: RuleSelection {
            language: EmptyLanguage::default(),
            loading: Loading {
                load: CountingKernelLoad::new(),
                path_globs: globset_globs::new(kit.clone()),
            },
        },
    };
    let corpus = Arc::new(SelectedCorpus::<_, CorpusFake>::Disk(
        ignore_corpus::new(
            RootPath::from(root.to_string_lossy().into_owned()),
            Vec::new(),
            SkippedDirectories::default(),
            kit.clone(),
        ),
        RootPath::from(root.to_string_lossy().into_owned()),
    ));
    let observer_host = slot_observer_factory::new(
        Arc::clone(&corpus),
        Arc::clone(&domain.admission.keys.answer_codec),
        kit.clone(),
    );
    let storage = SelectedStorage {
        inventory: Inventory {
            corpus,
            observer_host,
        },
        cache: SelectedCache::<CacheFake, CacheFake, CacheFake>::Memory(CacheFake::new()),
    };
    let runtime = SelectedRuntime {
        reporting: Reporting {
            session_report: SelectedSessionReport::<
                SessionReportFake,
                SessionReportFake,
                SessionReportFake,
            >::Off(SessionReportFake::default()),
            refusal:
                SelectedRefusal::<RefusalFake, fn(&RyoQlQuery, &[HostedRelation]) -> Refusal>::Port(
                    RefusalFake::unspanned(),
                ),
        },
        scheduler: SelectedScheduler::<_, Arc<SchedulerFake>>::Sequential(Arc::new(
            sequential_scheduler::new(kit.clone()),
        )),
    };
    let pipeline = pipeline_factory::new(
        core,
        storage,
        runtime,
        domain,
        RowKeeping::OnePerKey,
        UnclaimedPolicy::Ignore,
        kit.clone(),
    );
    let memory = MemoryFake::with_bytes(MemoryBytes::from(u64::MAX), MemoryBytes::from(0_u64));
    let decode = decode_factory::new(ryo_engine::answers::factory::new(kit.clone()), kit.clone());
    let budget = budget_factory::new(
        SelectedMemory::Port(memory),
        MemoryBytes::from(u64::MAX),
        kit.clone(),
    );
    let uc = super::factory::new(
        pipeline,
        SelectedHeadings::<_, fn(&RyoQlQuery) -> Result<Vec<ColumnName>, QueryDiagnostic>>::Port(
            empty_headings::new(kit.clone()),
        ),
        decode,
        budget,
        kit.clone(),
    );
    let (broken, unknown) = refused_disk_requests(root);
    let answers = uc.query_batch(BatchQueryRequests(vec![broken, unknown]));
    assert!(
        matches!(
            answers.0.as_slice(),
            [
                Err(QueryError::Unrunnable { .. }),
                Err(QueryError::SourceLanguage { .. })
            ]
        ),
        "{answers:?}"
    );
    assert_eq!(scans.load(Ordering::SeqCst), 0_usize);
    assert_disk_refusal_point_counts(&kit);
    Err(answers
        .0
        .into_iter()
        .last()
        .expect("second refusal")
        .expect_err("unknown language"))
}

fn run_project_only_filesystem_file_scenario() -> Result<OutcomeSummary, QueryError> {
    let repo_dir = TempDir::new().expect("repo dir");
    std::fs::create_dir_all(repo_dir.path().join("src")).expect("create src");
    std::fs::write(repo_dir.path().join("README.md"), "# readme\n").expect("write README.md");
    std::fs::write(repo_dir.path().join("src/lib.ext"), "fn_alpha\n").expect("write lib.ext");
    std::fs::write(repo_dir.path().join("src/util.ext"), "fn_beta\n").expect("write util.ext");

    let query = RyoQlQuery::try_from(QueryView::from(
        "let files = select path from \"filesystem.file\";\nemit files subject path key(path);",
    ))
    .expect("project-only query parses");

    let uc = build_full_disk_use_case(repo_dir.path());
    let report = uc.query(full_disk_query_request(repo_dir.path(), "all_files", query))?;
    assert!(report.unknowns.is_empty(), "0 unknowns expected");
    assert!(report.skipped.is_empty(), "0 skipped expected");
    let mut paths: Vec<String> = report
        .rows
        .iter()
        .map(|row| {
            let QuerySlot::Value(QueryCell::File(path)) = &row.subject else {
                panic!("expected File subject cell, got {:?}", row.subject);
            };
            path.as_ref().to_owned()
        })
        .collect();
    paths.sort();
    assert_eq!(
        paths,
        vec![
            "README.md".to_owned(),
            "src/lib.ext".to_owned(),
            "src/util.ext".to_owned(),
        ]
    );
    Ok(OutcomeSummary {
        numbers: vec![i64::try_from(paths.len()).unwrap_or(i64::MAX)],
        load_calls: 0_usize,
        scan_calls: 0_usize,
    })
}

fn run_mixed_claimed_and_unclaimed_scenario() -> Result<OutcomeSummary, QueryError> {
    let repo_dir = TempDir::new().expect("repo dir");
    std::fs::create_dir_all(repo_dir.path().join("src")).expect("create src");
    std::fs::write(repo_dir.path().join("README.md"), "# docs\nnot ext\n").expect("write README");
    std::fs::write(repo_dir.path().join("src/lib.ext"), "fn_alpha fn_beta\n").expect("write lib");

    let query = RyoQlQuery::try_from(QueryView::from(
        "let funcs = select * from \"function\";\nemit funcs subject file key(span);",
    ))
    .expect("function query parses");

    let uc = build_full_disk_use_case(repo_dir.path());
    let report = uc.query(full_disk_query_request(
        repo_dir.path(),
        "all_functions",
        query,
    ))?;
    assert!(report.unknowns.is_empty(), "0 unknowns expected");
    assert!(report.skipped.is_empty(), "0 skipped expected");
    assert_eq!(report.rows.len(), 2_usize);
    let mut names: Vec<String> = report
        .rows
        .iter()
        .map(|row| {
            let QuerySlot::Value(QueryCell::File(path)) = &row.subject else {
                panic!("expected File subject cell, got {:?}", row.subject);
            };
            assert_eq!(path.as_ref(), "src/lib.ext");
            row.values
                .iter()
                .find(|col| col.name.as_ref() == "name")
                .map(|col| {
                    let QuerySlot::Value(QueryCell::Symbol(QueryValueText(sym))) = &col.value
                    else {
                        panic!("expected Symbol name column, got {:?}", col.value);
                    };
                    sym.clone()
                })
                .expect("name column present")
        })
        .collect();
    names.sort();
    assert_eq!(names, vec!["fn_alpha".to_owned(), "fn_beta".to_owned()]);
    Ok(OutcomeSummary {
        numbers: vec![i64::try_from(names.len()).unwrap_or(i64::MAX)],
        load_calls: 0_usize,
        scan_calls: 0_usize,
    })
}

fn corpus_file(path: &str, bytes: &[u8]) -> CorpusFile {
    CorpusFile {
        path: FilePath::from(path.to_owned()),
        bytes: OwnedFileBytes::from(bytes),
        executable: FileExecutable::PosixNotExecutable,
    }
}

fn run_rows_within_budget_scenario() -> Result<OutcomeSummary, QueryError> {
    let harness = fixtures::build_custom_use_case(
        HarnessOptions {
            corpus_files: vec![corpus_file("a.txt", b"hello")],
            behavior: ScanBehavior::EmitFixedCount(3_usize),
            memory: MemoryFake::with_bytes(MemoryBytes::from(1000_u64), MemoryBytes::from(200_u64)),
            ..HarnessOptions::default()
        },
        Some(|_: &RyoQlQuery| Ok(vec![ColumnName::from("lines".to_owned())])),
    );
    let report = harness.use_case.rows(RunRequest {
        root: PathBuf::from("/repo"),
        queries: vec![fixtures::line_count_query()],
        limit: MaxRows::from(2_usize),
    })?;
    assert_eq!(
        report.columns,
        vec![
            ColumnName::from("lines".to_owned()),
            ColumnName::from("line".to_owned()),
            ColumnName::from("column".to_owned()),
        ]
    );
    assert_eq!(report.total, RowCount::from(3_usize));
    assert_eq!(report.shown, RowCount::from(2_usize));
    assert_eq!(report.rows.len(), 2_usize);
    Ok(OutcomeSummary {
        numbers: vec![3_i64, 2_i64],
        load_calls: harness.loads.load(Ordering::SeqCst),
        scan_calls: harness.scans.load(Ordering::SeqCst),
    })
}

fn run_rows_zero_files_scenario() -> Result<OutcomeSummary, QueryError> {
    let harness = fixtures::build_custom_use_case(
        HarnessOptions {
            corpus_files: Vec::new(),
            behavior: ScanBehavior::EmitFixedCount(0_usize),
            memory: MemoryFake::with_bytes(MemoryBytes::from(1000_u64), MemoryBytes::from(100_u64)),
            ..HarnessOptions::default()
        },
        Some(|_: &RyoQlQuery| Ok(vec![ColumnName::from("line_count".to_owned())])),
    );
    let report = harness.use_case.rows(RunRequest {
        root: PathBuf::from("/repo"),
        queries: vec![fixtures::line_count_query()],
        limit: MaxRows::from(20_usize),
    })?;
    assert_eq!(
        report.columns,
        vec![
            ColumnName::from("line_count".to_owned()),
            ColumnName::from("line".to_owned()),
            ColumnName::from("column".to_owned()),
        ]
    );
    assert_eq!(report.total, RowCount::from(0_usize));
    assert_eq!(report.shown, RowCount::from(0_usize));
    Ok(OutcomeSummary {
        numbers: vec![0_i64, 0_i64],
        load_calls: harness.loads.load(Ordering::SeqCst),
        scan_calls: harness.scans.load(Ordering::SeqCst),
    })
}

fn run_rows_over_budget_before_scenario() -> Result<OutcomeSummary, QueryError> {
    let harness = fixtures::build_custom_use_case(
        HarnessOptions {
            corpus_files: vec![corpus_file("a.txt", b"hello")],
            memory: MemoryFake::with_bytes(MemoryBytes::from(500_u64), MemoryBytes::from(900_u64)),
            ..HarnessOptions::default()
        },
        Some(|_: &RyoQlQuery| Ok(vec![ColumnName::from("lines".to_owned())])),
    );
    let err = harness
        .use_case
        .rows(RunRequest {
            root: PathBuf::from("/repo"),
            queries: vec![fixtures::line_count_query()],
            limit: MaxRows::from(10_usize),
        })
        .expect_err("over-budget pre-check must reject rows run");
    Err(err)
}

/// Sequenced memory probe counting `budget()` calls and stepping through scripted resident readings.
#[derive(Clone)]
struct SequencedMemory {
    budget: Result<MemoryBytes, MemoryError>,
    residents: Vec<Result<MemoryBytes, MemoryError>>,
    budget_calls: Arc<AtomicUsize>,
    resident_calls: Arc<AtomicUsize>,
}

impl MemoryOutboundPort for SequencedMemory {
    fn budget(&self) -> Result<MemoryBytes, MemoryError> {
        let _prev = self.budget_calls.fetch_add(1_usize, Ordering::SeqCst);
        self.budget.clone()
    }

    fn resident_bytes(&self) -> Result<MemoryBytes, MemoryError> {
        let idx = self.resident_calls.fetch_add(1_usize, Ordering::SeqCst);
        self.residents
            .get(idx)
            .or_else(|| self.residents.last())
            .cloned()
            .unwrap_or_else(|| Ok(MemoryBytes::from(0_u64)))
    }
}

fn build_sequenced_memory_use_case<H>(memory: SequencedMemory, headings_fn: H) -> impl QueryUseCase
where
    H: Fn(&RyoQlQuery) -> Result<Vec<ColumnName>, QueryDiagnostic> + Send + Sync,
{
    let rec = Recorder::default();
    let route = route_factory::new(rec.clone());
    let cross_file = fixtures::fake_cross_file(rec.clone());
    let scan = FakeScan::for_ports(
        &cross_file,
        &route,
        ScanBehavior::EmitByteLength,
        rec.clone(),
    );
    let domain = fixtures::test_domain(route, rec.clone());
    let core = CorePipelineParts {
        engines: Engines { scan, cross_file },
        rules: RuleSelection {
            language: EmptyLanguage::default(),
            loading: Loading {
                load: CountingKernelLoad::new(),
                path_globs: globset_globs::new(rec.clone()),
            },
        },
    };
    let corpus = Arc::new(SelectedCorpus::<CorpusFake, CorpusFake>::Memory(
        CorpusFake::from_files(vec![corpus_file("a.txt", b"hello")]),
    ));
    let observer_host = slot_observer_factory::new(
        Arc::clone(&corpus),
        Arc::clone(&domain.admission.keys.answer_codec),
        rec.clone(),
    );
    let storage = SelectedStorage {
        inventory: Inventory {
            corpus,
            observer_host,
        },
        cache: SelectedCache::<CacheFake, CacheFake, CacheFake>::Memory(CacheFake::new()),
    };
    let runtime = SelectedRuntime {
        reporting: Reporting {
            session_report: SelectedSessionReport::<
                SessionReportFake,
                SessionReportFake,
                SessionReportFake,
            >::Off(SessionReportFake::default()),
            refusal:
                SelectedRefusal::<RefusalFake, fn(&RyoQlQuery, &[HostedRelation]) -> Refusal>::Port(
                    RefusalFake::unspanned(),
                ),
        },
        scheduler: SelectedScheduler::<Arc<SchedulerFake>, Arc<SchedulerFake>>::Sequential(
            Arc::new(SchedulerFake::with_workers(WorkerCount::from(1_u32))),
        ),
    };
    let pipeline = pipeline_factory::new(
        core,
        storage,
        runtime,
        domain,
        RowKeeping::OnePerKey,
        UnclaimedPolicy::Ignore,
        rec.clone(),
    );
    let decode = decode_factory::new(ryo_engine::answers::factory::new(rec.clone()), rec.clone());
    let budget = budget_factory::new(
        SelectedMemory::Port(memory),
        BudgetLimit::Probed,
        rec.clone(),
    );
    super::factory::new(
        pipeline,
        SelectedHeadings::<QueryHeadingsFake, _>::Custom(headings_fn),
        decode,
        budget,
        rec,
    )
}

fn run_rows_over_budget_after_scenario() -> Result<OutcomeSummary, QueryError> {
    let memory = SequencedMemory {
        budget: Ok(MemoryBytes::from(500_u64)),
        residents: vec![
            Ok(MemoryBytes::from(100_u64)),
            Ok(MemoryBytes::from(800_u64)),
        ],
        budget_calls: Arc::new(AtomicUsize::new(0_usize)),
        resident_calls: Arc::new(AtomicUsize::new(0_usize)),
    };
    let uc = build_sequenced_memory_use_case(memory, |_: &RyoQlQuery| {
        Ok(vec![ColumnName::from("lines".to_owned())])
    });
    let err = uc
        .rows(RunRequest {
            root: PathBuf::from("/repo"),
            queries: vec![fixtures::line_count_query()],
            limit: MaxRows::from(10_usize),
        })
        .expect_err("over-budget post-check must fail rows run");
    Err(err)
}

fn run_rows_second_refused_scenario() -> Result<OutcomeSummary, QueryError> {
    let budget_calls = Arc::new(AtomicUsize::new(0_usize));
    let memory = SequencedMemory {
        budget: Ok(MemoryBytes::from(1000_u64)),
        residents: vec![Ok(MemoryBytes::from(100_u64))],
        budget_calls: Arc::clone(&budget_calls),
        resident_calls: Arc::new(AtomicUsize::new(0_usize)),
    };
    let call_idx = AtomicUsize::new(0_usize);
    let uc = build_sequenced_memory_use_case(memory, move |_: &RyoQlQuery| {
        let idx = call_idx.fetch_add(1_usize, Ordering::SeqCst);
        if idx == 0_usize {
            Ok(vec![ColumnName::from("lines".to_owned())])
        } else {
            Err(QueryDiagnostic("invalid projection".to_owned()))
        }
    });
    let err = uc
        .rows(RunRequest {
            root: PathBuf::from("/repo"),
            queries: vec![fixtures::line_count_query(), fixtures::line_count_query()],
            limit: MaxRows::from(10_usize),
        })
        .expect_err("second query must be refused");
    assert_eq!(
        budget_calls.load(Ordering::SeqCst),
        0_usize,
        "memory must not be probed after heading refusal"
    );
    Err(err)
}

fn run_rows_twelve_queries_scenario() -> Result<OutcomeSummary, QueryError> {
    let queries: Vec<RyoQlQuery> = std::iter::repeat_with(fixtures::line_count_query)
        .take(12_usize)
        .collect();
    let harness = fixtures::build_custom_use_case(
        HarnessOptions {
            corpus_files: vec![corpus_file("a.txt", b"hello")],
            behavior: ScanBehavior::EmitFixedCount(1_usize),
            ..HarnessOptions::default()
        },
        Some(|_: &RyoQlQuery| Ok(vec![ColumnName::from("lines".to_owned())])),
    );
    let report = harness.use_case.rows(RunRequest {
        root: PathBuf::from("/repo"),
        queries,
        limit: MaxRows::from(20_usize),
    })?;
    let rules: Vec<String> = report
        .rows
        .iter()
        .filter_map(|row| match row.cells.first() {
            Some(QuerySlot::Value(QueryCell::Symbol(QueryValueText(sym)))) => Some(sym.clone()),
            _ => None,
        })
        .collect();
    let expected: Vec<String> = (1_usize..=12_usize).map(|n| format!("{n:02}")).collect();
    assert_eq!(
        rules, expected,
        "12 queries must retain input order 01..=12"
    );
    Ok(OutcomeSummary {
        numbers: vec![12_i64],
        load_calls: harness.loads.load(Ordering::SeqCst),
        scan_calls: harness.scans.load(Ordering::SeqCst),
    })
}

fn run_rows_memory_failure_scenario() -> Result<OutcomeSummary, QueryError> {
    let memory = MemoryFake::scripted(
        Err(MemoryError::Unreadable {
            reason: MemoryFailure::from("mem probe failed".to_owned()),
        }),
        Ok(MemoryBytes::from(0_u64)),
    );
    let harness = fixtures::build_custom_use_case(
        HarnessOptions {
            corpus_files: vec![corpus_file("a.txt", b"hello")],
            memory,
            ..HarnessOptions::default()
        },
        Some(|_: &RyoQlQuery| Ok(vec![ColumnName::from("lines".to_owned())])),
    );
    let err = harness
        .use_case
        .rows(RunRequest {
            root: PathBuf::from("/repo"),
            queries: vec![fixtures::line_count_query()],
            limit: MaxRows::from(10_usize),
        })
        .expect_err("unreadable memory probe must fail rows run");
    Err(err)
}

fn run_budget_and_session_report_scenario() -> Result<OutcomeSummary, QueryError> {
    let harness = fixtures::build_use_case(
        CacheFake::new(),
        RefusalAttribution::Unspanned,
        ScanBehavior::EmitByteLength,
    );
    let check = harness.use_case.check_budget()?;
    assert_eq!(check, BudgetCheck::Fits);
    assert_eq!(
        harness.use_case.session_report(),
        SessionReportOutput::Absent
    );
    Ok(OutcomeSummary {
        numbers: vec![1_i64],
        load_calls: 0_usize,
        scan_calls: 0_usize,
    })
}

/// Builds the complete lifecycle case table verified by the unit runners.
fn cases() -> Vec<Case<Scenario, OutcomeSummary, QueryError>> {
    vec![
        Case {
            name: CaseName("cold_run_loads_scans_and_emits_rows"),
            word: Word::Succeeds,
            input: || Scenario::ColdRunEmitsRows,
            expect: Expect::Value(|| OutcomeSummary {
                numbers: vec![5_i64, 6_i64],
                load_calls: 1_usize,
                scan_calls: 2_usize,
            }),
        },
        Case {
            name: CaseName("unchanged_warm_replay_skips_load_and_scan"),
            word: Word::Succeeds,
            input: || Scenario::WarmReplaySkipsLoadAndScan,
            expect: Expect::Value(|| OutcomeSummary {
                numbers: vec![3_i64, 5_i64],
                load_calls: 0_usize,
                scan_calls: 0_usize,
            }),
        },
        Case {
            name: CaseName("single_file_edit_invalidates_warm_cache"),
            word: Word::Succeeds,
            input: || Scenario::SingleFileEditInvalidatesCache,
            expect: Expect::Value(|| OutcomeSummary {
                numbers: vec![3_i64, 10_i64],
                load_calls: 1_usize,
                scan_calls: 2_usize,
            }),
        },
        Case {
            name: CaseName("failed_cache_publication_returns_computed_rows"),
            word: Word::Succeeds,
            input: || Scenario::FailedPublishReturnsComputedRows,
            expect: Expect::Value(|| OutcomeSummary {
                numbers: vec![4_i64],
                load_calls: 1_usize,
                scan_calls: 1_usize,
            }),
        },
        Case {
            name: CaseName("rayon_multi_worker_determinism_over_sixty_files_and_fifteen_runs"),
            word: Word::Succeeds,
            input: || Scenario::RayonMultiWorkerDeterminism,
            expect: Expect::Value(|| OutcomeSummary {
                numbers: vec![52_i64, 8_i64, 11_i64],
                load_calls: 15_usize,
                scan_calls: 60_usize,
            }),
        },
        Case {
            name: CaseName("unreadable_cache_store_degrades_to_miss_and_succeeds"),
            word: Word::Succeeds,
            input: || Scenario::CacheLookupDegradesToMiss,
            expect: Expect::Value(|| OutcomeSummary {
                numbers: vec![2_i64],
                load_calls: 1_usize,
                scan_calls: 1_usize,
            }),
        },
        Case {
            name: CaseName("project_only_filesystem_file_query_returns_exact_paths"),
            word: Word::Succeeds,
            input: || Scenario::ProjectOnlyFilesystemFile,
            expect: Expect::Value(|| OutcomeSummary {
                numbers: vec![3_i64],
                load_calls: 0_usize,
                scan_calls: 0_usize,
            }),
        },
        Case {
            name: CaseName("mixed_claimed_and_unclaimed_repo_runs_language_filled_query"),
            word: Word::Succeeds,
            input: || Scenario::MixedClaimedAndUnclaimedLanguageFilled,
            expect: Expect::Value(|| OutcomeSummary {
                numbers: vec![2_i64],
                load_calls: 0_usize,
                scan_calls: 0_usize,
            }),
        },
    ]
    .into_iter()
    .chain(rows_and_delegation_cases())
    .chain(refusal_and_failure_cases())
    .collect()
}

fn rows_and_delegation_cases() -> Vec<Case<Scenario, OutcomeSummary, QueryError>> {
    vec![
        Case {
            name: CaseName("rows_within_budget_truncates_to_limit"),
            word: Word::Succeeds,
            input: || Scenario::RowsWithinBudgetTruncatesToLimit,
            expect: Expect::Value(|| OutcomeSummary {
                numbers: vec![3_i64, 2_i64],
                load_calls: 1_usize,
                scan_calls: 1_usize,
            }),
        },
        Case {
            name: CaseName("rows_zero_files_preserves_headings"),
            word: Word::Succeeds,
            input: || Scenario::RowsZeroFilesPreservesHeadings,
            expect: Expect::Value(|| OutcomeSummary {
                numbers: vec![0_i64, 0_i64],
                load_calls: 1_usize,
                scan_calls: 0_usize,
            }),
        },
        Case {
            name: CaseName("rows_twelve_queries_keep_input_order"),
            word: Word::Succeeds,
            input: || Scenario::RowsTwelveQueriesKeepInputOrder,
            expect: Expect::Value(|| OutcomeSummary {
                numbers: vec![12_i64],
                load_calls: 1_usize,
                scan_calls: 1_usize,
            }),
        },
        Case {
            name: CaseName("budget_and_session_report_delegate"),
            word: Word::Succeeds,
            input: || Scenario::BudgetAndSessionReportDelegation,
            expect: Expect::Value(|| OutcomeSummary {
                numbers: vec![1_i64],
                load_calls: 0_usize,
                scan_calls: 0_usize,
            }),
        },
        Case {
            name: CaseName("crate_factory_wires_end_to_end_query_and_rows"),
            word: Word::Succeeds,
            input: || Scenario::CrateFactoryEndToEnd,
            expect: Expect::Value(|| OutcomeSummary {
                numbers: vec![1_i64],
                load_calls: 0_usize,
                scan_calls: 0_usize,
            }),
        },
        Case {
            name: CaseName("fixed_budget_probe_error_propagates_as_io_on_check_budget_and_rows"),
            word: Word::Succeeds,
            input: || Scenario::FixedBudgetProbeErrorPropagates,
            expect: Expect::Value(|| OutcomeSummary {
                numbers: vec![2_i64],
                load_calls: 0_usize,
                scan_calls: 0_usize,
            }),
        },
        Case {
            name: CaseName(
                "mid_execution_cross_file_budget_violation_prevents_completion_and_publication",
            ),
            word: Word::Succeeds,
            input: || Scenario::MidExecutionCrossFileBudgetViolation,
            expect: Expect::Value(|| OutcomeSummary {
                numbers: vec![1_i64],
                load_calls: 0_usize,
                scan_calls: 0_usize,
            }),
        },
        Case {
            name: CaseName(
                "rows_retains_duplicate_key_rows_while_query_deduplicates_and_isolates_cache",
            ),
            word: Word::Succeeds,
            input: || Scenario::RowsDuplicateKeyRetentionAndCacheIsolation,
            expect: Expect::Value(|| OutcomeSummary {
                numbers: vec![1_i64, 2_i64, 1_i64, 2_i64],
                load_calls: 0_usize,
                scan_calls: 0_usize,
            }),
        },
        Case {
            name: CaseName("mismatched_disk_root_rejected_by_query_and_rows"),
            word: Word::Succeeds,
            input: || Scenario::MismatchedDiskRootRejected,
            expect: Expect::Value(|| OutcomeSummary {
                numbers: vec![2_i64],
                load_calls: 0_usize,
                scan_calls: 0_usize,
            }),
        },
    ]
}

fn refusal_and_failure_cases() -> Vec<Case<Scenario, OutcomeSummary, QueryError>> {
    vec![
        Case {
            name: CaseName("unknown_source_language_refuses_only_that_slot"),
            word: Word::Refuses,
            input: || Scenario::UnknownSourceLanguageRefused,
            expect: Expect::Error(|| QueryError::SourceLanguage {
                name: LanguageName::from("unknown".to_owned()),
            }),
        },
        Case {
            name: CaseName("refused_rule_with_spanned_attribution_returns_rule_error"),
            word: Word::Refuses,
            input: || Scenario::SpannedRuleRefusal,
            expect: Expect::Error(|| QueryError::Rule {
                id: fixtures::rule_id(WrittenText::from("bad_rule".to_owned())),
                error: spanned_refusal(),
            }),
        },
        Case {
            name: CaseName("refused_disk_requests_do_not_read_or_scan_listed_sources"),
            word: Word::Refuses,
            input: || Scenario::RefusedDiskRequests,
            expect: Expect::Error(|| QueryError::SourceLanguage {
                name: LanguageName::from("unknown".to_owned()),
            }),
        },
        Case {
            name: CaseName("rows_refused_second_query_skips_memory"),
            word: Word::Refuses,
            input: || Scenario::RowsRefusedSecondQuerySkipsMemory,
            expect: Expect::Error(|| QueryError::Query {
                reason: "rule `2`: invalid projection".to_owned(),
            }),
        },
        Case {
            name: CaseName("unavailable_scheduler_fails_with_execution_error"),
            word: Word::Fails,
            input: || Scenario::SchedulerFailure,
            expect: Expect::Error(|| QueryError::Execution {
                reason: "cannot start workers: the fake was told to fail".to_owned(),
            }),
        },
        Case {
            name: CaseName("rows_over_budget_before_run_fails"),
            word: Word::Fails,
            input: || Scenario::RowsOverBudgetBeforeRun,
            expect: Expect::Error(|| QueryError::MemoryBudgetExceeded {
                used: 900_u64,
                budget: 500_u64,
                plans: vec![fixtures::rule_id(WrittenText::from("1".to_owned()))],
            }),
        },
        Case {
            name: CaseName("rows_over_budget_after_run_fails"),
            word: Word::Fails,
            input: || Scenario::RowsOverBudgetAfterRun,
            expect: Expect::Error(|| QueryError::MemoryBudgetExceeded {
                used: 800_u64,
                budget: 500_u64,
                plans: vec![fixtures::rule_id(WrittenText::from("1".to_owned()))],
            }),
        },
        Case {
            name: CaseName("rows_memory_probe_failure_fails"),
            word: Word::Fails,
            input: || Scenario::RowsMemoryProbeFailure,
            expect: Expect::Error(|| QueryError::Io {
                what: FailedPort::Memory,
                reason: "cannot read the machine's memory: mem probe failed".to_owned(),
            }),
        },
    ]
    .into_iter()
    .chain(sdk_capability_cases())
    .chain(error_mapping_cases())
    .collect()
}

fn sdk_capability_cases() -> Vec<Case<Scenario, OutcomeSummary, QueryError>> {
    vec![
        Case {
            name: CaseName("dynamic_disk_shares_one_use_case_across_multiple_roots"),
            word: Word::Succeeds,
            input: || Scenario::DynamicDiskMultiRoot,
            expect: Expect::Value(|| OutcomeSummary {
                numbers: vec![1_i64, 2_i64, 1_i64, 2_i64],
                load_calls: 0_usize,
                scan_calls: 0_usize,
            }),
        },
        Case {
            name: CaseName("persistent_cache_round_trip_and_build_identity_errors"),
            word: Word::Succeeds,
            input: || Scenario::PersistentCacheRoundTripAndErrors,
            expect: Expect::Value(|| OutcomeSummary {
                numbers: vec![1_i64],
                load_calls: 0_usize,
                scan_calls: 0_usize,
            }),
        },
        Case {
            name: CaseName("verify_scheduler_and_closed_workers_cap"),
            word: Word::Succeeds,
            input: || Scenario::SchedulerVerifyAndClosedWorkersCap,
            expect: Expect::Value(|| OutcomeSummary {
                numbers: vec![1_i64],
                load_calls: 0_usize,
                scan_calls: 0_usize,
            }),
        },
        Case {
            name: CaseName("typed_round_tally_and_node_counters_tracing_event"),
            word: Word::Succeeds,
            input: || Scenario::TypedRoundTallyAndNodeCountersEvent,
            expect: Expect::Value(|| OutcomeSummary {
                numbers: vec![2_i64, 1_i64],
                load_calls: 0_usize,
                scan_calls: 0_usize,
            }),
        },
        Case {
            name: CaseName("single_probe_memory_budget_across_cross_file_run"),
            word: Word::Succeeds,
            input: || Scenario::SingleProbeMemoryBudgetAcrossCrossFileRun,
            expect: Expect::Value(|| OutcomeSummary {
                numbers: vec![1_i64, 2_i64],
                load_calls: 0_usize,
                scan_calls: 0_usize,
            }),
        },
    ]
}

fn error_mapping_cases() -> Vec<Case<Scenario, OutcomeSummary, QueryError>> {
    vec![
        Case {
            name: CaseName("duplicate_host_relation_maps_from_pipeline_error"),
            word: Word::Refuses,
            input: || Scenario::MapDuplicateHostRelation,
            expect: Expect::Error(|| QueryError::DuplicateHostRelation {
                name: HostRelationName::from("dup".to_owned()),
            }),
        },
        Case {
            name: CaseName("host_cell_kind_maps_from_pipeline_error"),
            word: Word::Refuses,
            input: || Scenario::MapHostCellKind,
            expect: Expect::Error(|| QueryError::HostCellKind {
                relation: HostRelationName::from("rel".to_owned()),
                row: 0_usize,
                column: HostColumnName::from("col".to_owned()),
                expected: HostKind::Number,
            }),
        },
        Case {
            name: CaseName("host_row_width_maps_from_pipeline_error"),
            word: Word::Refuses,
            input: || Scenario::MapHostRowWidth,
            expect: Expect::Error(|| QueryError::HostRowWidth {
                relation: HostRelationName::from("rel".to_owned()),
                row: 0_usize,
                expected: Count::from(2_usize),
                given: Count::from(1_usize),
            }),
        },
        Case {
            name: CaseName("corpus_io_maps_from_pipeline_error"),
            word: Word::Fails,
            input: || Scenario::MapIo,
            expect: Expect::Error(|| QueryError::Io {
                what: FailedPort::Corpus,
                reason: "denied".to_owned(),
            }),
        },
        Case {
            name: CaseName("missing_parameter_maps_from_pipeline_error"),
            word: Word::Refuses,
            input: || Scenario::MapMissingParameter,
            expect: Expect::Error(|| QueryError::MissingParameter {
                id: fixtures::rule_id(WrittenText::from("r1".to_owned())),
            }),
        },
        Case {
            name: CaseName("observation_bindings_maps_from_pipeline_error"),
            word: Word::Refuses,
            input: || Scenario::MapObservationBindings,
            expect: Expect::Error(|| QueryError::ObservationBindings {
                reason: "obs bind".to_owned(),
            }),
        },
        Case {
            name: CaseName("path_not_text_maps_from_pipeline_error"),
            word: Word::Refuses,
            input: || Scenario::MapPathNotText,
            expect: Expect::Error(|| QueryError::PathNotText {
                path: PathBuf::from("/bad"),
            }),
        },
        Case {
            name: CaseName("rows_language_refusal_maps_to_language_error"),
            word: Word::Refuses,
            input: || Scenario::MapRowsLanguageRefusal,
            expect: Expect::Error(|| QueryError::Language {
                reason: "unknown source language `unknown`".to_owned(),
            }),
        },
        Case {
            name: CaseName("unrunnable_rule_maps_from_pipeline_error"),
            word: Word::Refuses,
            input: || Scenario::MapUnrunnable,
            expect: Expect::Error(|| QueryError::Unrunnable {
                id: fixtures::rule_id(WrittenText::from("r1".to_owned())),
                reason: "unrunnable".to_owned(),
            }),
        },
    ]
}

fn subject(request: BatchQueryRequest) -> Result<QueryReport, QueryError> {
    let parts = fixtures::default_use_case_parts();
    let operation = super::factory::new(
        parts.execution.pipeline,
        parts.rows.headings,
        parts.rows.decode,
        parts.execution.budget,
        parts.instruments,
    );
    contract::check(&operation, request)
}

fn build_factory_use_case(
    config: QueryConfig,
    headings: QueryHeadingsSelection,
) -> impl QueryUseCase {
    let words = catalog_factory::dictionaries(Off);
    let cf = cross_file_parts::cross_file_wiring(
        Arc::new(FakeStore),
        Arc::new(full_stack::ext_language_port()),
        DummyMissing,
        &words,
        Off,
    );
    let binder = ryo_programs::bind::factory::new(
        plan_factory::lower(Off),
        ryo_operators::prepare::concepts::logical_program::factory::new(Off),
        plan_factory::prepare(words.clone(), Off),
        ryo_programs::bind::concepts::classification::factory::new(
            catalog_factory::catalog(Off),
            words.clone(),
            Off,
        ),
        ryo_programs::bind::concepts::binding_merge::factory::new(Off),
        words.clone(),
        Off,
    );
    let (visit, lend) = visit_factory::visit_and_lend(FakeStore, binder, Off);
    let wiring = QueryWiring {
        files: QueryFiles {
            workers: QueryWorkersSetup { visit, lend },
            sources: QuerySources {
                openers: full_stack::full_openers(),
                population: cf.population,
            },
        },
        programs: QueryPrograms {
            languages: QueryLanguages {
                dictionaries: words,
                language: full_stack::ext_language_port(),
            },
            packs: QueryPacks {
                load: loader_factory::load(Off),
                snapshots: snapshots_factory::program_snapshots(Off),
            },
        },
    };
    let cross_file = QueryCrossFileWiring {
        transfer: QueryTransfer {
            stores: cf.stores,
            carry: cf.carry,
        },
        projects: QueryProjects {
            project_collect: cf.project_collect,
            readers: QueryReaders {
                framing: cf.framing,
                last_reader: cf.last_reader,
            },
        },
    };
    let prefix = cf.prefix;
    let evaluate = QueryEvaluateWiring {
        engine: QueryEvaluation {
            services: cf.evaluate_services,
            completeness: CompletenessParts {
                runner: move |store| {
                    cross_file_parts::runner_with_prefix(store, prefix.clone(), Off)
                },
                operators: cf.operators,
                classifier: cf.classifier,
            },
        },
        source: QueryLocations {
            locate: cf.locate,
            trees: cf.trees,
        },
    };
    crate::factory::new(
        wiring,
        cross_file,
        evaluate,
        config,
        RefusalSelection::from(UnspannedRefusal),
        headings,
        Off,
    )
}

fn run_crate_factory_end_to_end_scenario() -> Result<OutcomeSummary, QueryError> {
    let config = QueryConfig {
        cache: CacheSelection::Memory,
        corpus: CorpusSelection::Memory {
            files: Vec::new(),
            inventory: GivenProjectInventory::default(),
        },
        pack_cache: PackCacheSelection::Disabled,
        memory: MemorySelection::Fixed {
            budget: Ok(QueryMemoryBytes(10_000_u64)),
            resident: Ok(QueryMemoryBytes(100_u64)),
        },
        scheduler: SchedulerSelection::Sequential,
        closed_workers: ClosedWorkersLimit::SchedulerWidth,
        session_report: SessionReportSelection::CheckSessionLine,
        row_keeping: RowKeeping::OnePerKey,
        unclaimed: UnclaimedFiles::Ignore,
    };
    let uc = build_factory_use_case(
        config,
        QueryHeadingsSelection::Custom(|_: &RyoQlQuery| {
            Ok(vec![ColumnName::from("lines".to_owned())])
        }),
    );
    let sample_observation = RuleObservation {
        alias: ObservationName::from("obs".to_owned()),
        producer_output: ObservationName::from("out".to_owned()),
        columns: Vec::new(),
        producers: RuleProducers::All,
    };
    assert_eq!(sample_observation.producer_output.as_ref(), "out");
    let report = uc.query(fixtures::single_rule_request(vec![("a.ext", "fn_alpha\n")]))?;
    assert_eq!(report.rows.len(), 1_usize);
    assert_eq!(uc.check_budget()?, BudgetCheck::Fits);
    assert!(matches!(uc.session_report(), SessionReportOutput::Line(_)));
    Ok(OutcomeSummary {
        numbers: vec![i64::try_from(report.rows.len()).unwrap_or(i64::MAX)],
        load_calls: 0_usize,
        scan_calls: 0_usize,
    })
}

fn disk_query_config(root: &Path, cache_dir: &Path, memory: MemorySelection) -> QueryConfig {
    QueryConfig {
        cache: CacheSelection::FileRunning {
            directory: cache_dir.to_path_buf(),
        },
        corpus: CorpusSelection::Disk {
            root: RootPath::from(root.to_string_lossy().into_owned()),
            beside: Vec::new(),
            skipped_directories: Vec::new(),
        },
        pack_cache: PackCacheSelection::Disabled,
        memory,
        scheduler: SchedulerSelection::Sequential,
        closed_workers: ClosedWorkersLimit::SchedulerWidth,
        session_report: SessionReportSelection::Off,
        row_keeping: RowKeeping::OnePerKey,
        unclaimed: UnclaimedFiles::Ignore,
    }
}

fn run_fixed_budget_probe_error_scenario() -> OutcomeSummary {
    let repo = TempDir::new().expect("temp repo");
    let cache_dir = TempDir::new().expect("temp cache");
    std::fs::write(repo.path().join("a.ext"), "fn_alpha\n").expect("write a.ext");
    let mut rules = BTreeMap::new();
    let _prev = rules.insert(
        fixtures::rule_id(WrittenText::from("r1".to_owned())),
        fixtures::named_query(fixtures::line_count_query()),
    );
    let query_req = BatchQueryRequest {
        root: repo.path().to_path_buf(),
        corpus: QueryCorpus::Disk(DiskListing::Walked),
        overlay: Vec::new(),
        rules,
        file_globs: Vec::new(),
        host_tables: Vec::new(),
        language: QueryLanguage::Recognized,
        project: QueryProjectScope::default(),
    };
    let headings = || -> QueryHeadingsSelection {
        QueryHeadingsSelection::Custom(|_: &RyoQlQuery| {
            Ok(vec![ColumnName::from("lines".to_owned())])
        })
    };
    // Prime warm cache first so we also prove warm query hits fail closed on broken memory probes.
    let healthy_uc = build_factory_use_case(
        disk_query_config(
            repo.path(),
            cache_dir.path(),
            MemorySelection::Fixed {
                budget: Ok(QueryMemoryBytes(10_000_u64)),
                resident: Ok(QueryMemoryBytes(100_u64)),
            },
        ),
        headings(),
    );
    let warmed = healthy_uc
        .query(query_req.clone())
        .expect("healthy warm-up must succeed");
    assert_eq!(warmed.rows.len(), 1_usize);

    let broken_uc = build_factory_use_case(
        disk_query_config(
            repo.path(),
            cache_dir.path(),
            MemorySelection::Fixed {
                budget: Err(QueryDiagnostic("fixed budget probe broken".to_owned())),
                resident: Ok(QueryMemoryBytes(100_u64)),
            },
        ),
        headings(),
    );
    let is_mem_io = |err: &QueryError| {
        matches!(
            err,
            QueryError::Io {
                what: FailedPort::Memory,
                ..
            }
        )
    };
    assert!(is_mem_io(
        &broken_uc.check_budget().expect_err("check_budget fails")
    ));
    let rows_err = broken_uc
        .rows(RunRequest {
            root: repo.path().to_path_buf(),
            queries: vec![fixtures::line_count_query()],
            limit: MaxRows::from(10_usize),
        })
        .expect_err("rows fails");
    assert!(is_mem_io(&rows_err));
    assert!(is_mem_io(
        &broken_uc
            .query(query_req.clone())
            .expect_err("query fails even on warm cache")
    ));
    let batch = broken_uc.query_batch(BatchQueryRequests(vec![query_req]));
    assert_eq!(batch.0.len(), 1_usize);
    assert!(matches!(batch.0.first(), Some(Err(err)) if is_mem_io(err)));
    OutcomeSummary {
        numbers: vec![2_i64],
        load_calls: 0_usize,
        scan_calls: 0_usize,
    }
}

fn run_mid_execution_cross_file_budget_scenario() -> OutcomeSummary {
    let repo = TempDir::new().expect("temp repo");
    let cache_dir = TempDir::new().expect("temp cache");
    std::fs::write(repo.path().join("a.ext"), "fn_alpha\n").expect("write a.ext");
    let uc = build_factory_use_case(
        disk_query_config(
            repo.path(),
            cache_dir.path(),
            MemorySelection::Fixed {
                budget: Ok(QueryMemoryBytes(100_u64)),
                resident: Ok(QueryMemoryBytes(500_u64)),
            },
        ),
        QueryHeadingsSelection::Custom(|_: &RyoQlQuery| {
            Ok(vec![ColumnName::from("path".to_owned())])
        }),
    );
    let cf_query = RyoQlQuery::try_from(QueryView::from(
        "let rows = select path from \"filesystem.file\";\nemit rows subject path key(path);",
    ))
    .expect("valid cross-file query");
    let mut rules = BTreeMap::new();
    let _prev = rules.insert(
        fixtures::rule_id(WrittenText::from("cf".to_owned())),
        fixtures::named_query(cf_query),
    );
    let err = uc
        .query(BatchQueryRequest {
            root: repo.path().to_path_buf(),
            corpus: QueryCorpus::Disk(DiskListing::Walked),
            overlay: Vec::new(),
            rules,
            file_globs: Vec::new(),
            host_tables: Vec::new(),
            language: QueryLanguage::Recognized,
            project: QueryProjectScope::default(),
        })
        .expect_err("over-budget query must abort and suppress publication");
    assert!(
        matches!(
            err,
            QueryError::MemoryBudgetExceeded {
                used: 500_u64,
                budget: 100_u64,
                ..
            } | QueryError::Execution { .. }
        ),
        "expected budget failure, got {err:?}"
    );
    assert!(
        !cache_dir.path().join("findings.bin").exists(),
        "budget-aborted query must not publish findings cache"
    );

    let seq_memory = SequencedMemory {
        budget: Ok(MemoryBytes::from(500_u64)),
        residents: vec![
            Ok(MemoryBytes::from(100_u64)),
            Ok(MemoryBytes::from(900_u64)),
        ],
        budget_calls: Arc::new(AtomicUsize::new(0_usize)),
        resident_calls: Arc::new(AtomicUsize::new(0_usize)),
    };
    let seq_uc = build_sequenced_memory_use_case(seq_memory, |_: &RyoQlQuery| {
        Ok(vec![ColumnName::from("lines".to_owned())])
    });
    let seq_err = seq_uc
        .query(fixtures::single_rule_request(vec![("a.txt", "hello")]))
        .expect_err("mid-run resident spike must fail query() at publish gate");
    assert!(matches!(
        seq_err,
        QueryError::MemoryBudgetExceeded {
            used: 900_u64,
            budget: 500_u64,
            ..
        }
    ));
    OutcomeSummary {
        numbers: vec![1_i64],
        load_calls: 0_usize,
        scan_calls: 0_usize,
    }
}

fn run_rows_duplicate_key_and_cache_isolation_scenario() -> Result<OutcomeSummary, QueryError> {
    let repo = TempDir::new().expect("temp repo");
    let cache_dir = TempDir::new().expect("temp cache");
    std::fs::write(repo.path().join("a.ext"), "fn_alpha fn_alpha\n").expect("write a.ext");
    let dup_query = RyoQlQuery::try_from(QueryView::from(
        "let rows = select id, name from \"function\";\nemit rows subject name key(name);",
    ))
    .expect("valid duplicate-key function query");

    let build_uc = || {
        build_factory_use_case(
            QueryConfig {
                cache: CacheSelection::FileRunning {
                    directory: cache_dir.path().to_path_buf(),
                },
                corpus: CorpusSelection::Disk {
                    root: RootPath::from(repo.path().to_string_lossy().into_owned()),
                    beside: Vec::new(),
                    skipped_directories: Vec::new(),
                },
                pack_cache: PackCacheSelection::Disabled,
                memory: MemorySelection::Fixed {
                    budget: Ok(QueryMemoryBytes(10_000_u64)),
                    resident: Ok(QueryMemoryBytes(100_u64)),
                },
                scheduler: SchedulerSelection::Sequential,
                closed_workers: ClosedWorkersLimit::SchedulerWidth,
                session_report: SessionReportSelection::Off,
                row_keeping: RowKeeping::OnePerKey,
                unclaimed: UnclaimedFiles::Ignore,
            },
            QueryHeadingsSelection::Custom(|_: &RyoQlQuery| {
                Ok(vec![
                    ColumnName::from("id".to_owned()),
                    ColumnName::from("name".to_owned()),
                ])
            }),
        )
    };

    let uc = build_uc();
    let mut rules = BTreeMap::new();
    let _prev = rules.insert(
        fixtures::rule_id(WrittenText::from("1".to_owned())),
        fixtures::named_query(dup_query.clone()),
    );
    let query_req = BatchQueryRequest {
        root: repo.path().to_path_buf(),
        corpus: QueryCorpus::Disk(DiskListing::Walked),
        overlay: Vec::new(),
        rules,
        file_globs: Vec::new(),
        host_tables: Vec::new(),
        language: QueryLanguage::Recognized,
        project: QueryProjectScope::default(),
    };
    let query_report = uc.query(query_req.clone())?;
    assert_eq!(query_report.rows.len(), 1_usize);

    let rows_report = uc.rows(RunRequest {
        root: repo.path().to_path_buf(),
        queries: vec![dup_query.clone()],
        limit: MaxRows::from(10_usize),
    })?;
    assert_eq!(
        rows_report.columns,
        vec![
            ColumnName::from("id".to_owned()),
            ColumnName::from("name".to_owned()),
            ColumnName::from("line".to_owned()),
            ColumnName::from("column".to_owned()),
        ]
    );
    assert_eq!(rows_report.total, RowCount::from(2_usize));
    assert_eq!(rows_report.shown, RowCount::from(2_usize));
    assert_eq!(rows_report.rows.len(), 2_usize);

    let uc_warm = build_uc();
    let query_warm = uc_warm.query(query_req)?;
    assert_eq!(query_warm.rows.len(), 1_usize);
    let rows_warm = uc_warm.rows(RunRequest {
        root: repo.path().to_path_buf(),
        queries: vec![dup_query],
        limit: MaxRows::from(10_usize),
    })?;
    assert_eq!(rows_warm.total, RowCount::from(2_usize));
    assert_eq!(rows_warm.rows.len(), 2_usize);
    Ok(OutcomeSummary {
        numbers: vec![
            i64::try_from(query_report.rows.len()).unwrap_or(i64::MAX),
            i64::try_from(rows_report.rows.len()).unwrap_or(i64::MAX),
            i64::try_from(query_warm.rows.len()).unwrap_or(i64::MAX),
            i64::try_from(rows_warm.rows.len()).unwrap_or(i64::MAX),
        ],
        load_calls: 0_usize,
        scan_calls: 0_usize,
    })
}

fn run_mismatched_disk_root_scenario() -> OutcomeSummary {
    let dir_a = TempDir::new().expect("dir_a");
    let dir_b = TempDir::new().expect("dir_b");
    std::fs::write(dir_a.path().join("a.ext"), "fn_alpha\n").expect("write a.ext");
    std::fs::write(dir_b.path().join("b.ext"), "fn_beta\n").expect("write b.ext");
    let uc = build_factory_use_case(
        QueryConfig {
            cache: CacheSelection::Discard,
            corpus: CorpusSelection::Disk {
                root: RootPath::from(dir_a.path().to_string_lossy().into_owned()),
                beside: Vec::new(),
                skipped_directories: Vec::new(),
            },
            pack_cache: PackCacheSelection::Disabled,
            memory: MemorySelection::Fixed {
                budget: Ok(QueryMemoryBytes(10_000_u64)),
                resident: Ok(QueryMemoryBytes(100_u64)),
            },
            scheduler: SchedulerSelection::Sequential,
            closed_workers: ClosedWorkersLimit::SchedulerWidth,
            session_report: SessionReportSelection::Off,
            row_keeping: RowKeeping::OnePerKey,
            unclaimed: UnclaimedFiles::Ignore,
        },
        QueryHeadingsSelection::Custom(|_: &RyoQlQuery| {
            Ok(vec![ColumnName::from("lines".to_owned())])
        }),
    );

    let mut rules = BTreeMap::new();
    let _prev = rules.insert(
        fixtures::rule_id(WrittenText::from("r1".to_owned())),
        fixtures::named_query(fixtures::line_count_query()),
    );
    let query_err = uc
        .query(BatchQueryRequest {
            root: dir_b.path().to_path_buf(),
            corpus: QueryCorpus::Disk(DiskListing::Walked),
            overlay: Vec::new(),
            rules: rules.clone(),
            file_globs: Vec::new(),
            host_tables: Vec::new(),
            language: QueryLanguage::Recognized,
            project: QueryProjectScope::default(),
        })
        .expect_err("mismatched disk root must fail query()");
    assert!(matches!(
        query_err,
        QueryError::Io {
            what: FailedPort::Corpus,
            ..
        }
    ));

    let repo_err = uc
        .query(BatchQueryRequest {
            root: dir_a.path().to_path_buf(),
            corpus: QueryCorpus::Disk(DiskListing::Walked),
            overlay: Vec::new(),
            rules,
            file_globs: Vec::new(),
            host_tables: Vec::new(),
            language: QueryLanguage::Recognized,
            project: QueryProjectScope {
                authority: QueryProjectAuthority {
                    repository: ProjectRepository::Disk(dir_b.path().to_path_buf()),
                    inventory: ProjectInventory::FromCorpus,
                },
                ..QueryProjectScope::default()
            },
        })
        .expect_err("mismatched ProjectRepository::Disk must fail query()");
    assert!(matches!(
        repo_err,
        QueryError::Io {
            what: FailedPort::Corpus,
            ..
        }
    ));

    check_unsorted_listed_inventory(&uc, dir_a.path());

    let rows_err = uc
        .rows(RunRequest {
            root: dir_b.path().to_path_buf(),
            queries: vec![fixtures::line_count_query()],
            limit: MaxRows::from(10_usize),
        })
        .expect_err("mismatched disk root must fail rows()");
    assert!(
        matches!(
            rows_err,
            QueryError::Io {
                what: FailedPort::Corpus,
                ..
            }
        ),
        "expected Io(Corpus) for mismatched rows root, got {rows_err:?}"
    );
    OutcomeSummary {
        numbers: vec![2_i64],
        load_calls: 0_usize,
        scan_calls: 0_usize,
    }
}

fn check_unsorted_listed_inventory(uc: &impl QueryUseCase, root: &Path) {
    let cf_query = RyoQlQuery::try_from(QueryView::from(
        "let rows = select path from \"filesystem.file\";\nemit rows subject path key(path);",
    ))
    .expect("valid cross-file query");
    let mut cf_rules = BTreeMap::new();
    let _prev_cf = cf_rules.insert(
        fixtures::rule_id(WrittenText::from("cf".to_owned())),
        fixtures::named_query(cf_query),
    );
    let unsorted_report = uc
        .query(BatchQueryRequest {
            root: root.to_path_buf(),
            corpus: QueryCorpus::Disk(DiskListing::Walked),
            overlay: Vec::new(),
            rules: cf_rules,
            file_globs: Vec::new(),
            host_tables: Vec::new(),
            language: QueryLanguage::Recognized,
            project: QueryProjectScope {
                authority: QueryProjectAuthority {
                    repository: ProjectRepository::FromCorpus,
                    inventory: ProjectInventory::Listed(vec![
                        FilePath::from("z.ext".to_owned()),
                        FilePath::from("a.ext".to_owned()),
                        FilePath::from("z.ext".to_owned()),
                    ]),
                },
                ..QueryProjectScope::default()
            },
        })
        .expect("unsorted ProjectInventory::Listed must canonicalize before engine binary search");
    assert_eq!(unsorted_report.rows.len(), 1_usize);
}

fn run_dynamic_disk_multi_root_scenario() -> Result<OutcomeSummary, QueryError> {
    let dir_a = TempDir::new().expect("dir_a");
    let dir_b = TempDir::new().expect("dir_b");
    let cache_dir = TempDir::new().expect("cache_dir");
    std::fs::write(dir_a.path().join("a.ext"), "fn_alpha\n").expect("write a.ext");
    std::fs::write(dir_b.path().join("b1.ext"), "fn_beta\n").expect("write b1.ext");
    std::fs::write(dir_b.path().join("b2.ext"), "fn_gamma\n").expect("write b2.ext");

    let uc = build_factory_use_case(
        QueryConfig {
            cache: CacheSelection::FileExplicit {
                directory: cache_dir.path().to_path_buf(),
                build: QueryBuildTag("dynamic-disk-test".to_owned()),
            },
            corpus: CorpusSelection::DynamicDisk {
                beside: Vec::new(),
                skipped_directories: Vec::new(),
            },
            scheduler: SchedulerSelection::Rayon(QueryWorkers(2_u32)),
            ..QueryConfig::default()
        },
        QueryHeadingsSelection::Custom(|_: &RyoQlQuery| {
            Ok(vec![ColumnName::from("lines".to_owned())])
        }),
    );

    let req_a = full_disk_query_request(dir_a.path(), "r1", fixtures::line_count_query());
    let req_b = full_disk_query_request(dir_b.path(), "r1", fixtures::line_count_query());
    let batch = uc.query_batch(BatchQueryRequests(vec![req_a, req_b]));
    let report_a = batch.0[0].as_ref().expect("root A query succeeds");
    let report_b = batch.0[1].as_ref().expect("root B query succeeds");
    assert_eq!(report_a.rows.len(), 1_usize);
    assert_eq!(report_b.rows.len(), 2_usize);

    let rows_a = uc.rows(RunRequest {
        root: dir_a.path().to_path_buf(),
        queries: vec![fixtures::line_count_query()],
        limit: MaxRows::from(10_usize),
    })?;
    let rows_b = uc.rows(RunRequest {
        root: dir_b.path().to_path_buf(),
        queries: vec![fixtures::line_count_query()],
        limit: MaxRows::from(10_usize),
    })?;
    assert_eq!(rows_a.total, RowCount::from(1_usize));
    assert_eq!(rows_b.total, RowCount::from(2_usize));

    let missing_root = dir_a.path().join("does-not-exist");
    let missing_err = uc
        .query(full_disk_query_request(
            &missing_root,
            "r1",
            fixtures::line_count_query(),
        ))
        .expect_err("nonexistent dynamic root must fail with Io(Corpus)");
    assert!(matches!(
        missing_err,
        QueryError::Io {
            what: FailedPort::Corpus,
            ..
        }
    ));

    let mut mismatched = full_disk_query_request(dir_a.path(), "r1", fixtures::line_count_query());
    mismatched.project.authority.repository = ProjectRepository::Disk(dir_b.path().to_path_buf());
    let repo_err = uc
        .query(mismatched)
        .expect_err("mismatched ProjectRepository::Disk on DynamicDisk must fail with Io(Corpus)");
    assert!(matches!(
        repo_err,
        QueryError::Io {
            what: FailedPort::Corpus,
            ..
        }
    ));

    Ok(OutcomeSummary {
        numbers: vec![
            i64::try_from(report_a.rows.len()).unwrap_or(i64::MAX),
            i64::try_from(report_b.rows.len()).unwrap_or(i64::MAX),
            i64::try_from(usize::from(rows_a.total)).unwrap_or(i64::MAX),
            i64::try_from(usize::from(rows_b.total)).unwrap_or(i64::MAX),
        ],
        load_calls: 0_usize,
        scan_calls: 0_usize,
    })
}

fn run_persistent_cache_round_trip_scenario() -> Result<OutcomeSummary, QueryError> {
    let cache_dir = TempDir::new().expect("cache_dir");
    let build = QueryBuildTag("sdk-cache-build".to_owned());
    let make_file_uc = || {
        build_factory_use_case(
            QueryConfig {
                cache: CacheSelection::FileExplicit {
                    directory: cache_dir.path().to_path_buf(),
                    build: build.clone(),
                },
                ..QueryConfig::default()
            },
            QueryHeadingsSelection::Empty,
        )
    };
    let writer = make_file_uc();
    assert_eq!(
        writer.cache_build_identity()?,
        QueryBuildIdentity::Tagged(build.clone())
    );
    let scope = QueryKeptScope {
        key: QueryScopeKey([7_u8; 16]),
        payload: Bytes::from(b"persisted-payload".to_vec()),
    };
    assert_eq!(
        writer.cache_keep(super::types::QueryKeptScopes(vec![scope.clone()]))?,
        QueryCacheKeepOutcome::Kept
    );

    verify_direct_store(&cache_dir, &build, &scope)?;
    let reader = make_file_uc();
    let snapshot = reader.cache_read()?;
    assert_eq!(snapshot.persistence, QueryCachePersistence::Active);
    assert_eq!(snapshot.scopes, vec![scope.clone()]);

    let unavailable = build_factory_use_case(
        QueryConfig {
            cache: CacheSelection::FileUnavailable {
                directory: cache_dir.path().to_path_buf(),
                failure: QueryDiagnostic("missing executable build id".to_owned()),
            },
            ..QueryConfig::default()
        },
        QueryHeadingsSelection::Empty,
    );
    assert!(matches!(
        unavailable.cache_build_identity(),
        Err(QueryError::Io {
            what: FailedPort::Cache,
            ..
        })
    ));
    assert!(matches!(
        unavailable.cache_read(),
        Err(QueryError::Io {
            what: FailedPort::Cache,
            ..
        })
    ));

    let blocked_file = cache_dir.path().join("not-a-directory");
    std::fs::write(&blocked_file, b"file").expect("create regular file");
    let unwritable = build_factory_use_case(
        QueryConfig {
            cache: CacheSelection::FileExplicit {
                directory: blocked_file,
                build: QueryBuildTag("unwritable".to_owned()),
            },
            ..QueryConfig::default()
        },
        QueryHeadingsSelection::Empty,
    );
    assert!(matches!(
        unwritable.cache_keep(super::types::QueryKeptScopes(vec![scope])),
        Err(QueryError::Io {
            what: FailedPort::Cache,
            ..
        })
    ));

    let discard = build_factory_use_case(
        QueryConfig {
            cache: CacheSelection::Discard,
            ..QueryConfig::default()
        },
        QueryHeadingsSelection::Empty,
    );
    assert_eq!(
        discard.cache_build_identity()?,
        QueryBuildIdentity::Unscoped
    );
    assert_eq!(
        discard.cache_keep(super::types::QueryKeptScopes(Vec::new()))?,
        QueryCacheKeepOutcome::Discarded
    );
    assert_eq!(
        discard.cache_read()?.persistence,
        QueryCachePersistence::Discard
    );

    Ok(OutcomeSummary {
        numbers: vec![i64::try_from(snapshot.scopes.len()).unwrap_or(i64::MAX)],
        load_calls: 0_usize,
        scan_calls: 0_usize,
    })
}

fn run_scheduler_verify_and_closed_workers_scenario() -> Result<OutcomeSummary, QueryError> {
    let repo = TempDir::new().expect("repo");
    std::fs::write(repo.path().join("a.ext"), "fn_alpha\n").expect("write a.ext");

    let rayon_uc = build_factory_use_case(
        QueryConfig {
            corpus: CorpusSelection::DynamicDisk {
                beside: Vec::new(),
                skipped_directories: Vec::new(),
            },
            scheduler: SchedulerSelection::Rayon(QueryWorkers(2_u32)),
            closed_workers: ClosedWorkersLimit::Capped(QueryWorkers(1_u32)),
            ..QueryConfig::default()
        },
        QueryHeadingsSelection::Empty,
    );
    rayon_uc.verify_scheduler()?;
    let report = rayon_uc.query(full_disk_query_request(
        repo.path(),
        "r1",
        fixtures::line_count_query(),
    ))?;
    assert_eq!(report.rows.len(), 1_usize);

    let seq_uc = build_factory_use_case(
        QueryConfig {
            scheduler: SchedulerSelection::Sequential,
            ..QueryConfig::default()
        },
        QueryHeadingsSelection::Empty,
    );
    seq_uc.verify_scheduler()?;
    SchedulerSelection::Sequential.verify_scheduler(Off)?;

    let unavailable_uc = build_factory_use_case(
        QueryConfig {
            scheduler: SchedulerSelection::Unavailable(QueryDiagnostic(
                "pool init refused".to_owned(),
            )),
            ..QueryConfig::default()
        },
        QueryHeadingsSelection::Empty,
    );
    assert!(matches!(
        unavailable_uc.verify_scheduler(),
        Err(QueryError::Execution { .. })
    ));

    Ok(OutcomeSummary {
        numbers: vec![i64::try_from(report.rows.len()).unwrap_or(i64::MAX)],
        load_calls: 0_usize,
        scan_calls: 0_usize,
    })
}

fn run_typed_round_tally_and_node_counters_scenario() -> OutcomeSummary {
    let uc = build_factory_use_case(
        QueryConfig {
            session_report: SessionReportSelection::NodeCountersEvent,
            ..QueryConfig::default()
        },
        QueryHeadingsSelection::Empty,
    );
    let ok_req = fixtures::single_rule_request(vec![("a.ext", "fn_alpha\n")]);
    let mut bad_req = fixtures::single_rule_request(vec![("b.ext", "fn_beta\n")]);
    bad_req.language = QueryLanguage::Named(LanguageName::from("unknown_lang".to_owned()));

    let events = Events::default();
    let mut batch_slot = None;
    events.observe(|| {
        batch_slot = Some(uc.query_batch_with_tally(BatchQueryRequests(vec![ok_req, bad_req])));
    });
    let batch = batch_slot.expect("observed batch result");
    assert!(
        events.take().iter().any(|line| {
            line.contains("ryo::node_counters") && line.contains("runs=") && line.contains("nodes=")
        }),
        "NodeCountersEvent must emit tracing::info! on target ryo::node_counters"
    );
    assert_eq!(batch.round_tally.calls, QueryNumber(2_i64));
    assert_eq!(batch.round_tally.requests, QueryNumber(2_i64));
    assert_eq!(batch.round_tally.failed_calls, QueryNumber(1_i64));
    assert_eq!(batch.round_tally.refused, QueryNumber(1_i64));
    assert_eq!(batch.round_tally.reasons.len(), 1_usize);
    let ok_report = batch.results[0].as_ref().expect("slot 0 succeeds");
    assert_eq!(ok_report.round_tally.calls, QueryNumber(2_i64));
    assert_eq!(ok_report.round_tally.failed_calls, QueryNumber(1_i64));

    OutcomeSummary {
        numbers: vec![batch.round_tally.calls.0, batch.round_tally.failed_calls.0],
        load_calls: 0_usize,
        scan_calls: 0_usize,
    }
}

struct CountingMemoryProbe {
    budget_calls: Arc<AtomicUsize>,
    resident_calls: Arc<AtomicUsize>,
}

impl MemoryOutboundPort for CountingMemoryProbe {
    fn budget(&self) -> Result<MemoryBytes, MemoryError> {
        let _prev = self.budget_calls.fetch_add(1_usize, Ordering::SeqCst);
        Ok(MemoryBytes::from(u64::MAX))
    }

    fn resident_bytes(&self) -> Result<MemoryBytes, MemoryError> {
        let _prev = self.resident_calls.fetch_add(1_usize, Ordering::SeqCst);
        Ok(MemoryBytes::from(100_u64))
    }
}

fn build_route_for_engine<Cf, V, O, I>(
    _cf: &Cf,
    _visit: &V,
    openers: O,
    kit: I,
) -> impl RouteServicePort<
    ScanFamily: ScanFamilyServicePort<
        Project = Cf::Population,
        Stores = FakeStore,
        Locate = V::Locate,
        Openers = O,
        Instruments = I,
    >,
> + Clone
+ use<Cf, V, O, I>
where
    Cf: CrossFileServicePort<Instruments = I>,
    Cf::Population: 'static,
    V: FileVisitServicePort<FakeStore>,
    V::Locate: Clone + Send + Sync,
    O: WholeFileOpenersServicePort<Instruments = I> + Send + Sync,
    I: Instruments,
{
    domain_route_factory::new::<FakeStore, Cf::Population, V::Locate, O, I>(openers, kit)
}

fn build_counting_budget_cross_file<B>(
    budget: B,
    scheduler: SelectedScheduler<Arc<SchedulerFake>, Arc<SchedulerFake>>,
) -> (
    impl CrossFileServicePort<Instruments = Off, Store = FakeStore>,
    impl InternServicePort<Instruments = Off> + Clone,
)
where
    B: RuleBudgetServicePort + 'static,
{
    let words = catalog_factory::dictionaries(Off);
    let cf = cross_file_parts::cross_file_wiring(
        Arc::new(FakeStore),
        Arc::new(full_stack::ext_language_port()),
        DummyMissing,
        &words,
        Off,
    );
    let prefix = cf.prefix;
    let eval_svc = ryo_engine::cross_file::concepts::evaluate::factory::new(
        cf.evaluate_services,
        CompletenessParts {
            runner: move |store| cross_file_parts::runner_with_prefix(store, prefix.clone(), Off),
            operators: cf.operators,
            classifier: cf.classifier,
        },
        cf.locate,
        budget,
        Off,
        words.clone(),
        cf.trees,
    );
    let spread = spread_factory::new(scheduler, ShardCap::Unlimited, Off);
    let cross_file = ryo_engine::cross_file::factory::new(
        cf.population,
        CrossFileWorkers {
            stores: cf.stores,
            carry: cf.carry,
            project_collect: cf.project_collect,
            framing: cf.framing,
            evaluate: eval_svc,
            last_reader: cf.last_reader,
        },
        words.clone(),
        spread,
        Off,
    );
    (cross_file, words)
}

fn build_counting_budget_use_case(
    budget_calls: Arc<AtomicUsize>,
    resident_calls: Arc<AtomicUsize>,
) -> impl QueryUseCase {
    let budget = budget_factory::new(
        SelectedMemory::Port(CountingMemoryProbe {
            budget_calls,
            resident_calls,
        }),
        BudgetLimit::Probed,
        Off,
    );
    let scheduler = SelectedScheduler::<Arc<SchedulerFake>, Arc<SchedulerFake>>::Sequential(
        Arc::new(SchedulerFake::with_workers(WorkerCount::from(1_u32))),
    );
    let (cross_file, words) = build_counting_budget_cross_file(budget.clone(), scheduler.clone());
    let binder = ryo_programs::bind::factory::new(
        plan_factory::lower(Off),
        ryo_operators::prepare::concepts::logical_program::factory::new(Off),
        plan_factory::prepare(words.clone(), Off),
        ryo_programs::bind::concepts::classification::factory::new(
            catalog_factory::catalog(Off),
            words.clone(),
            Off,
        ),
        ryo_programs::bind::concepts::binding_merge::factory::new(Off),
        words,
        Off,
    );
    let (visit, lend) = visit_factory::visit_and_lend(FakeStore, binder, Off);
    let route = build_route_for_engine(&cross_file, &visit, full_stack::full_openers(), Off);
    let scan = ryo_engine::factory::new(
        ryo_engine::demand::factory::new(Off),
        visit,
        lend,
        route.scan_family(),
        Off,
    );
    let domain = fixtures::test_domain(route, Off);
    let corpus = Arc::new(SelectedCorpus::<CorpusFake, CorpusFake>::Memory(
        CorpusFake::from_files(vec![
            corpus_file("a.ext", b"fn_alpha\n"),
            corpus_file("b.ext", b"fn_beta\n"),
        ]),
    ));
    let observer_host = slot_observer_factory::new(
        Arc::clone(&corpus),
        Arc::clone(&domain.admission.keys.answer_codec),
        Off,
    );
    let pipeline = pipeline_factory::new(
        CorePipelineParts {
            engines: Engines { scan, cross_file },
            rules: RuleSelection {
                language: full_stack::ext_language_port(),
                loading: Loading {
                    load: uncached_full_load(),
                    path_globs: globset_globs::new(Off),
                },
            },
        },
        SelectedStorage {
            inventory: Inventory {
                corpus,
                observer_host,
            },
            cache: SelectedCache::<CacheFake, CacheFake, CacheFake>::Discard(CacheFake::new()),
        },
        SelectedRuntime {
            reporting: Reporting {
                session_report: SelectedSessionReport::<
                    SessionReportFake,
                    SessionReportFake,
                    SessionReportFake,
                >::Off(SessionReportFake::default()),
                refusal: SelectedRefusal::<
                    RefusalFake,
                    fn(&RyoQlQuery, &[HostedRelation]) -> Refusal,
                >::Port(RefusalFake::unspanned()),
            },
            scheduler,
        },
        domain,
        RowKeeping::OnePerKey,
        UnclaimedPolicy::Ignore,
        Off,
    );
    super::factory::new(
        pipeline,
        SelectedHeadings::<
            QueryHeadingsFake,
            fn(&RyoQlQuery) -> Result<Vec<ColumnName>, QueryDiagnostic>,
        >::Port(QueryHeadingsFake::empty()),
        decode_factory::new(ryo_engine::answers::factory::new(Off), Off),
        budget,
        Off,
    )
}

fn run_single_probe_memory_budget_scenario() -> Result<OutcomeSummary, QueryError> {
    let budget_calls = Arc::new(AtomicUsize::new(0_usize));
    let resident_calls = Arc::new(AtomicUsize::new(0_usize));
    let uc = build_counting_budget_use_case(Arc::clone(&budget_calls), Arc::clone(&resident_calls));

    let cf_query = RyoQlQuery::try_from(QueryView::from(
        "let rows = select path from \"filesystem.file\";\nemit rows subject path key(path);",
    ))
    .expect("valid cross-file query");
    let mut rules = BTreeMap::new();
    let _p1 = rules.insert(
        fixtures::rule_id(WrittenText::from("r1".to_owned())),
        fixtures::named_query(cf_query.clone()),
    );
    let _p2 = rules.insert(
        fixtures::rule_id(WrittenText::from("r2".to_owned())),
        fixtures::named_query(cf_query),
    );
    let report = uc.query(BatchQueryRequest {
        root: PathBuf::from("/repo"),
        corpus: QueryCorpus::Disk(DiskListing::Walked),
        overlay: Vec::new(),
        rules,
        file_globs: Vec::new(),
        host_tables: Vec::new(),
        language: QueryLanguage::Recognized,
        project: QueryProjectScope::default(),
    })?;
    assert_eq!(report.rows.len(), 4_usize);
    assert_eq!(
        budget_calls.load(Ordering::SeqCst),
        1_usize,
        "a full multi-rule cross-file query run must call budget() exactly once"
    );
    assert!(
        resident_calls.load(Ordering::SeqCst) >= 3_usize,
        "resident_bytes() must still be probed at pre-run, cross-file rules, and publish gate"
    );

    Ok(OutcomeSummary {
        numbers: vec![
            i64::try_from(budget_calls.load(Ordering::SeqCst)).unwrap_or(i64::MAX),
            i64::try_from(report.rows.len() / 2_usize).unwrap_or(i64::MAX),
        ],
        load_calls: 0_usize,
        scan_calls: 0_usize,
    })
}

#[test]
fn succeeds() {
    cases::run(CASES, Word::Succeeds, subject);
    cases::run(&cases(), Word::Succeeds, run_scenario);
}

#[test]
fn refuses() {
    cases::run(CASES, Word::Refuses, subject);
    cases::run(&cases(), Word::Refuses, run_scenario);
}

#[test]
fn fails() {
    cases::run(&cases(), Word::Fails, run_scenario);
}

fn verify_direct_store(
    cache_dir: &TempDir,
    build: &QueryBuildTag,
    scope: &QueryKeptScope,
) -> Result<(), QueryError> {
    let direct = CacheSelection::FileExplicit {
        directory: cache_dir.path().to_path_buf(),
        build: build.clone(),
    }
    .open(Off);
    assert_eq!(
        (direct.lookup.identity)()?,
        QueryBuildIdentity::Tagged(build.clone())
    );
    assert_eq!((direct.lookup.read)()?.scopes, vec![scope.clone()]);
    assert_eq!(
        (direct.keep)(super::types::QueryKeptScopes(vec![scope.clone()]))?,
        QueryCacheKeepOutcome::Kept
    );
    Ok(())
}

fn refused_disk_requests(root: &Path) -> (BatchQueryRequest, BatchQueryRequest) {
    let broken = full_disk_query_request(root, "broken", fixtures::broken_query());
    let mut unknown = full_disk_query_request(root, "unknown", fixtures::line_count_query());
    unknown.language = QueryLanguage::Named(LanguageName::from("unknown".to_owned()));
    (broken, unknown)
}

fn disk_repository() -> TempDir {
    let directory = TempDir::new().expect("repository");
    std::fs::write(directory.path().join("source.txt"), "unused").expect("write source");
    directory
}
