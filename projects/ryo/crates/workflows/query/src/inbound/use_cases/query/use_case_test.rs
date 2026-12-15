//! Pipeline lifecycle, multi-worker determinism, cache invalidation matrix, and behavioral proofs
//! for `QueryUseCase`.

use super::errors::QueryError;
use super::fixtures::{
    CountingKernelLoad, FakeCrossFile, FakeLanguage, FakeScratch, ScanBehavior, broken_query,
    build_use_case, fake_cross_file, given_request, line_count_query, named_query, rule_id,
};
use super::interface::QueryUseCase as _;
use crate::application::pipeline::errors::PipelineError;
use crate::application::pipeline::types::{CaseSource, CorpusQueryRequest, Port, QueryReport};
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::admit::types::{HostRowNumber, SourceLanguage};
use crate::domain::decode::types::{Cell, Slot};
use crate::domain::route::service_test::fake_store::{
    Store as FakeStore, TestTable as FakeAnswers,
};
use crate::domain::route::types::{RequestHosts, SourceText};
use crate::inbound::use_cases::query::interface::QueryFactoryServicePort as _;
use crate::inbound::use_cases::query::types::PipelineEnv;
use crate::inbound::use_cases::query::types::PipelineParts;
use crate::outbound::cache::errors::CacheError;
use crate::outbound::cache::fixtures::fake::CacheFake;
use crate::outbound::cache::types::{CacheDirectory, CacheFailure};
use crate::outbound::corpus::fixtures::fake::CorpusFake;
use crate::outbound::corpus::interface::CorpusOutboundPort;
use crate::outbound::corpus::types::{FileExecutable, FileSize, ReadFailure};
use crate::outbound::memory::types::MemoryBytes;
use crate::outbound::path_globs::factory::globset as globset_globs;
use crate::outbound::path_globs::fixtures::fake::PathGlobsFake;
use crate::outbound::path_globs::interface::PathGlobsOutboundPort;
use crate::outbound::query_headings::types::Message;
use crate::outbound::refusal::fixtures::fake::RefusalFake;
use crate::outbound::refusal::types::Refusal;
use crate::outbound::scheduler::factory::rayon as rayon_scheduler;
use crate::outbound::scheduler::fixtures::fake::FailingSchedulerFake;
use crate::outbound::scheduler::interface::SchedulerOutboundPort;
use crate::outbound::scheduler::types::{WorkerCount, WorkersAsked};
use crate::outbound::session_report::fixtures::fake::SessionReportFake;
use crate::outbound::session_report::interface::SessionReportOutboundPort;
use ryo_engine::cross_file::interface::RuleBudgetServicePort;
use ryo_engine::selection::interface::SelectionServicePort as _;
use ryo_operators::prefix::interface::PrefixServicePort;

use instrumentation::recording::Recorder;
use ryo_engine::{
    AnswerWords, CrossFileSink, FileAnswers, FileRead, JobRules, PartialCause, PartialRead,
    PartialRelation, ProjectPopulation, ProviderFault, RuleAnswer, RuleOutcome, Scan, ScanCounters,
    ScanFile, ScanInputs, ScanResult, ScanWorkers,
};
use ryo_language::FileTrees;
use ryo_language::{FilePath, FileProject, SymbolTableService};
use ryo_plan::lower::types::WrittenText;
use ryo_relations::{
    catalog::types::Relation,
    description::types::{HostColumnName, HostKind, HostRelationName, LanguageName},
    row_writer::types::Missing,
};
use ryo_ryoql::{Attribution, ByteOffset, QuerySpan, RefusalMessage, RefusedKind, RefusedQuery};
use ryo_table::{
    table::types::{CellKind, CellWord, Count},
    tables::types::WorkerShare,
};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

/// Distinct lifecycle scenario executed by [`subject`].
#[derive(Clone, Copy, Debug)]
enum Scenario {
    ColdRunEmitsRows,
    WarmReplaySkipsLoadAndScan,
    SingleFileEditInvalidatesCache,
    FailedPublishReturnsComputedRows,
    BoundedSessionCacheCap,
    RayonMultiWorkerDeterminism,
    CacheLookupDegradesToMiss,
    UnknownSourceLanguageRefused,
    SpannedRuleRefusal,
    RefusedDiskRequests,
    SchedulerFailure,
    ProjectOnlyFilesystemFile,
    MixedClaimedAndUnclaimedLanguageFilled,
    MapDuplicateHostRelation,
    MapHostCellKind,
    MapHostRowWidth,
    MapIo,
    MapMemoryBudgetExceeded,
    MapMissingParameter,
    MapObservationBindings,
    MapObservationExecution,
    MapPathNotText,
    MapProjectPath,
    MapProvider,
    MapTooLarge,
    MapUnrunnable,
}

/// Observable summary compared by value in `Expect::Value`.
#[derive(Clone, Debug, PartialEq, Eq)]
struct OutcomeSummary {
    numbers: Vec<i64>,
    load_calls: usize,
    scan_calls: usize,
}

/// Deterministic scan emitting rows, syntax skips, and partial unknowns.
#[derive(Clone, Debug)]
struct RichScan<Trees, D> {
    dictionaries: core::marker::PhantomData<fn() -> (Trees, D)>,
    scans: Arc<AtomicUsize>,
}

impl<Trees: FileTrees, D: ryo_language::Dictionaries<Instruments = Recorder>> RichScan<Trees, D> {
    fn new() -> Self {
        Self {
            dictionaries: core::marker::PhantomData,
            scans: Arc::new(AtomicUsize::new(0_usize)),
        }
    }
}

impl<Trees: FileTrees, D: ryo_language::Dictionaries<Instruments = Recorder>> ScanWorkers
    for RichScan<Trees, D>
{
    type Instruments = Recorder;
    type Locate = Trees::Locate;
    type Store = FakeStore;
    type Host = RequestHosts;
    type Project = ProjectPopulation<
        FakeStore,
        Recorder,
        SymbolTableService,
        ryo_relations::FormService<
            ryo_relations::RowEncoder<Recorder>,
            ryo_relations::RowWriterService<Recorder>,
            Recorder,
        >,
        D,
    >;
    type Shared<'p>
        = ()
    where
        Self::Host: 'p;
    type Scratch<'s>
        = FakeScratch
    where
        Self: 's;

    fn share<'p>(&self, _inputs: ScanInputs<'p, Self::Host>) -> Self::Shared<'p>
    where
        Self::Host: 'p,
    {
    }
    fn open<'s, 'p>(
        &'s self,
        _shared: &'s Self::Shared<'p>,
        _share: WorkerShare,
        _rules: JobRules<'s>,
    ) -> Self::Scratch<'s>
    where
        Self::Host: 'p,
    {
        FakeScratch
    }
}

