//! Pipeline lifecycle, multi-worker determinism, cache invalidation matrix, and behavioral proofs
//! for [`super::use_case::QueryUseCaseImpl`].

use super::errors::QueryError;
use super::fixtures::{
    CountingKernelLoad, FakeCrossFile, FakeLanguage, FakeScratch, ScanBehavior, broken_query,
    build_use_case, given_request, line_count_query, named_query, rule_id,
};
use super::interface::QueryUseCase as _;
use super::use_case::{QueryEnv, QueryPorts, QueryUseCaseImpl};
use crate::application::pipeline::constants::SESSION_CACHE;
use crate::application::pipeline::errors::PipelineError;
use crate::application::pipeline::service::{session_cache_len, session_cache_put};
use crate::application::pipeline::types::{
    CaseSource, CorpusQueryRequest, Port, QueryReport, SessionCache,
};
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::admit::types::{HostRowNumber, SourceLanguage};
use crate::domain::answer_codec::types::DigestKey;
use crate::domain::decode::types::{Cell, Slot};
use crate::domain::route::service_test::fake_store::{
    Store as FakeStore, TestTable as FakeAnswers,
};
use crate::domain::route::types::{RequestHosts, SourceText};
use crate::outbound::cache::errors::CacheError;
use crate::outbound::cache::fixtures::fake::CacheFake;
use crate::outbound::cache::types::{CacheDirectory, CacheFailure};
use crate::outbound::corpus::fixtures::fake::CorpusFake;
use crate::outbound::corpus::interface::CorpusPort;
use crate::outbound::corpus::types::{FileExecutable, FileSize, ReadFailure};
use crate::outbound::memory::types::MemoryBytes;
use crate::outbound::path_globs::factory::globset as globset_globs;
use crate::outbound::path_globs::fixtures::fake::PathGlobsFake;
use crate::outbound::path_globs::interface::PathGlobsPort;
use crate::outbound::query_headings::types::Message;
use crate::outbound::refusal::fixtures::fake::RefusalFake;
use crate::outbound::refusal::types::Refusal;
use crate::outbound::scheduler::factory::rayon as rayon_scheduler;
use crate::outbound::scheduler::fixtures::fake::FailingSchedulerFake;
use crate::outbound::scheduler::interface::SchedulerPort;
use crate::outbound::scheduler::types::{WorkerCount, WorkersAsked};
use crate::outbound::session_report::fixtures::fake::SessionReportFake;
use crate::outbound::session_report::interface::SessionReportPort;
use instrumentation::recording::Recorder;
use ryo_engine::{
    AnswerWords, CrossFileSink, FileAnswers, FileRead, JobRules, PartialCause, PartialRead,
    PartialRelation, ProjectPopulation, ProviderFault, RuleAnswer, RuleOutcome, Scan, ScanCounters,
    ScanFile, ScanInputs, ScanResult, ScanWorkers,
};
use ryo_language::{FilePath, FileProject, SymbolTableService};
use ryo_plan::WrittenText;
use ryo_programs::programs;
use ryo_relations::{HostColumnName, HostKind, HostRelationName, LanguageName, Missing, Relation};
use ryo_ryoql::{Attribution, ByteOffset, QuerySpan, RefusalMessage, RefusedKind, RefusedQuery};
use ryo_symbols::{FrozenDictionary, TextId};
use ryo_table::{CellKind, CellWord, Count, WorkerShare};
use ryo_tree::LocateService;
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
    SchedulerFailure,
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
struct RichScan {
    scans: Arc<AtomicUsize>,
}

impl RichScan {
    fn new() -> Self {
        Self {
            scans: Arc::new(AtomicUsize::new(0_usize)),
        }
    }
}

