//! Local self-contained fakes for `query` use-case unit proofs (pure in-memory doubles).

use super::constants::{
    FIXTURE_BROKEN_MARKER, FIXTURE_BROKEN_QUERY, FIXTURE_BROKEN_RELATION, FIXTURE_COLUMN_LINES,
    FIXTURE_CROSS_FILE_RELATION, FIXTURE_LINE_COUNT_QUERY, FIXTURE_MISSING_REASON,
    FIXTURE_PARSE_EXPECT, FIXTURE_PREPARE_EXPECT, FIXTURE_RELATION_LINE_COUNT,
    FIXTURE_REPO_PARTIAL, FIXTURE_REPO_ROOT, FIXTURE_RULE_ID_EXPECT,
};
use crate::application::pipeline::errors::PipelineError;
use crate::application::pipeline::types::{
    CaseSource, CheckedBatchResult, Corpus, CorpusQueryRequest, NamedQuery, QueryReport,
};
use crate::domain::admit::types::{QueryApplicability, SourceLanguage};
use crate::domain::route::types::RequestHosts;
use crate::inbound::use_cases::query::interface::QueryFactoryServicePort as _;
use crate::inbound::use_cases::query::types::PipelineEnv;
use crate::inbound::use_cases::query::types::PipelineParts;
use crate::outbound::cache::fixtures::fake::CacheFake;
use crate::outbound::corpus::fixtures::fake::CorpusFake;
use crate::outbound::corpus::types::{ClosedInventory, ProjectAuthorityInputs, RepositorySource};
use crate::outbound::load::interface::LoadOutboundPort;
use crate::outbound::load::types::LoadGroups;
use crate::outbound::path_globs::fixtures::fake::PathGlobsFake;
use crate::outbound::refusal::fixtures::fake::RefusalFake;
use crate::outbound::scheduler::fixtures::fake::SchedulerFake;
use crate::outbound::scheduler::types::WorkerCount;
use crate::outbound::session_report::fixtures::fake::SessionReportFake;
use ryo_engine::cross_file::interface::RuleBudgetServicePort;
use ryo_engine::selection::interface::SelectionServicePort as _;
use ryo_symbols::intern::interface::InternServicePort as _;

use instrumentation::recording::Recorder;
use ryo_engine::{
    AnswerWords, ClosedPopulations, CrossFileAnswer, CrossFileAnswers, CrossFileError,
    CrossFileRun, CrossFileServicePort, CrossFileSink, FileAnswers, Handover, Handovers, JobRules,
    OpenCounters, PartialCause, PartialPlace, PartialRead, PartialRelation, ProjectInputs,
    ProjectPopulation, RuleAnswer, RuleCount, RuleOutcome, ScanCounters, ScanFile, ScanInputs,
    ScanResult, ScanServicePort, ScanWorkers, WorkerState,
};
use ryo_language::FileTrees;
use ryo_language::{
    FilePath, FileProject, GivenProjectInventory, LanguageConnection, LanguageError, LanguagePort,
    LinkedNames, ManifestReading, ProjectAnswer, ProjectEntries, ProjectSearchScope, ProjectToRead,
    SymbolTableService, UnknownReasons,
};
use ryo_operators::{
    CompareService, KernelsService, OperatorCall, OperatorCatalogService, PrepareService,
    RelationInput, RuleOrdinal, RunService, StepNumber, StepScope, StopsService,
};
use ryo_operators::{
    prefix::interface::PrefixServicePort, worker::interface::WorkerServicePort as _,
};
use ryo_plan::lower::types::LowerParts;
use ryo_plan::passes::service::PassesService;
use ryo_plan::{ArgumentsService, OperatorsService, ParsersService, TextOpsService};
use ryo_plan::{
    lower::types::{
        BindingNumber, BindingSlice, EmitSubject, Plan, PlanEmit, PlanRelation, PlannedRule,
        RelationSource, RuleEmit, RuleId, WorkerRule, WrittenText,
    },
    partition::types::{RuleCut, RuleSlice},
};
use ryo_programs::{
    Admission, AdmittedRule, HostFiles, HostSlicing, InventoryNeed, LayoutUse, LoadEntry,
    LoadedRules, RefusedRule, RuleCoverage, RuleRefusal, programs,
};
use ryo_relations::{
    CatalogService, DescriptionService,
    catalog::types::Relation,
    description::types::{KindVocabularies, RelationName},
};
use ryo_ryoql::{QueryView, RuleText, RyoQlQuery};
use ryo_symbols::lookup::types::{FrozenDictionary, TextBytes};
use ryo_table::{
    table::{
        schema::{ColumnNumber, Shape},
        types::{CellKind, CellWord, ColumnName, Count, ShapeColumn},
    },
    tables::types::WorkerShare,
};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use crate::domain::route::service_test::fake_store::{
    Store as FakeStore, TestTable as FakeAnswers,
};