impl<Trees: FileTrees, D: ryo_language::Dictionaries<Instruments = Recorder>> Scan
    for RichScan<Trees, D>
{
    fn scan<'s, X, O>(
        &'s self,
        file: ScanFile<'_, Self::Project, O>,
        _scratch: &mut Self::Scratch<'s>,
        findings: &mut FileAnswers<Self::Store>,
        _cross_file: &mut X,
    ) -> ScanResult
    where
        X: CrossFileSink<Self::Store, Self::Instruments>,
        O: FileProject,
    {
        let _prev = self.scans.fetch_add(1_usize, Ordering::SeqCst);
        let raw_bytes: &[u8] = match file.read {
            FileRead::Available { bytes, .. } => bytes.into(),
            FileRead::Missing(_) | FileRead::Unreadable(_) => b"",
        };
        let len = u64::try_from(raw_bytes.len()).unwrap_or(u64::MAX);
        for enabled in file.rules.rules {
            let answer = if len.is_multiple_of(7_u64) && len > 0_u64 {
                RuleAnswer::SyntaxRejected
            } else {
                let partial = if len.is_multiple_of(5_u64) && len > 0_u64 {
                    vec![PartialRead {
                        relation: PartialRelation::Catalog(Relation::FilesystemLineCount),
                        cause: PartialCause::from("unrecognized".to_owned()),
                        lacking: Missing::Any,
                    }]
                } else {
                    Vec::new()
                };
                RuleAnswer::Rows {
                    rows: FakeAnswers::from_rows(
                        vec![CellKind::Number],
                        vec![(vec![CellWord::from(len)], 1_u32, 1_u32)],
                    ),
                    words: AnswerWords::new(),
                    partial,
                }
            };
            findings.rules.push(RuleOutcome {
                binding: enabled.binding,
                answer,
            });
        }
        ScanResult {
            counters: ScanCounters::default(),
            status: Ok(()),
        }
    }
}

/// Generic `PipelineEnv` wiring `RichScan` with real adapters or test doubles.
struct RealEnv<Prefix, B, Trees, D, C, G, S, R = SessionReportFake>(
    core::marker::PhantomData<Prefix>,
    core::marker::PhantomData<(B, Trees, D, C, G, S, R)>,
);

impl<
    Prefix: PrefixServicePort + 'static,
    B: RuleBudgetServicePort + 'static,
    Trees: FileTrees,
    D: ryo_language::Dictionaries<Instruments = Recorder>,
    C,
    G,
    S,
    R,
> PipelineEnv for RealEnv<Prefix, B, Trees, D, C, G, S, R>
where
    C: CorpusOutboundPort + 'static,
    G: PathGlobsOutboundPort + 'static,
    S: SchedulerOutboundPort + 'static,
    R: SessionReportOutboundPort + 'static,
{
    type CrossFile = FakeCrossFile<Prefix, B, Trees, D>;
    type Scan = RichScan<Trees, D>;
    type Language = FakeLanguage;
    type Load = CountingKernelLoad;
    type Corpus = C;
    type PathGlobs = G;
    type Cache = CacheFake;
    type SessionReport = R;
    type Refusal = RefusalFake;
    type Scheduler = S;
    type Instruments = Recorder;
}

/// Builds a deterministic request with one `line_count` rule over `sources`.
fn single_rule_request(sources: Vec<(&str, &str)>) -> CorpusQueryRequest {
    let mut rules = BTreeMap::new();
    let _prev = rules.insert(
        rule_id(WrittenText::from("r1".to_owned())),
        named_query(line_count_query()),
    );
    let case_sources = sources
        .into_iter()
        .map(|(path, text)| CaseSource {
            path: FilePath::from(path.to_owned()),
            text: SourceText::from(text),
            executable: FileExecutable::PosixNotExecutable,
        })
        .collect();
    given_request(rules, case_sources)
}

