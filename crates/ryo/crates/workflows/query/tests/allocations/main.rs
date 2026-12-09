//! DHAT heap-allocation scaling (N vs 4N), zero retained heap leak, and bounded `SessionCache`
//! retention proofs for `ryo_query`.

#![expect(
    clippy::expect_used,
    reason = "integration allocation test fails fast when query setup or execution fails"
)]

use instrumentation::{Instruments, MeasurementCount, OutcomeName, PointName};
use ryo_engine::{
    AnswerWords, ClosedPopulations, CrossFile, CrossFileAnswers, CrossFileEnv, CrossFileError,
    CrossFileParts, CrossFileRun, CrossFileService, CrossFileSink, FileAnswers, FileRead, Handover,
    Handovers, JobRules, MissingContribution, OpenCounters, ProjectInputs, ProjectPopulation,
    RuleAnswer, RuleOutcome, Scan, ScanCounters, ScanFile, ScanInputs, ScanResult, ScanWorkers,
    SerialSpread, UnboundedBudget, WorkerFile, WorkerState,
};
use ryo_language::{
    FilePath, FileProject, GivenProjectInventory, LanguageConnection, LanguageError, LanguagePort,
    LinkedNames, ManifestReading, ProjectAnswer, ProjectEntries, ProjectSearchScope, ProjectToRead,
    RootPath, SymbolTableService, ToolMessage, UnknownReasons,
};
use ryo_operators::{
    CompareService, KernelsService, OperatorCall, OperatorCatalogService, Prepare as _,
    PrepareService, RelationInput, RuleOrdinal, RunService, StepNumber, StepScope, StopsService,
};
use ryo_plan::lower::service::{LowerEnv, LowerParts};
use ryo_plan::partition::service::PartitionService;
use ryo_plan::passes::service::PassesService;
use ryo_plan::{
    BindingNumber, BindingSlice, EmitSubject, Lower as _, LowerService, Plan, PlanEmit,
    PlanRelation, PlannedRule, RelationSource, RuleCut, RuleEmit, RuleId, RuleSlice, WorkerRule,
    WrittenText,
};
use ryo_programs::{
    Admission, AdmittedRule, HostFiles, HostSlicing, InventoryNeed, LayoutUse, Load, LoadEntry,
    LoadRequest, LoadedRules, RuleCoverage, programs,
};
use ryo_query::inbound::use_cases::query::interface::QueryUseCase;
use ryo_query::inbound::use_cases::query::use_case::{QueryEnv, QueryPorts, QueryUseCaseImpl};
use ryo_query::outbound::cache::factory::discard as discard_cache;
use ryo_query::outbound::corpus::factory::memory as memory_corpus;
use ryo_query::outbound::corpus::types::{
    ClosedInventory, ProjectAuthorityInputs, RepositorySource,
};
use ryo_query::outbound::load::factory::programs as programs_load;
use ryo_query::outbound::path_globs::factory::globset as globset_globs;
use ryo_query::outbound::refusal::factory::unspanned as unspanned_refusal;
use ryo_query::outbound::scheduler::factory::sequential as sequential_scheduler;
use ryo_query::outbound::session_report::factory::off as off_session_report;
use ryo_query::{
    CaseSource, Corpus, ExecutablePermission, NamedQuery, QueryApplicability, QueryRequest,
    RequestHosts, SourceLanguage, SourceText,
};
use ryo_relations::{
    CatalogService, DescriptionService, KindVocabularies, Relation, RelationName, RowWriter,
    TermsService,
};
use ryo_ryoql::{QueryView, RyoQlQuery};
use ryo_symbols::{FrozenDictionary, Intern as _, TextBytes, TextId};
use ryo_table::{
    CellKind, CellWord, ColumnName, ColumnNumber, Count, Shape, ShapeColumn, WorkerShare,
};
use ryo_tree::LocateService;
use std::collections::BTreeMap;
use std::path::PathBuf;