/// Scripted per-file scan behavior for `FakeScan`.
#[derive(Clone, Debug)]
pub(crate) enum ScanBehavior {
    /// Emit one row per scanned file carrying the file's byte length as a number at `(1, 1)`.
    EmitByteLength,
}

/// Worker scratch handle for `FakeScan`.
#[derive(Debug)]
pub(crate) struct FakeScratch;

impl WorkerState for FakeScratch {
    fn open_counters(&self) -> OpenCounters {
        OpenCounters::default()
    }
    fn close(self) {}
}

/// Self-contained fake [`ScanServicePort`] counting scan invocations and emitting deterministic rows.
#[derive(Clone, Debug)]
pub(crate) struct FakeScan<D> {
    dictionaries: core::marker::PhantomData<fn() -> D>,
    /// Total file scans observed.
    pub(crate) scans: Arc<AtomicUsize>,
    /// Scripted answer behavior.
    pub(crate) behavior: ScanBehavior,
}

impl<D: ryo_language::Dictionaries<Instruments = Recorder>> FakeScan<D> {
    /// Builds a scan fake with custom scripted behavior.
    pub(crate) fn with_behavior(behavior: ScanBehavior) -> Self {
        Self {
            dictionaries: core::marker::PhantomData,
            scans: Arc::new(AtomicUsize::new(0_usize)),
            behavior,
        }
    }
}

/// Relation projector shared by scan and cross-file workers.
pub(crate) type FixtureProjector<I> =
    ryo_relations::FormService<ryo_relations::RowEncoder<I>, ryo_relations::RowWriterService<I>, I>;

impl<D: ryo_language::Dictionaries<Instruments = Recorder>> ScanWorkers for FakeScan<D> {
    type Instruments = Recorder;
    type Store = FakeStore;
    type Host = RequestHosts;
    type Project =
        ProjectPopulation<FakeStore, Recorder, SymbolTableService, FixtureProjector<Recorder>, D>;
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

impl<D: ryo_language::Dictionaries<Instruments = Recorder>> ScanServicePort for FakeScan<D> {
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
        let byte_len = match file.read {
            ryo_engine::FileRead::Available { bytes, .. } => {
                let slice: &[u8] = bytes.into();
                u64::try_from(slice.len()).unwrap_or(u64::MAX)
            }
            ryo_engine::FileRead::Missing(_) | ryo_engine::FileRead::Unreadable(_) => 0_u64,
        };

        for enabled in file.rules.rules {
            let answer = match &self.behavior {
                ScanBehavior::EmitByteLength => RuleAnswer::Rows {
                    rows: FakeAnswers::from_rows(
                        vec![CellKind::Number],
                        vec![(vec![CellWord::from(byte_len)], 1_u32, 1_u32)],
                    ),
                    words: AnswerWords::new(),
                    partial: Vec::new(),
                },
            };
            findings.rules.push(RuleOutcome {
                binding: enabled.binding,
                answer,
            });
        }

        ScanResult {
            counters: ScanCounters {
                files_lent: Count::from(1_usize),
                evaluated: RuleCount::from(
                    u64::try_from(file.rules.rules.len()).unwrap_or(u64::MAX),
                ),
                ..ScanCounters::default()
            },
            status: Ok(()),
        }
    }
}

/// Self-contained fake [`CrossFileServicePort`] emitting scripted cross-file answers when called.
pub(crate) struct FakeCrossFile<Backend> {
    backend: Backend,
    /// Total cross-file calls observed.
    pub(crate) calls: Arc<AtomicUsize>,
    /// Optional row value emitted for each cross-file rule.
    pub(crate) emit_word: Option<CellWord>,
}