/// Extracts sorted integer subjects from a `QueryReport`.
fn sorted_numbers(report: &QueryReport) -> Vec<i64> {
    let mut out: Vec<i64> = report
        .rows
        .iter()
        .filter_map(|row| match row.subject {
            Slot::Value(Cell::Number(num)) => Some(i64::from(num)),
            Slot::Value(
                Cell::File(_) | Cell::Node(_) | Cell::Span(_) | Cell::Symbol(_) | Cell::Flag(_),
            )
            | Slot::Nothing => None,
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

/// Executes one lifecycle scenario and answers its typed [`OutcomeSummary`] or [`QueryError`].
fn subject(scenario: Scenario) -> Result<OutcomeSummary, QueryError> {
    match scenario {
        Scenario::ColdRunEmitsRows => run_cold_scenario(),
        Scenario::WarmReplaySkipsLoadAndScan => run_warm_replay_scenario(),
        Scenario::SingleFileEditInvalidatesCache => run_single_file_edit_scenario(),
        Scenario::FailedPublishReturnsComputedRows => run_failed_publish_scenario(),
        Scenario::BoundedSessionCacheCap => Ok(run_bounded_cache_scenario()),
        Scenario::RayonMultiWorkerDeterminism => run_rayon_determinism_scenario(),
        Scenario::CacheLookupDegradesToMiss => run_cache_lookup_degraded_scenario(),
        Scenario::UnknownSourceLanguageRefused => run_unknown_language_scenario(),
        Scenario::RefusedDiskRequests => run_refused_disk_requests_scenario(),
        Scenario::SpannedRuleRefusal => run_spanned_refusal_scenario(),
        Scenario::SchedulerFailure => run_scheduler_failure_scenario(),
        Scenario::ProjectOnlyFilesystemFile => run_project_only_filesystem_file_scenario(),
        Scenario::MixedClaimedAndUnclaimedLanguageFilled => {
            run_mixed_claimed_and_unclaimed_scenario()
        }
        Scenario::MapDuplicateHostRelation => {
            Err(QueryError::from(PipelineError::DuplicateHostRelation {
                name: HostRelationName::from("dup".to_owned()),
            }))
        }
        Scenario::MapHostCellKind => Err(QueryError::from(PipelineError::HostCellKind {
            relation: HostRelationName::from("rel".to_owned()),
            row: HostRowNumber::from(0_usize),
            column: HostColumnName::from("col".to_owned()),
            expected: HostKind::Number,
        })),
        Scenario::MapHostRowWidth => Err(QueryError::from(PipelineError::HostRowWidth {
            relation: HostRelationName::from("rel".to_owned()),
            row: HostRowNumber::from(0_usize),
            expected: Count::from(2_usize),
            given: Count::from(1_usize),
        })),
        Scenario::MapIo => Err(QueryError::from(PipelineError::Io {
            what: Port::Corpus,
            reason: ReadFailure::from("denied".to_owned()),
        })),
        Scenario::MapMemoryBudgetExceeded => {
            Err(QueryError::from(PipelineError::MemoryBudgetExceeded {
                used: MemoryBytes::from(900_u64),
                budget: MemoryBytes::from(500_u64),
                plans: vec![rule_id(WrittenText::from("r1".to_owned()))],
            }))
        }
        Scenario::MapMissingParameter => Err(QueryError::from(PipelineError::MissingParameter {
            id: rule_id(WrittenText::from("r1".to_owned())),
        })),
        Scenario::MapObservationBindings => {
            Err(QueryError::from(PipelineError::ObservationBindings {
                reason: Message::from("obs bind"),
            }))
        }
        Scenario::MapObservationExecution => {
            Err(QueryError::from(PipelineError::ObservationExecution {
                reason: Message::from("obs exec"),
            }))
        }
        Scenario::MapPathNotText => run_injected_refusal(),
        Scenario::MapProjectPath => Err(QueryError::from(PipelineError::ProjectPath {
            path: FilePath::from("bad".to_owned()),
        })),
        Scenario::MapProvider => Err(QueryError::from(PipelineError::Provider {
            provider: LanguageName::from("sample".to_owned()),
            code: ProviderFault::SpanOutsideFile,
        })),
        Scenario::MapTooLarge => Err(QueryError::from(PipelineError::TooLarge {
            size: FileSize::from(100_u64),
            budget: FileSize::from(50_u64),
        })),
        Scenario::MapUnrunnable => Err(QueryError::from(PipelineError::Unrunnable {
            id: rule_id(WrittenText::from("r1".to_owned())),
            reason: Message::from("unrunnable"),
        })),
    }
}

/// Cold run executes load and scan once and returns sorted numeric answers.
fn run_cold_scenario() -> Result<OutcomeSummary, QueryError> {
    let harness = build_use_case(
        WorkerCount::from(1_u32),
        CacheFake::new(),
        RefusalFake::unspanned(),
        ScanBehavior::EmitByteLength,
    );
    let req = single_rule_request(vec![("a.txt", "hello"), ("b.txt", "world!")]);
    let report = harness.use_case.query(vec![req]).remove(0_usize)?;
    Ok(OutcomeSummary {
        numbers: sorted_numbers(&report),
        load_calls: harness.loads.load(Ordering::SeqCst),
        scan_calls: harness.scans.load(Ordering::SeqCst),
    })
}

/// Warm replay on a fresh use case sharing the cache skips load and scan.
fn run_warm_replay_scenario() -> Result<OutcomeSummary, QueryError> {
    let cache = CacheFake::new();
    let req = single_rule_request(vec![("a.txt", "abc"), ("b.txt", "defgh")]);
    let first = build_use_case(
        WorkerCount::from(1_u32),
        cache.clone(),
        RefusalFake::unspanned(),
        ScanBehavior::EmitByteLength,
    );
    let _cold = first.use_case.query(vec![req.clone()]).remove(0_usize)?;

    let warm = build_use_case(
        WorkerCount::from(1_u32),
        cache,
        RefusalFake::unspanned(),
        ScanBehavior::EmitByteLength,
    );
    let report = warm.use_case.query(vec![req]).remove(0_usize)?;
    Ok(OutcomeSummary {
        numbers: sorted_numbers(&report),
        load_calls: warm.loads.load(Ordering::SeqCst),
        scan_calls: warm.scans.load(Ordering::SeqCst),
    })
}

/// Editing one file invalidates the scope key and recomputes the updated answer.
fn run_single_file_edit_scenario() -> Result<OutcomeSummary, QueryError> {
    let cache = CacheFake::new();
    let first = build_use_case(
        WorkerCount::from(1_u32),
        cache.clone(),
        RefusalFake::unspanned(),
        ScanBehavior::EmitByteLength,
    );
    let _cold = first
        .use_case
        .query(vec![single_rule_request(vec![
            ("a.txt", "abc"),
            ("b.txt", "def"),
        ])])
        .remove(0_usize)?;

    let second = build_use_case(
        WorkerCount::from(1_u32),
        cache,
        RefusalFake::unspanned(),
        ScanBehavior::EmitByteLength,
    );
    let edited = second
        .use_case
        .query(vec![single_rule_request(vec![
            ("a.txt", "abc"),
            ("b.txt", "def1234567"),
        ])])
        .remove(0_usize)?;
    Ok(OutcomeSummary {
        numbers: sorted_numbers(&edited),
        load_calls: second.loads.load(Ordering::SeqCst),
        scan_calls: second.scans.load(Ordering::SeqCst),
    })
}

/// Failed cache publication never discards computed answers.
fn run_failed_publish_scenario() -> Result<OutcomeSummary, QueryError> {
    let failing_keep = CacheFake::failing_keep(CacheError::Unwritable {
        directory: CacheDirectory::from(PathBuf::from("/readonly")),
        reason: CacheFailure::from("disk full"),
    });
    let harness = build_use_case(
        WorkerCount::from(1_u32),
        failing_keep,
        RefusalFake::unspanned(),
        ScanBehavior::EmitByteLength,
    );
    let req = single_rule_request(vec![("only.txt", "1234")]);
    let report = harness.use_case.query(vec![req]).remove(0_usize)?;
    Ok(OutcomeSummary {
        numbers: sorted_numbers(&report),
        load_calls: harness.loads.load(Ordering::SeqCst),
        scan_calls: harness.scans.load(Ordering::SeqCst),
    })
}

/// Bounded `SessionCache` caps retained entries at `SESSION_CACHE`.
fn run_bounded_cache_scenario() -> OutcomeSummary {
    let retained = crate::application::pipeline::service_test::retained_admissions();
    OutcomeSummary {
        numbers: vec![retained],
        load_calls: 0_usize,
        scan_calls: 0_usize,
    }
}

/// M18: Real multi-worker Rayon determinism across 60 files (rows, skipped, unknowns unsorted)
/// compared between 1 worker and 4 workers over 15 repeated runs.
fn run_rayon_determinism_scenario() -> Result<OutcomeSummary, QueryError> {
    let files: Vec<(String, String)> = (0_usize..60_usize)
        .map(|idx| {
            (
                format!("dir_{:02}/file_{:02}.txt", idx % 5_usize, idx),
                "x".repeat(idx.saturating_add(1_usize)),
            )
        })
        .collect();
    let run_workers = |workers: u32| -> Result<QueryReport, QueryError> {
        let rec = Recorder::default();
        let scan = RichScan::new();
        let scans = Arc::clone(&scan.scans);
        let uc = crate::factory::new(PipelineParts::<RealEnv<_, _, _, _, CorpusFake, _, _>> {
            scan,
            cross_file: fake_cross_file(
                ryo_engine::factory::new(rec.clone()).budget(),
                rec.clone(),
                ryo_symbols::factory::new(rec.clone()),
                ryo_language::testing::trees::factory::new(rec.clone()),
            ),
            language: FakeLanguage,
            load: CountingKernelLoad::new(),
            corpus: CorpusFake::from_files(Vec::new()),
            path_globs: globset_globs(rec.clone()),
            cache: CacheFake::new(),
            session_report: SessionReportFake::default(),
            refusal: RefusalFake::unspanned(),
            scheduler: rayon_scheduler(WorkersAsked::from(workers), rec.clone()),
            instruments: rec,
        })
        .bind_findings();
        let pairs: Vec<(&str, &str)> = files
            .iter()
            .map(|(path, body)| (path.as_str(), body.as_str()))
            .collect();
        let rep = uc.query(vec![single_rule_request(pairs)]).remove(0_usize)?;
        assert_eq!(scans.load(Ordering::SeqCst), 60_usize);
        Ok(rep)
    };

    let baseline = run_workers(1_u32)?;
    assert!(
        !baseline.rows.is_empty() && !baseline.skipped.is_empty() && !baseline.unknowns.is_empty()
    );
    for run_idx in 0_usize..15_usize {
        let parallel = run_workers(4_u32)?;
        assert_eq!(
            parallel.rows, baseline.rows,
            "run {run_idx}: unsorted rows diverged"
        );
        assert_eq!(
            parallel.skipped, baseline.skipped,
            "run {run_idx}: unsorted skipped diverged"
        );
        assert_eq!(
            parallel.unknowns, baseline.unknowns,
            "run {run_idx}: unsorted unknowns diverged"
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

/// Unknown named source language refuses only the bad slot in a mixed batch.
fn run_unknown_language_scenario() -> Result<OutcomeSummary, QueryError> {
    let harness = build_use_case(
        WorkerCount::from(1_u32),
        CacheFake::new(),
        RefusalFake::unspanned(),
        ScanBehavior::EmitByteLength,
    );
    let mut bad_req = single_rule_request(vec![("a.txt", "hi")]);
    bad_req.source_language = SourceLanguage::Named(LanguageName::from("unknown".to_owned()));
    let good_req = single_rule_request(vec![("b.txt", "ok")]);
    let mut results = harness.use_case.query(vec![good_req, bad_req]);
    let _good = results.remove(0_usize)?;
    let bad = results.remove(0_usize)?;
    Ok(OutcomeSummary {
        numbers: sorted_numbers(&bad),
        load_calls: 0_usize,
        scan_calls: 0_usize,
    })
}

/// Broken rule delegates to `RefusalOutboundPort` and surfaces `QueryError::Rule`.
fn run_spanned_refusal_scenario() -> Result<OutcomeSummary, QueryError> {
    let harness = build_use_case(
        WorkerCount::from(1_u32),
        CacheFake::new(),
        RefusalFake::answering(Refusal::Spanned(spanned_refusal())),
        ScanBehavior::EmitByteLength,
    );
    let mut rules = BTreeMap::new();
    let _prev = rules.insert(
        rule_id(WrittenText::from("bad_rule".to_owned())),
        named_query(broken_query()),
    );
    let req = given_request(
        rules,
        vec![CaseSource {
            path: FilePath::from("a.txt".to_owned()),
            text: SourceText::from("x"),
            executable: FileExecutable::PosixNotExecutable,
        }],
    );
    let report = harness.use_case.query(vec![req]).remove(0_usize)?;
    Ok(OutcomeSummary {
        numbers: sorted_numbers(&report),
        load_calls: 0_usize,
        scan_calls: 0_usize,
    })
}

/// Unreadable cache store degrades to a cache miss and executes cleanly instead of failing.
fn run_cache_lookup_degraded_scenario() -> Result<OutcomeSummary, QueryError> {
    let failing = CacheFake::failing_read(CacheError::Unreadable {
        directory: CacheDirectory::from(PathBuf::from("/broken")),
        reason: CacheFailure::from("cache store unreadable"),
    });
    let harness = build_use_case(
        WorkerCount::from(1_u32),
        failing,
        RefusalFake::unspanned(),
        ScanBehavior::EmitByteLength,
    );
    let req = single_rule_request(vec![("a.txt", "hi")]);
    let report = harness.use_case.query(vec![req]).remove(0_usize)?;
    Ok(OutcomeSummary {
        numbers: sorted_numbers(&report),
        load_calls: harness.loads.load(Ordering::SeqCst),
        scan_calls: harness.scans.load(Ordering::SeqCst),
    })
}

/// Unavailable scheduler fails runnable requests with `QueryError::Execution`.
fn run_scheduler_failure_scenario() -> Result<OutcomeSummary, QueryError> {
    let rec = Recorder::default();
    let uc = crate::factory::new(PipelineParts::<
        RealEnv<_, _, _, _, CorpusFake, PathGlobsFake, FailingSchedulerFake>,
    > {
        scan: RichScan::new(),
        cross_file: fake_cross_file(
            ryo_engine::factory::new(rec.clone()).budget(),
            rec.clone(),
            ryo_symbols::factory::new(rec.clone()),
            ryo_language::testing::trees::factory::new(rec.clone()),
        ),
        language: FakeLanguage,
        load: CountingKernelLoad::new(),
        corpus: CorpusFake::from_files(Vec::new()),
        path_globs: PathGlobsFake,
        cache: CacheFake::new(),
        session_report: SessionReportFake::default(),
        refusal: RefusalFake::unspanned(),
        scheduler: FailingSchedulerFake::unavailable(),
        instruments: rec,
    })
    .bind_findings();
    let report = uc
        .query(vec![single_rule_request(vec![("a.txt", "hi")])])
        .remove(0_usize)?;
    Ok(OutcomeSummary {
        numbers: sorted_numbers(&report),
        load_calls: 0_usize,
        scan_calls: 0_usize,
    })
}

/// Builds the complete lifecycle case table verified by the `pipeline@0.1.0` runners.
fn cases() -> Vec<Case<Scenario, OutcomeSummary, QueryError>> {
    vec![
        Case {
            name: CaseName("cold_run_loads_scans_and_emits_rows"),
            word: Word::Succeeds,
            input: || Scenario::ColdRunEmitsRows,
            expect: Expect::Value(OutcomeSummary {
                numbers: vec![5_i64, 6_i64],
                load_calls: 1_usize,
                scan_calls: 2_usize,
            }),
        },
        Case {
            name: CaseName("unchanged_warm_replay_skips_load_and_scan"),
            word: Word::Succeeds,
            input: || Scenario::WarmReplaySkipsLoadAndScan,
            expect: Expect::Value(OutcomeSummary {
                numbers: vec![3_i64, 5_i64],
                load_calls: 0_usize,
                scan_calls: 0_usize,
            }),
        },
        Case {
            name: CaseName("single_file_edit_invalidates_warm_cache"),
            word: Word::Succeeds,
            input: || Scenario::SingleFileEditInvalidatesCache,
            expect: Expect::Value(OutcomeSummary {
                numbers: vec![3_i64, 10_i64],
                load_calls: 1_usize,
                scan_calls: 2_usize,
            }),
        },
        Case {
            name: CaseName("failed_cache_publication_returns_computed_rows"),
            word: Word::Succeeds,
            input: || Scenario::FailedPublishReturnsComputedRows,
            expect: Expect::Value(OutcomeSummary {
                numbers: vec![4_i64],
                load_calls: 1_usize,
                scan_calls: 1_usize,
            }),
        },
        Case {
            name: CaseName("bounded_session_cache_caps_at_session_cache_constant"),
            word: Word::Succeeds,
            input: || Scenario::BoundedSessionCacheCap,
            expect: Expect::Value(OutcomeSummary {
                numbers: vec![64_i64],
                load_calls: 0_usize,
                scan_calls: 0_usize,
            }),
        },
        Case {
            name: CaseName("rayon_multi_worker_determinism_over_sixty_files_and_fifteen_runs"),
            word: Word::Succeeds,
            input: || Scenario::RayonMultiWorkerDeterminism,
            expect: Expect::Value(OutcomeSummary {
                numbers: vec![52_i64, 8_i64, 11_i64],
                load_calls: 15_usize,
                scan_calls: 60_usize,
            }),
        },
        Case {
            name: CaseName("unreadable_cache_store_degrades_to_miss_and_succeeds"),
            word: Word::Succeeds,
            input: || Scenario::CacheLookupDegradesToMiss,
            expect: Expect::Value(OutcomeSummary {
                numbers: vec![2_i64],
                load_calls: 1_usize,
                scan_calls: 1_usize,
            }),
        },
        Case {
            name: CaseName("unknown_source_language_refuses_only_that_slot"),
            word: Word::Refuses,
            input: || Scenario::UnknownSourceLanguageRefused,
            expect: Expect::Error(QueryError::SourceLanguage {
                name: LanguageName::from("unknown".to_owned()),
            }),
        },
        Case {
            name: CaseName("refused_rule_with_spanned_attribution_returns_rule_error"),
            word: Word::Refuses,
            input: || Scenario::SpannedRuleRefusal,
            expect: Expect::Error(QueryError::Rule {
                id: rule_id(WrittenText::from("bad_rule".to_owned())),
                error: spanned_refusal(),
            }),
        },
        Case {
            name: CaseName("unavailable_scheduler_fails_with_execution_error"),
            word: Word::Fails,
            input: || Scenario::SchedulerFailure,
            expect: Expect::Error(QueryError::Execution {
                reason: Message::from("cannot start workers: the fake was told to fail"),
            }),
        },
    ]
    .into_iter()
    .chain(extra_cases())
    .collect()
}

/// Builds the full-stack regression cases and `QueryError` `From<PipelineError>` cases.
fn extra_cases() -> Vec<Case<Scenario, OutcomeSummary, QueryError>> {
    let mut rows = vec![
        Case {
            name: CaseName("refused_disk_requests_do_not_read_or_scan_listed_sources"),
            word: Word::Refuses,
            input: || Scenario::RefusedDiskRequests,
            expect: Expect::Error(QueryError::SourceLanguage {
                name: LanguageName::from("unknown".to_owned()),
            }),
        },
        Case {
            name: CaseName("project_only_filesystem_file_query_returns_exact_paths"),
            word: Word::Succeeds,
            input: || Scenario::ProjectOnlyFilesystemFile,
            expect: Expect::Value(OutcomeSummary {
                numbers: vec![3_i64],
                load_calls: 0_usize,
                scan_calls: 0_usize,
            }),
        },
        Case {
            name: CaseName("mixed_claimed_and_unclaimed_repo_runs_language_filled_query"),
            word: Word::Succeeds,
            input: || Scenario::MixedClaimedAndUnclaimedLanguageFilled,
            expect: Expect::Value(OutcomeSummary {
                numbers: vec![2_i64],
                load_calls: 0_usize,
                scan_calls: 0_usize,
            }),
        },
    ];
    rows.extend(error_mapping_cases());
    rows
}

/// Builds the remaining [`QueryError`] `From<PipelineError>` conversion cases.
fn error_mapping_cases() -> Vec<Case<Scenario, OutcomeSummary, QueryError>> {
    vec![
        Case {
            name: CaseName("duplicate_host_relation_maps_from_pipeline_error"),
            word: Word::Refuses,
            input: || Scenario::MapDuplicateHostRelation,
            expect: Expect::Error(QueryError::DuplicateHostRelation {
                name: HostRelationName::from("dup".to_owned()),
            }),
        },
        Case {
            name: CaseName("host_cell_kind_maps_from_pipeline_error"),
            word: Word::Refuses,
            input: || Scenario::MapHostCellKind,
            expect: Expect::Error(QueryError::HostCellKind {
                relation: HostRelationName::from("rel".to_owned()),
                row: HostRowNumber::from(0_usize),
                column: HostColumnName::from("col".to_owned()),
                expected: HostKind::Number,
            }),
        },
        Case {
            name: CaseName("host_row_width_maps_from_pipeline_error"),
            word: Word::Refuses,
            input: || Scenario::MapHostRowWidth,
            expect: Expect::Error(QueryError::HostRowWidth {
                relation: HostRelationName::from("rel".to_owned()),
                row: HostRowNumber::from(0_usize),
                expected: Count::from(2_usize),
                given: Count::from(1_usize),
            }),
        },
        Case {
            name: CaseName("corpus_io_maps_from_pipeline_error"),
            word: Word::Fails,
            input: || Scenario::MapIo,
            expect: Expect::Error(QueryError::Io {
                what: Port::Corpus,
                reason: ReadFailure::from("denied".to_owned()),
            }),
        },
        Case {
            name: CaseName("memory_budget_exceeded_maps_from_pipeline_error"),
            word: Word::Fails,
            input: || Scenario::MapMemoryBudgetExceeded,
            expect: Expect::Error(QueryError::MemoryBudgetExceeded {
                used: MemoryBytes::from(900_u64),
                budget: MemoryBytes::from(500_u64),
                plans: vec![rule_id(WrittenText::from("r1".to_owned()))],
            }),
        },
        Case {
            name: CaseName("missing_parameter_maps_from_pipeline_error"),
            word: Word::Refuses,
            input: || Scenario::MapMissingParameter,
            expect: Expect::Error(QueryError::MissingParameter {
                id: rule_id(WrittenText::from("r1".to_owned())),
            }),
        },
    ]
    .into_iter()
    .chain(runtime_error_mapping_cases())
    .collect()
}

/// Builds the remaining runtime/path/provider [`QueryError`] `From<PipelineError>` conversion cases.
fn runtime_error_mapping_cases() -> Vec<Case<Scenario, OutcomeSummary, QueryError>> {
    vec![
        Case {
            name: CaseName("observation_bindings_maps_from_pipeline_error"),
            word: Word::Refuses,
            input: || Scenario::MapObservationBindings,
            expect: Expect::Error(QueryError::ObservationBindings {
                reason: Message::from("obs bind"),
            }),
        },
        Case {
            name: CaseName("observation_execution_maps_from_pipeline_error"),
            word: Word::Fails,
            input: || Scenario::MapObservationExecution,
            expect: Expect::Error(QueryError::ObservationExecution {
                reason: Message::from("obs exec"),
            }),
        },
        Case {
            name: CaseName("path_not_text_maps_from_pipeline_error"),
            word: Word::Refuses,
            input: || Scenario::MapPathNotText,
            expect: Expect::Error(QueryError::PathNotText {
                path: PathBuf::from("/bad"),
            }),
        },
        Case {
            name: CaseName("project_path_maps_from_pipeline_error"),
            word: Word::Refuses,
            input: || Scenario::MapProjectPath,
            expect: Expect::Error(QueryError::ProjectPath {
                path: FilePath::from("bad".to_owned()),
            }),
        },
        Case {
            name: CaseName("provider_fault_maps_from_pipeline_error"),
            word: Word::Fails,
            input: || Scenario::MapProvider,
            expect: Expect::Error(QueryError::Provider {
                provider: LanguageName::from("sample".to_owned()),
                code: ProviderFault::SpanOutsideFile,
            }),
        },
        Case {
            name: CaseName("too_large_maps_from_pipeline_error"),
            word: Word::Refuses,
            input: || Scenario::MapTooLarge,
            expect: Expect::Error(QueryError::TooLarge {
                size: FileSize::from(100_u64),
                budget: FileSize::from(50_u64),
            }),
        },
        Case {
            name: CaseName("unrunnable_rule_maps_from_pipeline_error"),
            word: Word::Refuses,
            input: || Scenario::MapUnrunnable,
            expect: Expect::Error(QueryError::Unrunnable {
                id: rule_id(WrittenText::from("r1".to_owned())),
                reason: Message::from("unrunnable"),
            }),
        },
    ]
}

#[test]
fn succeeds() {
    run(&cases(), Word::Succeeds, subject);
}

#[test]
fn refuses() {
    run(&cases(), Word::Refuses, subject);
}

#[test]
fn fails() {
    run(&cases(), Word::Fails, subject);
}

struct FullQueryEnv<
    Screening,
    Prefix,
    ScanPrefix,
    B,
    CrossTrees,
    ScanTrees,
    Tab,
    D,
    Ca,
    Co,
    L,
    P,
    R,
    Sc,
    Sr,
> {
    screen: core::marker::PhantomData<Screening>,
    dictionaries: core::marker::PhantomData<(Prefix, ScanPrefix, B, D, CrossTrees, ScanTrees, Tab)>,
    _marker: core::marker::PhantomData<(Ca, Co, L, P, R, Sc, Sr)>,
}

impl<
    Prefix: PrefixServicePort + 'static,
    Screening: ryo_engine::ScreenServicePort + 'static,
    ScanPrefix: PrefixServicePort + 'static,
    B: RuleBudgetServicePort + 'static,
    CrossTrees: FileTrees,
    ScanTrees: FileTrees,
    Tab: ryo_table::table::interface::TableServicePort,
    D: ryo_language::Dictionaries<Instruments = instrumentation::Off>,
    Ca,
    Co,
    L,
    P,
    R,
    Sc,
    Sr,
> PipelineEnv
    for FullQueryEnv<
        Screening,
        Prefix,
        ScanPrefix,
        B,
        CrossTrees,
        ScanTrees,
        Tab,
        D,
        Ca,
        Co,
        L,
        P,
        R,
        Sc,
        Sr,
    >
where
    Ca: crate::outbound::cache::interface::CacheOutboundPort,
    Co: CorpusOutboundPort,
    L: crate::outbound::load::interface::LoadOutboundPort,
    P: PathGlobsOutboundPort,
    R: crate::outbound::refusal::interface::RefusalOutboundPort,
    Sc: SchedulerOutboundPort,
    Sr: SessionReportOutboundPort,
{
    type CrossFile = ryo_engine::CrossFileService<
        crate::domain::route::concepts::engine_plan::service_test::FullCfEnv<
            Prefix,
            B,
            D,
            CrossTrees,
        >,
    >;
    type Scan = ryo_engine::ScanService<
        crate::domain::route::concepts::engine_plan::service_test::FullScanEnv<
            Screening,
            ScanPrefix,
            D,
            ScanTrees,
            Tab,
        >,
    >;
    type Language = crate::domain::route::concepts::engine_plan::service_test::ExtLanguagePort;
    type Load = L;
    type Corpus = Co;
    type PathGlobs = P;
    type Cache = Ca;
    type SessionReport = Sr;
    type Refusal = R;
    type Scheduler = Sc;
    type Instruments = instrumentation::Off;
}

fn full_disk_query_request(
    repo: &std::path::Path,
    rule_name: &str,
    query: ryo_ryoql::RyoQlQuery,
) -> CorpusQueryRequest {
    let mut rules = BTreeMap::new();
    let _prev = rules.insert(
        rule_id(WrittenText::from(rule_name.to_owned())),
        named_query(query),
    );
    CorpusQueryRequest {
        project_inputs: crate::outbound::corpus::types::ProjectAuthorityInputs {
            repository: crate::outbound::corpus::types::RepositorySource::FromCorpus,
            inventory: crate::outbound::corpus::types::ClosedInventory::FromCorpus,
        },
        given_project_inventory: ryo_language::GivenProjectInventory::default(),
        source_language: SourceLanguage::Recognized,
        root: repo.to_path_buf(),
        project_search_scope: ryo_language::ProjectSearchScope::Undeclared,
        rules,
        files: Vec::new(),
        hosted: Vec::new(),
        corpus: crate::application::pipeline::types::Corpus::Disk(
            crate::outbound::corpus::types::CorpusListing::Walked,
        ),
        beside: Vec::new(),
    }
}

fn run_refused_disk_requests_scenario() -> Result<OutcomeSummary, QueryError> {
    use crate::outbound::corpus::factory::ignore as ignore_corpus;
    use crate::outbound::corpus::types::SkippedDirectories;
    use crate::outbound::scheduler::fixtures::fake::SchedulerFake;
    use ryo_language::RootPath;

    let directory = tempfile::tempdir().expect("repository");
    let root = directory.path();
    std::fs::write(root.join("source.txt"), "unused").expect("write source");
    let kit = Recorder::default();
    let scan = RichScan::new();
    let scans = Arc::clone(&scan.scans);
    let uc = crate::factory::new(PipelineParts::<RealEnv<_, _, _, _, _, _, _>> {
        scan,
        cross_file: fake_cross_file(
            ryo_engine::factory::new(kit.clone()).budget(),
            kit.clone(),
            ryo_symbols::factory::new(kit.clone()),
            ryo_language::testing::trees::factory::new(kit.clone()),
        ),
        language: FakeLanguage,
        load: CountingKernelLoad::new(),
        corpus: ignore_corpus(
            RootPath::from(root.to_string_lossy().into_owned()),
            Vec::new(),
            SkippedDirectories::default(),
            kit.clone(),
        ),
        path_globs: globset_globs(kit.clone()),
        cache: CacheFake::new(),
        session_report: SessionReportFake::default(),
        refusal: RefusalFake::unspanned(),
        scheduler: SchedulerFake::with_workers(WorkerCount::from(1_u32)),
        instruments: kit.clone(),
    })
    .bind_findings();
    let broken = full_disk_query_request(root, "broken", broken_query());
    let mut unknown = full_disk_query_request(root, "unknown", line_count_query());
    unknown.source_language = SourceLanguage::Named(LanguageName::from("unknown".to_owned()));
    let answers = uc.query(vec![broken, unknown]);
    assert!(
        matches!(
            answers.as_slice(),
            [
                Err(QueryError::Unrunnable { .. }),
                Err(QueryError::SourceLanguage { .. })
            ]
        ),
        "{answers:?}"
    );
    assert_eq!(scans.load(Ordering::SeqCst), 0_usize);
    let snapshot = kit.snapshot().expect("balanced point scopes");
    for name in ["corpus.inventory", "corpus.read", "query.query.read"] {
        let calls = snapshot
            .threads
            .values()
            .filter_map(|thread| thread.points.get(name))
            .map(|point| point.calls)
            .sum::<u64>();
        assert_eq!(
            calls,
            if name == "corpus.inventory" {
                2_u64
            } else {
                0_u64
            },
            "{name}"
        );
    }
    Err(answers
        .into_iter()
        .last()
        .expect("second refusal")
        .expect_err("unknown language"))
}

fn run_project_only_filesystem_file_scenario() -> Result<OutcomeSummary, QueryError> {
    use crate::domain::route::concepts::engine_plan::service_test as full_stack;
    use crate::outbound::corpus::factory::ignore as ignore_corpus;
    use crate::outbound::corpus::types::SkippedDirectories;
    use crate::outbound::load::factory::programs as programs_load;
    use ryo_language::RootPath;
    use ryo_ryoql::{QueryView, RyoQlQuery};
    use tempfile::TempDir;

    let repo_dir = TempDir::new().expect("repo dir");
    std::fs::create_dir_all(repo_dir.path().join("src")).expect("create src");
    std::fs::write(repo_dir.path().join("README.md"), "# readme\n").expect("write README.md");
    std::fs::write(repo_dir.path().join("src/lib.ext"), "fn_alpha\n").expect("write lib.ext");
    std::fs::write(repo_dir.path().join("src/util.ext"), "fn_beta\n").expect("write util.ext");

    let query = RyoQlQuery::try_from(QueryView::from(
        "let files = select path from \"filesystem.file\";\nemit files subject path key(path);",
    ))
    .expect("project-only query parses");

    let uc = crate::factory::new(PipelineParts::<
        FullQueryEnv<_, _, _, _, _, _, _, _, _, _, _, _, _, _, _>,
    > {
        scan: full_stack::build_scan_service(ryo_symbols::factory::new(instrumentation::Off)),
        cross_file: full_stack::build_cross_file_service(ryo_symbols::factory::new(
            instrumentation::Off,
        )),
        language: full_stack::ExtLanguagePort::new(),
        load: programs_load(full_stack::FullProgramsLoad, instrumentation::Off),
        corpus: ignore_corpus(
            RootPath::from(repo_dir.path().to_string_lossy().into_owned()),
            Vec::new(),
            SkippedDirectories::default(),
            instrumentation::Off,
        ),
        path_globs: globset_globs(instrumentation::Off),
        cache: CacheFake::new(),
        session_report: SessionReportFake::default(),
        refusal: RefusalFake::unspanned(),
        scheduler: rayon_scheduler(WorkersAsked::from(2_u32), instrumentation::Off),
        instruments: instrumentation::Off,
    })
    .bind_findings();
    let report = uc
        .query(vec![full_disk_query_request(
            repo_dir.path(),
            "all_files",
            query,
        )])
        .remove(0_usize)?;
    assert!(report.unknowns.is_empty(), "0 unknowns expected");
    assert!(report.skipped.is_empty(), "0 skipped expected");
    let mut paths: Vec<String> = report
        .rows
        .iter()
        .map(|row| {
            let Slot::Value(Cell::File(path)) = &row.subject else {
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
    use crate::domain::route::concepts::engine_plan::service_test as full_stack;
    use crate::outbound::corpus::factory::ignore as ignore_corpus;
    use crate::outbound::corpus::types::SkippedDirectories;
    use crate::outbound::load::factory::programs as programs_load;
    use ryo_language::RootPath;
    use ryo_ryoql::{QueryView, RyoQlQuery};
    use tempfile::TempDir;

    let repo_dir = TempDir::new().expect("repo dir");
    std::fs::create_dir_all(repo_dir.path().join("src")).expect("create src");
    std::fs::write(repo_dir.path().join("README.md"), "# docs\nnot ext\n").expect("write README");
    std::fs::write(repo_dir.path().join("src/lib.ext"), "fn_alpha fn_beta\n").expect("write lib");

    let query = RyoQlQuery::try_from(QueryView::from(
        "let funcs = select * from \"function\";\nemit funcs subject file key(span);",
    ))
    .expect("function query parses");

    let uc = crate::factory::new(PipelineParts::<
        FullQueryEnv<_, _, _, _, _, _, _, _, _, _, _, _, _, _, _>,
    > {
        scan: full_stack::build_scan_service(ryo_symbols::factory::new(instrumentation::Off)),
        cross_file: full_stack::build_cross_file_service(ryo_symbols::factory::new(
            instrumentation::Off,
        )),
        language: full_stack::ExtLanguagePort::new(),
        load: programs_load(full_stack::FullProgramsLoad, instrumentation::Off),
        corpus: ignore_corpus(
            RootPath::from(repo_dir.path().to_string_lossy().into_owned()),
            Vec::new(),
            SkippedDirectories::default(),
            instrumentation::Off,
        ),
        path_globs: globset_globs(instrumentation::Off),
        cache: CacheFake::new(),
        session_report: SessionReportFake::default(),
        refusal: RefusalFake::unspanned(),
        scheduler: rayon_scheduler(WorkersAsked::from(2_u32), instrumentation::Off),
        instruments: instrumentation::Off,
    })
    .bind_findings();
    let report = uc
        .query(vec![full_disk_query_request(
            repo_dir.path(),
            "all_functions",
            query,
        )])
        .remove(0_usize)?;
    assert!(report.unknowns.is_empty(), "0 unknowns expected");
    assert!(report.skipped.is_empty(), "0 skipped expected");
    assert_eq!(report.rows.len(), 2_usize);
    let mut names: Vec<String> = report
        .rows
        .iter()
        .map(|row| {
            let Slot::Value(Cell::File(path)) = &row.subject else {
                panic!("expected File subject cell, got {:?}", row.subject);
            };
            assert_eq!(path.as_ref(), "src/lib.ext");
            row.columns
                .iter()
                .find(|col| col.name.as_ref() == "name")
                .map(|col| {
                    let Slot::Value(Cell::Symbol(sym)) = &col.value else {
                        panic!("expected Symbol name column, got {:?}", col.value);
                    };
                    sym.as_ref().to_owned()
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

/// Exercise the use-case factory with a different pipeline and the caller's recorder.
fn run_injected_refusal() -> Result<OutcomeSummary, QueryError> {
    let calls = AtomicUsize::new(0);
    let recorder = Recorder::default();
    let operation =
        crate::factory::new((super::fixtures::RefusingPipeline(&calls), recorder.clone())).query();
    let mut first = single_rule_request(vec![("a.txt", "hi")]);
    first.root = PathBuf::from("/bad");
    let mut second = single_rule_request(vec![("b.txt", "there")]);
    second.root = PathBuf::from("/second");
    let mut answers = operation.query(vec![first, second]);
    assert_eq!(answers.len(), 2);
    assert_eq!(
        answers.pop(),
        Some(Err(QueryError::PathNotText {
            path: PathBuf::from("/second")
        }))
    );
    assert_eq!(calls.load(Ordering::SeqCst), 1);
    let snapshot = recorder.snapshot().expect("balanced query call");
    let point = &snapshot.threads[&std::thread::current().id()].points["query.call"];
    assert_eq!(point.calls, 1);
    assert_eq!(point.outcomes["completed"], 1);
    let report = answers.remove(0)?;
    Ok(OutcomeSummary {
        numbers: sorted_numbers(&report),
        load_calls: 0,
        scan_calls: 0,
    })
}