#[global_allocator]
static ALLOCATOR: dhat::Alloc = dhat::Alloc;

/// Zero-cost measurement kit for DHAT allocation proofs.
#[derive(Clone, Copy, Default)]
struct AllocOff;

impl Instruments for AllocOff {
    type Start = ();
    fn enter(&self, _point: PointName) -> Self::Start {}
    fn leave(&self, _start: Self::Start, _counts: &[MeasurementCount]) {}
    fn outcome(&self, _point: PointName, _outcome: OutcomeName) {}
}

#[path = "../support/tables/fake.rs"]
mod fake_store;

use fake_store::{Store as AllocStore, TestTable as AllocAnswers};

/// Worker scratch handle.
struct AllocScratch;

impl WorkerState for AllocScratch {
    fn open_counters(&self) -> OpenCounters {
        OpenCounters::default()
    }
    fn close(self) {}
}

/// Deterministic `Scan` emitting one numeric row per scanned file.
#[derive(Clone, Copy, Default)]
struct AllocScan;

impl ScanWorkers for AllocScan {
    type Locate = LocateService<AllocOff>;
    type Store = AllocStore;
    type Host = RequestHosts;
    type Project = ProjectPopulation<AllocAnswers, AllocOff, SymbolTableService>;
    type Shared<'p>
        = ()
    where
        Self::Host: 'p;
    type Scratch<'s>
        = AllocScratch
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
        AllocScratch
    }
}