struct FakeCrossFileEnv<Prefix, B, Trees, D>(std::marker::PhantomData<(Prefix, B, Trees, D)>);
impl<
    Prefix: PrefixServicePort + 'static,
    B: RuleBudgetServicePort + 'static,
    Trees: FileTrees,
    D: ryo_symbols::intern::interface::InternServicePort<Instruments = Recorder>,
> ryo_engine::CrossFileEnv for FakeCrossFileEnv<Prefix, B, Trees, D>
{
    type Trees = Trees;
    type Dictionaries = D;
    type Language = FakeLanguage;
    type Stores = FakeStore;
    type Host = RequestHosts;
    type Catalog = CatalogService;
    type Operators = OperatorCatalogService<Recorder>;
    type Symbols = SymbolTableService;
    type Projector = FixtureProjector<Recorder>;
    type Run = RunService<
        KernelsService<CompareService<Recorder>, Recorder, D>,
        StopsService<Recorder, Prefix>,
        Recorder,
    >;
    type Locate = Trees::Locate;
    type Spread = ryo_engine::SerialSpread<Recorder>;
    type Budget = B;
    type Missing = DummyMissing;
    type Instruments = Recorder;
}

/// Bind the population and handover worker to the selected tree lookup.
pub(crate) fn fake_cross_file<B, Trees, D>(
    budget: B,
    rec: Recorder,
    dictionaries: D,
    trees: Trees,
) -> FakeCrossFile<
    impl CrossFileServicePort<
        Instruments = Recorder,
        Stores = FakeStore,
        Store = FakeStore,
        Dictionaries = D,
        Host = RequestHosts,
        Symbols = SymbolTableService,
        Projector = FixtureProjector<Recorder>,
    >,
>
where
    B: RuleBudgetServicePort + 'static,
    Trees: FileTrees,
    D: ryo_language::Dictionaries<Instruments = Recorder>,
{
    let backend = ryo_engine::factory::new({
        let sources = ryo_engine::ProjectSourceParts {
            language: Arc::new(FakeLanguage),
            stores: Arc::new(FakeStore),
            catalog: Arc::new(CatalogService),
            symbols: Arc::new(SymbolTableService),
            dictionaries,
            instruments: rec,
        };
        let population = ryo_engine::factory::new(ryo_engine::PopulationParts {
            sources: sources.clone(),
            description: DescriptionService,
            projector: ryo_relations::form::service::FormService::new(
                ryo_relations::cells::service::RowEncoder::new(sources.instruments.clone()),
                ryo_relations::row_writer::service::RowWriterService::new(
                    sources.instruments.clone(),
                ),
                sources.instruments.clone(),
            ),
        })
        .population();
        ryo_engine::CrossFileParts::<FakeCrossFileEnv<_, _, _, _>, _> {
            population,
            operators: OperatorCatalogService::new(
                ryo_operators::OperatorItems::all(),
                sources.instruments.clone(),
            ),
            run: RunService::new(
                KernelsService::new(
                    &OperatorCatalogService::new(
                        ryo_operators::OperatorItems::all(),
                        sources.instruments.clone(),
                    ),
                    CompareService::new(
                        ryo_operators::FunctionItems::all(),
                        sources.instruments.clone(),
                    ),
                    sources.dictionaries.clone(),
                    sources.instruments.clone(),
                ),
                StopsService::new(
                    ryo_operators::FunctionItems::all(),
                    ryo_operators::factory::new(
                        sources.instruments.clone(),
                        trees.lookup().clone(),
                    )
                    .prefix(),
                    sources.instruments.clone(),
                ),
                sources.instruments.clone(),
            ),
            locate: trees.locate(),
            spread: ryo_engine::SerialSpread::new(sources.instruments.clone()),
            budget,
            missing: DummyMissing,
            trees,
            sources,
        }
    })
    .cross_file();
    FakeCrossFile {
        backend,
        calls: Arc::default(),
        emit_word: None,
    }
}