impl ScanWorkers for RichScan {
    type Locate = LocateService<Recorder>;
    type Store = FakeStore;
    type Host = RequestHosts;
    type Project = ProjectPopulation<FakeAnswers, Recorder, SymbolTableService>;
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

impl Scan for RichScan {
    fn scan<'s, X, O>(
        &'s self,
        file: ScanFile<'_, Self::Project, O>,
        _scratch: &mut Self::Scratch<'s>,
        findings: &mut FileAnswers<Self::Store>,
        _cross_file: &mut X,
    ) -> ScanResult
    where
        X: CrossFileSink<Self::Store>,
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
                    rows: FakeAnswers {
                        kinds: vec![CellKind::Number],
                        rows: vec![(vec![CellWord::from(len)], 1_u32, 1_u32)],
                    },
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

    fn visit_file<O, R>(
        &self,
        _file: ryo_engine::WorkerFile<
            '_,
            '_,
            Self::Store,
            Self::Locate,
            Self::Host,
            Self::Project,
            O,
        >,
        _reader: &mut R,
    ) -> ScanResult
    where
        O: FileProject,
        R: ryo_language::TypedReader,
    {
        ScanResult {
            counters: ScanCounters::default(),
            status: Ok(()),
        }
    }
}

/// Generic `QueryEnv` wiring `RichScan` with real adapters or test doubles.
struct RealEnv<C, G, S, R = SessionReportFake>(core::marker::PhantomData<(C, G, S, R)>);

impl<C, G, S, R> QueryEnv for RealEnv<C, G, S, R>
where
    C: CorpusPort + 'static,
    G: PathGlobsPort + 'static,
    S: SchedulerPort + 'static,
    R: SessionReportPort + 'static,
{
    type CrossFile = FakeCrossFile;
    type Scan = RichScan;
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
        Scenario::SpannedRuleRefusal => run_spanned_refusal_scenario(),
        Scenario::SchedulerFailure => run_scheduler_failure_scenario(),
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
        Scenario::MapPathNotText => Err(QueryError::from(PipelineError::PathNotText {
            path: PathBuf::from("/bad"),
        })),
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
    let cache = SessionCache::default();
    let dummy = programs(
        FrozenDictionary::default(),
        TextId::from(0_u32),
        Vec::new(),
        Vec::new(),
    );
    for idx in 0_usize..SESSION_CACHE.saturating_add(4_usize) {
        let mut key = [0_u8; 16];
        let raw = u64::try_from(idx).unwrap_or(u64::MAX).to_le_bytes();
        if let Some(prefix) = key.get_mut(..8_usize) {
            prefix.copy_from_slice(&raw);
        }
        session_cache_put(&cache, DigestKey(key), dummy.clone());
    }
    let retained = i64::try_from(usize::from(session_cache_len(&cache))).unwrap_or(i64::MAX);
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
        let uc = QueryUseCaseImpl::<RealEnv<CorpusFake, _, _>>::new(
            QueryPorts {
                scan,
                cross_file: FakeCrossFile::default(),
                language: FakeLanguage,
                load: CountingKernelLoad::new(),
                corpus: CorpusFake::from_files(Vec::new()),
                path_globs: globset_globs(rec.clone()),
                cache: CacheFake::new(),
                session_report: SessionReportFake::default(),
                refusal: RefusalFake::unspanned(),
                scheduler: rayon_scheduler(WorkersAsked::from(workers), rec.clone()),
            },
            rec,
        );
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

/// Broken rule delegates to `RefusalPort` and surfaces `QueryError::Rule`.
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
    let uc = QueryUseCaseImpl::<RealEnv<CorpusFake, PathGlobsFake, FailingSchedulerFake>>::new(
        QueryPorts {
            scan: RichScan::new(),
            cross_file: FakeCrossFile::default(),
            language: FakeLanguage,
            load: CountingKernelLoad::new(),
            corpus: CorpusFake::from_files(Vec::new()),
            path_globs: PathGlobsFake,
            cache: CacheFake::new(),
            session_report: SessionReportFake::default(),
            refusal: RefusalFake::unspanned(),
            scheduler: FailingSchedulerFake::unavailable(),
        },
        Recorder::default(),
    );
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
    .chain(error_mapping_cases())
    .collect()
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