impl Scan for AllocScan {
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
        let len = match file.read {
            FileRead::Available { bytes, .. } => {
                let raw: &[u8] = bytes.into();
                u64::try_from(raw.len()).unwrap_or(u64::MAX)
            }
            FileRead::Missing(_) | FileRead::Unreadable(_) => 0_u64,
        };
        for enabled in file.rules.rules {
            findings.rules.push(RuleOutcome {
                binding: enabled.binding,
                answer: RuleAnswer::Rows {
                    rows: AllocAnswers {
                        kinds: vec![CellKind::Number],
                        rows: vec![(vec![CellWord::from(len)], 1_u32, 1_u32)],
                    },
                    words: AnswerWords::new(),
                    partial: Vec::new(),
                },
            });
        }
        ScanResult {
            counters: ScanCounters::default(),
            status: Ok(()),
        }
    }

    fn visit_file<O, R>(
        &self,
        _file: WorkerFile<'_, '_, Self::Store, Self::Locate, Self::Host, Self::Project, O>,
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

/// Minimal missing contribution.
#[derive(Clone, Copy, Default)]
struct AllocMissing;

impl MissingContribution for AllocMissing {
    fn missing_contribution(&self, _root: &RootPath, _path: &FilePath) -> ToolMessage {
        ToolMessage::from("missing".to_owned())
    }
}

/// Empty `LanguagePort`.
#[derive(Clone, Copy, Default)]
struct AllocLanguage;

impl LanguagePort for AllocLanguage {
    fn connections(&self) -> &[LanguageConnection] {
        &[]
    }
    fn kind_vocabularies(&self) -> KindVocabularies {
        KindVocabularies(Vec::new())
    }
    fn linked(&self) -> LinkedNames {
        LinkedNames::default()
    }
    fn project(
        &self,
        _project: &ProjectToRead<'_>,
        _symbols: &mut ryo_language::Symbols,
        _rows: &mut dyn RowWriter,
    ) -> Result<ProjectAnswer, LanguageError> {
        Ok(ProjectAnswer::default())
    }
    fn project_entries(&self, _project: &ProjectToRead<'_>) -> ProjectEntries {
        ProjectEntries::default()
    }
    fn reads_manifest(&self, _path: &FilePath) -> ManifestReading {
        ManifestReading::NotRead
    }
    fn unknown_reasons(&self) -> UnknownReasons {
        UnknownReasons::default()
    }
}

/// Minimal `CrossFile`.
#[derive(Clone, Copy, Default)]
struct AllocCrossFile;

impl CrossFile for AllocCrossFile {
    type Store = AllocStore;
    type Host = RequestHosts;
    type Instruments = AllocOff;
    type Symbols = SymbolTableService;

    fn project_population<O>(
        &self,
        _programs: &ryo_programs::Programs,
        _selected: &[RuleOrdinal],
        inputs: ProjectInputs<'_, O>,
    ) -> ProjectPopulation<AllocAnswers, AllocOff, SymbolTableService>
    where
        O: FileProject,
    {
        struct CfEnv;
        impl CrossFileEnv for CfEnv {
            type Language = AllocLanguage;
            type Stores = AllocStore;
            type Host = RequestHosts;
            type Catalog = CatalogService;
            type Description = DescriptionService;
            type Operators = OperatorCatalogService<AllocOff>;
            type Symbols = SymbolTableService;
            type Run = RunService<
                KernelsService<CompareService<AllocOff>, AllocOff>,
                StopsService<AllocOff>,
                AllocOff,
            >;
            type Locate = LocateService<AllocOff>;
            type Spread = SerialSpread<AllocOff>;
            type Budget = UnboundedBudget<AllocOff>;
            type Missing = AllocMissing;
            type Instruments = AllocOff;
        }
        let service = CrossFileService::new(CrossFileParts::<CfEnv> {
            language: AllocLanguage,
            stores: AllocStore,
            catalog: CatalogService,
            description: DescriptionService,
            operators: OperatorCatalogService::new(AllocOff),
            symbols: SymbolTableService,
            run: RunService::new(
                KernelsService::new(CompareService::new(AllocOff), AllocOff),
                StopsService::new(AllocOff),
                AllocOff,
            ),
            locate: LocateService::new(AllocOff),
            spread: SerialSpread::new(AllocOff),
            budget: UnboundedBudget::new(AllocOff),
            missing: AllocMissing,
            instruments: AllocOff,
        });
        let empty = programs(
            FrozenDictionary::default(),
            TextId::from(0_u32),
            Vec::new(),
            Vec::new(),
        );
        service.project_population(&empty, &[], inputs)
    }

    fn receive(&self, _handover: &mut Handover<Self::Store>) {}

    fn cross_file<O>(
        &self,
        _run: CrossFileRun<'_, Self::Host, O>,
        _handed: Handovers<Self::Store>,
        _retained: &mut ClosedPopulations<AllocAnswers>,
    ) -> Result<CrossFileAnswers<Self::Store>, CrossFileError>
    where
        O: FileProject,
    {
        Ok(CrossFileAnswers {
            rules: Vec::new(),
            unread: Box::new([]),
            dependencies: Vec::new(),
        })
    }
}

/// Lowering environment for allocation tests.
struct AllocLowerEnv;

impl LowerEnv for AllocLowerEnv {
    type Compare = CompareService<AllocOff>;
    type Catalog = CatalogService;
    type Description = DescriptionService;
    type Terms = TermsService;
    type Operators = OperatorCatalogService<AllocOff>;
    type Passes = PassesService<AllocOff>;
    type Partition = PartitionService<AllocOff>;
    type Instruments = AllocOff;
}

/// `ryo_programs::Load` implementation for allocation tests.
#[derive(Clone, Copy, Default)]
struct AllocProgramsLoad;

impl Load for AllocProgramsLoad {
    fn load(&self, request: LoadRequest<'_>) -> LoadedRules {
        let lower = LowerService::<AllocLowerEnv>::new(LowerParts {
            compare: CompareService::new(AllocOff),
            catalog: CatalogService,
            description: DescriptionService,
            terms: TermsService,
            operators: OperatorCatalogService::new(AllocOff),
            passes: PassesService::new(AllocOff),
            partition: PartitionService::new(AllocOff),
            instruments: AllocOff,
        });
        let prepare = PrepareService::new(
            KernelsService::new(CompareService::new(AllocOff), AllocOff),
            AllocOff,
        );
        let mut dictionary = ryo_symbols::intern::service::layer(&FrozenDictionary::default());
        let _empty = dictionary.intern(TextBytes::from(&[][..]));
        let absent = dictionary.reserve(TextBytes::from(&[][..]));
        let mut planned_rules = Vec::new();
        for pack in request.packs {
            for rule in pack.rules {
                planned_rules.push(PlannedRule {
                    rule: rule.ordinal,
                    steps: vec![OperatorCall::Base(RelationInput::from(0_u32))],
                    emit: RuleEmit::Written(PlanEmit {
                        step: StepNumber::from(0_usize),
                        subject: EmitSubject::from("lines".to_owned()),
                        key: vec![ColumnName::from("lines".to_owned())],
                        subject_column: ColumnNumber::from(0_u32),
                    }),
                    cut: RuleCut::FileLocal,
                    slice: RuleSlice::Unsliced,
                    scopes: vec![StepScope::PerFile],
                });
            }
        }
        let plan = Plan {
            indices: planned_rules
                .iter()
                .enumerate()
                .map(|(ix, planned)| (planned.rule, Count::from(ix)))
                .collect(),
            relations: vec![PlanRelation {
                name: RelationName::from("filesystem.line-count".to_owned()),
                source: RelationSource::Catalog(Relation::FilesystemLineCount),
                shape: Shape::from(vec![ShapeColumn {
                    name: ColumnName::from("lines".to_owned()),
                    kind: CellKind::Number,
                }]),
            }],
            rules: planned_rules,
            unplanned: Vec::new(),
        };
        let mut entries = Vec::with_capacity(plan.rules.len());
        for planned in &plan.rules {
            let worker = [WorkerRule {
                rule: planned.rule,
                given: Vec::new(),
                binding: BindingNumber(Count::from(0_usize)),
                slice: BindingSlice::Ordinary,
            }];
            let prepared = lower.logical(&plan, &worker, |logical, _| {
                prepare
                    .prepare(logical, &[], &mut dictionary)
                    .expect("alloc program prepares")
            });
            entries.push(LoadEntry {
                rule: planned.rule,
                result: Ok(AdmittedRule {
                    plan: prepared,
                    bases: Box::new([]),
                    hosted: Box::new([]),
                    admission: Admission {
                        file_cells: HostFiles::Unkeyed,
                        sliced_host: HostSlicing::Unsliced,
                        file_inventory: InventoryNeed::Unneeded,
                        layout: LayoutUse::Unproved,
                    },
                    coverage: vec![(
                        BindingSlice::Ordinary,
                        RuleCoverage {
                            emit: StepScope::PerFile,
                            frontiers: Box::new([]),
                            reads: Box::new([]),
                            negative_file: Box::new([]),
                            negative_project: Box::new([]),
                        },
                    )],
                }),
            });
        }
        let frozen = ryo_symbols::intern::service::freeze(dictionary);
        LoadedRules {
            programs: programs(frozen, absent, vec![plan], entries),
            refused: Vec::new(),
        }
    }
}

/// Generic `QueryEnv` for DHAT allocation tests.
struct AllocQueryEnv<Ca, Co, L, P, R, Sc, Sr> {
    /// Phantom marker.
    _marker: core::marker::PhantomData<(Ca, Co, L, P, R, Sc, Sr)>,
}

impl<Ca, Co, L, P, R, Sc, Sr> QueryEnv for AllocQueryEnv<Ca, Co, L, P, R, Sc, Sr>
where
    Ca: ryo_query::CachePort,
    Co: ryo_query::CorpusPort,
    L: ryo_query::LoadPort,
    P: ryo_query::PathGlobsPort,
    R: ryo_query::RefusalPort,
    Sc: ryo_query::SchedulerPort,
    Sr: ryo_query::SessionReportPort,
{
    type CrossFile = AllocCrossFile;
    type Scan = AllocScan;
    type Language = AllocLanguage;
    type Load = L;
    type Corpus = Co;
    type PathGlobs = P;
    type Cache = Ca;
    type SessionReport = Sr;
    type Refusal = R;
    type Scheduler = Sc;
    type Instruments = AllocOff;
}

/// Heap delta observed across a batch while `batch` stays alive across `before` and `after`.
struct BatchDelta {
    /// Total bytes allocated during the measured window.
    bytes: u64,
    /// Total heap blocks allocated during the measured window.
    blocks: u64,
    /// Retained live bytes before the measured window.
    before_bytes: usize,
    /// Retained live bytes after the measured window.
    after_bytes: usize,
    /// Retained live blocks before the measured window.
    before_blocks: usize,
    /// Retained live blocks after the measured window.
    after_blocks: usize,
}

/// Builds a batch of `count` distinct query requests sharing rule `rule_name` over `files_each`
/// distinct in-memory files per request.
fn build_batch(rule_name: &str, count: usize, files_each: usize) -> Vec<QueryRequest> {
    let query = RyoQlQuery::try_from(QueryView::from(
        "let rows = select lines from \"filesystem.line-count\";\nemit rows subject lines key(lines);",
    ))
    .expect("query parses");
    let id = RuleId::try_from(WrittenText::from(rule_name.to_owned())).expect("rule id");
    (0_usize..count)
        .map(|req_idx| {
            let mut rules = BTreeMap::new();
            let _prev = rules.insert(
                id.clone(),
                NamedQuery {
                    observations: Vec::new(),
                    query: query.clone(),
                    applicability: QueryApplicability::Always,
                    parameters: BTreeMap::new(),
                    include: Vec::new(),
                    exclude: Vec::new(),
                },
            );
            let sources = (0_usize..files_each)
                .map(|file_idx| CaseSource {
                    path: FilePath::from(format!("dir_{req_idx:03}/file_{file_idx:02}.txt")),
                    text: SourceText::from(format!("payload-{req_idx:03}-{file_idx:02}-content")),
                    executable: ExecutablePermission::PosixNotExecutable,
                })
                .collect();
            QueryRequest {
                project_inputs: ProjectAuthorityInputs {
                    repository: RepositorySource::FromCorpus,
                    inventory: ClosedInventory::FromCorpus,
                },
                given_project_inventory: GivenProjectInventory::default(),
                source_language: SourceLanguage::Recognized,
                root: PathBuf::from("/repo"),
                project_search_scope: ProjectSearchScope::Undeclared,
                rules,
                files: Vec::new(),
                hosted: Vec::new(),
                corpus: Corpus::Given(sources),
                beside: Vec::new(),
            }
        })
        .collect()
}

/// Measures heap allocation and exact live retention while `batch` stays alive across the window.
fn measure_batch(use_case: &impl QueryUseCase, batch: &[QueryRequest]) -> BatchDelta {
    let before = dhat::HeapStats::get();
    for request in batch {
        let mut results = use_case.query(vec![request.clone()]);
        let report = results
            .pop()
            .expect("one result per request")
            .expect("allocation query succeeds");
        assert!(
            !report.rows.is_empty(),
            "query must emit at least one row per file"
        );
        drop(report);
        drop(results);
    }
    let after = dhat::HeapStats::get();
    BatchDelta {
        bytes: after.total_bytes.saturating_sub(before.total_bytes),
        blocks: after.total_blocks.saturating_sub(before.total_blocks),
        before_bytes: before.curr_bytes,
        after_bytes: after.curr_bytes,
        before_blocks: before.curr_blocks,
        after_blocks: after.curr_blocks,
    }
}

#[test]
fn query_allocations_scale_linearly_n_vs_4n_and_session_cache_stays_bounded() {
    let _profiler = dhat::Profiler::builder().testing().build();

    let use_case = QueryUseCaseImpl::<AllocQueryEnv<_, _, _, _, _, _, _>>::new(
        QueryPorts {
            scan: AllocScan,
            cross_file: AllocCrossFile,
            language: AllocLanguage,
            load: programs_load(AllocProgramsLoad, AllocOff),
            corpus: memory_corpus(Vec::new(), GivenProjectInventory::default(), AllocOff),
            path_globs: globset_globs(AllocOff),
            cache: discard_cache(AllocOff),
            session_report: off_session_report(AllocOff),
            refusal: unspanned_refusal(AllocOff),
            scheduler: sequential_scheduler(AllocOff),
        },
        AllocOff,
    );

    // Warm up the rule in SessionCache and any one-time allocator setup before measuring.
    let warmup = build_batch("scale_rule", 1_usize, 4_usize);
    let _warmup_delta = measure_batch(&use_case, &warmup);
    drop(warmup);

    // Construct both N and 4N input batches before any measured window and keep them alive until after.
    let small_batch = build_batch("scale_rule", 8_usize, 4_usize);
    let quad_batch = build_batch("scale_rule", 32_usize, 4_usize);

    let small = measure_batch(&use_case, &small_batch);
    let quad = measure_batch(&use_case, &quad_batch);

    drop(small_batch);
    drop(quad_batch);

    assert!(
        small.bytes > 0_u64,
        "expected measurable allocations for N requests"
    );
    assert!(
        small.blocks > 0_u64,
        "expected measurable allocation blocks for N requests"
    );
    assert_eq!(
        small.after_bytes, small.before_bytes,
        "warmed query must retain zero live heap bytes across N requests"
    );
    assert_eq!(
        small.after_blocks, small.before_blocks,
        "warmed query must retain zero live heap blocks across N requests"
    );
    assert_eq!(
        quad.after_bytes, quad.before_bytes,
        "warmed query must retain zero live heap bytes across 4N requests"
    );
    assert_eq!(
        quad.after_blocks, quad.before_blocks,
        "warmed query must retain zero live heap blocks across 4N requests"
    );

    // 4N distinct workload must scale linearly within [3.0x, 4.5x] of N for both bytes and blocks.
    assert!(
        quad.bytes >= small.bytes * 3_u64,
        "bytes scaled sublinearly: N={}, 4N={}",
        small.bytes,
        quad.bytes
    );
    assert!(
        quad.bytes * 2_u64 <= small.bytes * 9_u64,
        "bytes grew superlinearly: N={}, 4N={}",
        small.bytes,
        quad.bytes
    );
    assert!(
        quad.blocks >= small.blocks * 3_u64,
        "blocks scaled sublinearly: N={}, 4N={}",
        small.blocks,
        quad.blocks
    );
    assert!(
        quad.blocks * 2_u64 <= small.blocks * 9_u64,
        "blocks grew superlinearly: N={}, 4N={}",
        small.blocks,
        quad.blocks
    );

    // Prove bounded SessionCache eviction: populate 64 distinct scopes (hitting SESSION_CACHE cap),
    // then run 32 more distinct scopes (64..96) and verify retained heap does not grow unboundedly.
    let fill_requests: Vec<QueryRequest> = (0_usize..64_usize)
        .flat_map(|idx| build_batch(&format!("scope_{idx:03}"), 1_usize, 1_usize))
        .collect();
    let overflow_requests: Vec<QueryRequest> = (64_usize..96_usize)
        .flat_map(|idx| build_batch(&format!("scope_{idx:03}"), 1_usize, 1_usize))
        .collect();

    let _fill = measure_batch(&use_case, &fill_requests);
    let overflow = measure_batch(&use_case, &overflow_requests);

    drop(fill_requests);
    drop(overflow_requests);

    assert_eq!(
        overflow.after_bytes, overflow.before_bytes,
        "SessionCache eviction past SESSION_CACHE (64) must retain zero extra bytes"
    );
    assert_eq!(
        overflow.after_blocks, overflow.before_blocks,
        "SessionCache eviction past SESSION_CACHE (64) must retain zero extra blocks"
    );
}