impl<D, Backend> CrossFileServicePort for FakeCrossFile<Backend>
where
    D: ryo_symbols::intern::interface::InternServicePort<Instruments = Recorder>,
    Backend: CrossFileServicePort<
            Instruments = Recorder,
            Stores = FakeStore,
            Store = FakeStore,
            Dictionaries = D,
            Host = RequestHosts,
            Symbols = SymbolTableService,
            Projector = FixtureProjector<Recorder>,
        >,
{
    type Stores = FakeStore;
    type Dictionaries = D;
    type Store = FakeStore;
    type Host = RequestHosts;
    type Instruments = Recorder;
    type Symbols = SymbolTableService;
    type Projector = FixtureProjector<Self::Instruments>;

    fn project_population<O>(
        &self,
        _programs: &ryo_programs::Programs,
        _selected: &[RuleOrdinal],
        inputs: ProjectInputs<'_, O>,
    ) -> ProjectPopulation<
        FakeStore,
        Recorder,
        SymbolTableService,
        Self::Projector,
        Self::Dictionaries,
    >
    where
        O: FileProject,
    {
        let service = &self.backend;
        let dummy_programs = programs(
            FrozenDictionary::default(),
            ryo_symbols::lookup::types::TextId::from(0_u32),
            Vec::new(),
            Vec::new(),
        );
        service.project_population(&dummy_programs, &[], inputs)
    }

    fn handover(
        &self,
        prefix: &FrozenDictionary,
        absent: ryo_engine::AbsentWord,
        vocabularies: &[ryo_engine::TransferVocabulary<'_>],
    ) -> Handover<Self::Store> {
        self.backend.handover(prefix, absent, vocabularies)
    }

    fn file<'a>(
        &'a self,
        handover: &'a mut Handover<Self::Store>,
    ) -> impl CrossFileSink<Self::Store, Self::Instruments> + 'a {
        self.backend.file(handover)
    }

    fn receive(&self, _handover: &mut Handover<Self::Store>) {}

    fn cross_file<O>(
        &self,
        run: CrossFileRun<'_, Self::Host, O>,
        _handed: Handovers<Self::Store>,
        _retained: &mut ClosedPopulations<FakeAnswers>,
    ) -> Result<CrossFileAnswers<Self::Store>, CrossFileError>
    where
        O: FileProject + ryo_engine::CrossFileSource,
    {
        let _prev = self.calls.fetch_add(1_usize, Ordering::SeqCst);
        let mut rules = Vec::new();
        if let Some(word) = self.emit_word {
            for req in run.requests {
                for closed in req.rules {
                    rules.push(CrossFileAnswer {
                        request: req.request,
                        rule: closed.rule,
                        answer: RuleAnswer::Rows {
                            rows: FakeAnswers::from_rows(
                                vec![CellKind::Number],
                                vec![(vec![word], 2_u32, 3_u32)],
                            ),
                            words: AnswerWords::new(),
                            partial: Vec::new(),
                        },
                        skipped: Box::new([]),
                        partial: Box::new([ryo_engine::CrossFilePartial {
                            at: PartialPlace::Repository,
                            read: PartialRead {
                                relation: PartialRelation::Named(RelationName::from(
                                    FIXTURE_CROSS_FILE_RELATION.to_owned(),
                                )),
                                cause: PartialCause::from(FIXTURE_REPO_PARTIAL.to_owned()),
                                lacking: ryo_relations::row_writer::types::Missing::Any,
                            },
                        }]),
                    });
                }
            }
        }
        Ok(CrossFileAnswers {
            rules,
            unread: Box::new([]),
            dependencies: Vec::new(),
        })
    }
}

/// Minimal `MissingContribution` helper for empty population construction.
#[derive(Clone, Debug, Default)]
struct DummyMissing;

impl ryo_engine::MissingContribution for DummyMissing {
    fn missing_contribution(
        &self,
        _root: &ryo_language::RootPath,
        _path: &FilePath,
    ) -> ryo_language::ToolMessage {
        ryo_language::ToolMessage::from(FIXTURE_MISSING_REASON.to_owned())
    }
}

/// Minimal `LanguagePort` with no linked languages.
#[derive(Clone, Debug, Default)]
pub(crate) struct FakeLanguage;

impl LanguagePort for FakeLanguage {
    type Instruments = Recorder;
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
        _rows: &mut ryo_language::ProjectFileRows,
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

/// Environment wiring `LowerService::logical` for fixture program preparation.
struct FixtureLowerEnv {
    /// Source of relation descriptions.
    catalog: CatalogService,
    /// Operators available for logical merging.
    operators: OperatorCatalogService<Recorder>,
    /// Recorder for merge and normalization.
    instruments: Recorder,
}

impl ryo_plan::lower::interface::MergeSessionsServicePort for FixtureLowerEnv {
    fn merge(&self) -> impl ryo_plan::lower::interface::MergeServicePort {
        let normalization = ryo_plan::factory::new(&self.instruments).canonical();
        ryo_plan::factory::new((
            &self.catalog,
            &self.operators,
            &self.instruments,
            normalization,
        ))
        .merge()
    }
}

/// Self-contained `LoadOutboundPort` test double building valid prepared `Programs` through public
/// `ryo_programs::programs(...)` and refusing rules containing the broken fixture marker.
#[derive(Clone, Debug)]
pub(crate) struct CountingKernelLoad {
    /// Total `LoadOutboundPort::load` envelope calls observed.
    pub(crate) calls: Arc<AtomicUsize>,
}

impl CountingKernelLoad {
    /// Builds a fresh loader with zero recorded calls.
    pub(crate) fn new() -> Self {
        Self {
            calls: Arc::new(AtomicUsize::new(0_usize)),
        }
    }
}

/// Builds one admitted rule entry from a prepared program.
fn fixture_admitted_entry(rule: RuleOrdinal, plan: ryo_operators::PreparedProgram) -> LoadEntry {
    LoadEntry {
        rule,
        result: Ok(AdmittedRule {
            plan,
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
    }
}

/// Loads one fixture rule group into [`LoadedRules`] via `LowerService::logical` + `PrepareService`.
fn load_one_fixture_group(
    group: &crate::outbound::load::types::LoadGroup<'_>,
    lower: &impl ryo_plan::lower::interface::LowerServicePort,
    prepare: &impl ryo_operators::Prepare,
) -> LoadedRules {
    let dictionary_service = ryo_symbols::factory::new(instrumentation::Off);
    let mut dictionary = dictionary_service.layer(&FrozenDictionary::default());
    let _empty = dictionary_service.intern(&mut dictionary, TextBytes::from(&[][..]));
    let absent = dictionary_service.reserve(&mut dictionary, TextBytes::from(&[][..]));
    let mut planned_rules = Vec::new();
    let mut entries = Vec::new();
    let mut refused = Vec::new();

    let base_shape = Shape::from(vec![ShapeColumn {
        name: ColumnName::from(FIXTURE_COLUMN_LINES.to_owned()),
        kind: CellKind::Number,
    }]);
    let relations = vec![PlanRelation {
        name: RelationName::from(FIXTURE_RELATION_LINE_COUNT.to_owned()),
        source: RelationSource::Catalog(Relation::FilesystemLineCount),
        shape: base_shape,
    }];

    for pack in group.packs {
        for rule in pack.rules {
            let is_broken = match rule.text {
                RuleText::Written(text) => format!("{text:?}").contains(FIXTURE_BROKEN_MARKER),
                RuleText::Missing => true,
            };
            if is_broken {
                let refusal = RuleRefusal::UnknownRelation {
                    name: RelationName::from(FIXTURE_BROKEN_RELATION.to_owned()),
                };
                refused.push(RefusedRule {
                    rule: rule.ordinal,
                    refusal: refusal.clone(),
                });
                entries.push(LoadEntry {
                    rule: rule.ordinal,
                    result: Err(refusal),
                });
                continue;
            }
            planned_rules.push(PlannedRule {
                rule: rule.ordinal,
                steps: vec![OperatorCall::Base(RelationInput::from(0_u32))],
                emit: RuleEmit::Written(PlanEmit {
                    step: StepNumber::from(0_usize),
                    subject: EmitSubject::from(FIXTURE_COLUMN_LINES.to_owned()),
                    key: vec![ColumnName::from(FIXTURE_COLUMN_LINES.to_owned())],
                    subject_column: ColumnNumber::from(0_u32),
                }),
                cut: RuleCut::FileLocal,
                slice: RuleSlice::Unsliced,
                scopes: vec![StepScope::PerFile],
            });
        }
    }

    let indices = planned_rules
        .iter()
        .enumerate()
        .map(|(ix, planned)| (planned.rule, Count::from(ix)))
        .collect();
    let plan = Plan {
        indices,
        relations,
        rules: planned_rules,
        unplanned: Vec::new(),
    };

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
                .expect(FIXTURE_PREPARE_EXPECT)
        });
        entries.push(fixture_admitted_entry(planned.rule, prepared));
    }

    let frozen = dictionary_service.freeze(dictionary);
    LoadedRules {
        programs: programs(frozen, absent, vec![plan], entries),
        refused,
    }
}

impl LoadOutboundPort for CountingKernelLoad {
    fn load(&self, groups: LoadGroups<'_>) -> Vec<LoadedRules> {
        let _prev = self.calls.fetch_add(1_usize, Ordering::SeqCst);
        let rec = Recorder::default();
        let lower = ryo_plan::factory::new(LowerParts {
            sessions: FixtureLowerEnv {
                catalog: CatalogService,
                operators: OperatorCatalogService::new(
                    ryo_operators::OperatorItems::all(),
                    rec.clone(),
                ),
                instruments: rec.clone(),
            },
            expand: {
                let arguments = ArgumentsService::new(rec.clone());
                let parsers = ParsersService::new(arguments.clone(), rec.clone());
                let text = TextOpsService::new(arguments.clone(), parsers.clone(), rec.clone());
                let calls = OperatorsService::new(arguments.clone(), parsers, text, rec.clone());
                ryo_plan::ExpansionService::new(
                    CatalogService,
                    OperatorCatalogService::new(ryo_operators::OperatorItems::all(), rec.clone()),
                    arguments,
                    calls,
                    rec.clone(),
                )
            },
            kind_check: ryo_plan::KindCheckService::new(
                CatalogService,
                CompareService::new(ryo_operators::FunctionItems::all(), rec.clone()),
                rec.clone(),
            ),
            typing: ryo_plan::factory::new((
                ryo_relations::factory::new(rec.clone()),
                ryo_plan::factory::new(rec.clone()).sessions(),
            ))
            .typing(),
            passes: PassesService::new(rec.clone()),
            partition: ryo_plan::factory::new(rec.clone()).partition(),
            instruments: rec.clone(),
        })
        .lower();
        let prepare = PrepareService::new(
            KernelsService::new(
                &OperatorCatalogService::new(ryo_operators::OperatorItems::all(), rec.clone()),
                CompareService::new(ryo_operators::FunctionItems::all(), rec.clone()),
                ryo_symbols::factory::new(rec.clone()),
                rec.clone(),
            ),
            ryo_symbols::factory::new(rec.clone()),
            rec,
        );

        groups
            .groups
            .iter()
            .map(|group| load_one_fixture_group(group, &lower, &prepare))
            .collect()
    }
}

/// Static test environment for `QueryUseCase`.
pub(crate) struct TestQueryEnv<Coordinator, D>(core::marker::PhantomData<(Coordinator, D)>);

impl<
    Coordinator: CrossFileServicePort<
            Instruments = Recorder,
            Stores = FakeStore,
            Store = FakeStore,
            Dictionaries = D,
            Host = RequestHosts,
            Symbols = SymbolTableService,
            Projector = FixtureProjector<Recorder>,
        >,
    D: ryo_language::Dictionaries<Instruments = Recorder>,
> PipelineEnv for TestQueryEnv<Coordinator, D>
{
    type CrossFile = Coordinator;
    type Scan = FakeScan<D>;
    type Language = FakeLanguage;
    type Load = CountingKernelLoad;
    type Corpus = CorpusFake;
    type PathGlobs = PathGlobsFake;
    type Cache = CacheFake;
    type SessionReport = SessionReportFake;
    type Refusal = RefusalFake;
    type Scheduler = SchedulerFake;
    type Instruments = Recorder;
}

/// Parses a valid minimal RyoQL query projecting a single `lines` number column.
pub(crate) fn line_count_query() -> RyoQlQuery {
    RyoQlQuery::try_from(QueryView::from(FIXTURE_LINE_COUNT_QUERY)).expect(FIXTURE_PARSE_EXPECT)
}

/// Parses a syntactically broken query that [`CountingKernelLoad`] refuses.
pub(crate) fn broken_query() -> RyoQlQuery {
    RyoQlQuery::try_from(QueryView::from(FIXTURE_BROKEN_QUERY)).expect(FIXTURE_PARSE_EXPECT)
}

/// Builds a valid [`RuleId`] from typed written text.
pub(crate) fn rule_id(name: WrittenText) -> RuleId {
    RuleId::try_from(name).expect(FIXTURE_RULE_ID_EXPECT)
}

/// Builds a [`CorpusQueryRequest`] over in-memory given sources.
pub(crate) fn given_request(
    rules: BTreeMap<RuleId, NamedQuery>,
    sources: Vec<CaseSource>,
) -> CorpusQueryRequest {
    CorpusQueryRequest {
        project_inputs: ProjectAuthorityInputs {
            repository: RepositorySource::FromCorpus,
            inventory: ClosedInventory::FromCorpus,
        },
        given_project_inventory: GivenProjectInventory::default(),
        source_language: SourceLanguage::Recognized,
        root: PathBuf::from(FIXTURE_REPO_ROOT),
        project_search_scope: ProjectSearchScope::Undeclared,
        rules,
        files: Vec::new(),
        hosted: Vec::new(),
        corpus: Corpus::Given(sources),
        beside: Vec::new(),
    }
}

/// Builds one [`NamedQuery`] with default settings.
pub(crate) fn named_query(query: RyoQlQuery) -> NamedQuery {
    NamedQuery {
        observations: Vec::new(),
        query,
        applicability: QueryApplicability::Always,
        parameters: BTreeMap::new(),
        include: Vec::new(),
        exclude: Vec::new(),
    }
}

/// Bundle returned by [`build_use_case`] exposing fakes and counters for assertions.
pub(crate) struct QueryHarness<Q> {
    /// Subject under test.
    pub(crate) use_case: Q,
    /// Shared scan counter.
    pub(crate) scans: Arc<AtomicUsize>,
    /// Shared load counter.
    pub(crate) loads: Arc<AtomicUsize>,
}

/// Constructs a `QueryUseCase` wired with `workers`, `cache`, `refusal`, and `behavior`.
pub(crate) fn build_use_case(
    workers: WorkerCount,
    cache: CacheFake,
    refusal: RefusalFake,
    behavior: ScanBehavior,
) -> QueryHarness<impl super::interface::QueryUseCase> {
    let scan = FakeScan::with_behavior(behavior);
    let scans = Arc::clone(&scan.scans);
    let load = CountingKernelLoad::new();
    let loads = Arc::clone(&load.calls);
    let rec = Recorder::default();
    let use_case = crate::factory::new(PipelineParts::<TestQueryEnv<_, _>> {
        scan,
        cross_file: fake_cross_file(
            ryo_engine::factory::new(rec.clone()).budget(),
            rec.clone(),
            ryo_symbols::factory::new(rec.clone()),
            ryo_language::testing::trees::factory::new(rec.clone()),
        ),
        language: FakeLanguage,
        load,
        corpus: CorpusFake::from_files(Vec::new()),
        path_globs: PathGlobsFake,
        cache,
        session_report: SessionReportFake::default(),
        refusal,
        scheduler: SchedulerFake::with_workers(workers),
        instruments: rec,
    })
    .bind_findings();
    QueryHarness {
        use_case,
        scans,
        loads,
    }
}

/// Reject each submitted root so the caller can verify ordered refusal mapping.
pub(super) struct RefusingPipeline<'a>(pub(super) &'a AtomicUsize);

impl crate::PipelineServicePort for RefusingPipeline<'_> {
    fn execute(
        &self,
        requests: Vec<CorpusQueryRequest>,
    ) -> Vec<Result<QueryReport, PipelineError>> {
        self.execute_checked(requests, || Ok::<(), ()>(())).results
    }

    fn execute_checked<G, E>(
        &self,
        requests: Vec<CorpusQueryRequest>,
        before_publish: G,
    ) -> CheckedBatchResult<E>
    where
        G: FnOnce() -> Result<(), E> + Send,
        E: Send,
    {
        let _prior = self.0.fetch_add(1, Ordering::SeqCst);
        let results = requests
            .into_iter()
            .map(|request| Err(PipelineError::PathNotText { path: request.root }))
            .collect();
        CheckedBatchResult {
            results,
            publish_gate: before_publish(),
        }
    }
}
