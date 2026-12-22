// tastemaker-ignore[idiomatic.arch/file-length]: Cohesive unit-proof test doubles (FakeScan, CountingKernelLoad, and HarnessOptions/UseCaseParts builders) for the unified `query` use case (nu-hex closes inbound/use_cases/query/fixtures/ to contract.rs only).

//! Self-contained test doubles and builders for unified `query` use-case unit proofs.
use super::constants::{
    FIXTURE_BROKEN_MARKER, FIXTURE_BROKEN_QUERY, FIXTURE_BROKEN_RELATION, FIXTURE_COLUMN_LINES,
    FIXTURE_LINE_COUNT_QUERY, FIXTURE_MISSING_REASON, FIXTURE_PARSE_EXPECT, FIXTURE_PREPARE_EXPECT,
    FIXTURE_RELATION_LINE_COUNT, FIXTURE_REPO_ROOT, FIXTURE_RULE_ID_EXPECT,
};
use super::interface::QueryUseCase;
use super::types::{
    BatchQueryRequest, ExecutableMode, InlineSource, QueryCorpus, QueryDiagnostic, QueryExecution,
    QueryLanguage, QueryProjectScope, QueryRule, QuerySourceBody, RefusalAttribution,
    RowProjection, RuleApplicability, RulePathFilter, SelectedHeadings,
};
use crate::application::budget::factory as budget_factory;
use crate::application::budget::interface::BudgetServicePort;
use crate::application::budget::types::BudgetLimit;
use crate::application::pipeline::concepts::slot_observer::factory as slot_observer_factory;
use crate::application::pipeline::factory as pipeline_factory;
use crate::application::pipeline::interface::BatchServicePort;
use crate::application::pipeline::types::{
    CorePipelineParts, Engines, Inventory, Loading, PipelineAdmission as ScopeAdmission,
    PipelineAnswers, PipelineDomain, PipelineRouting, Planning, Reporting, RuleSelection,
    ScopeKeys, SelectedCache, SelectedCorpus, SelectedRefusal, SelectedRuntime,
    SelectedSessionReport, SelectedStorage, UnclaimedPolicy,
};
use crate::cases_test::catalog as catalog_factory;
use crate::cases_test::engine as engine_factory;
use crate::cases_test::language::EmptyLanguage;
use crate::cases_test::plan as plan_factory;
use crate::cases_test::route as route_factory;
use crate::cases_test::tables::{Store as FakeStore, TestTable as FakeAnswers};
use crate::domain::admit::factory as admit_factory;
use crate::domain::admit::interface::AdmitServicePort;
use crate::domain::answer_codec::concepts::key_inputs::factory as key_inputs_factory;
use crate::domain::answer_codec::concepts::key_inputs::interface::KeyInputsServicePort;
use crate::domain::answer_codec::factory as answer_codec_factory;
use crate::domain::answer_codec::interface::AnswerCodecServicePort;
use crate::domain::decode::concepts::batch_decode::factory as batch_decode_factory;
use crate::domain::decode::concepts::batch_decode::interface::BatchDecodeServicePort;
use crate::domain::decode::factory as decode_factory;
use crate::domain::decode::interface::DecodeServicePort;
use crate::domain::route::concepts::engine_plan::factory as engine_plan_factory;
use crate::domain::route::concepts::engine_plan::interface::EnginePlanServicePort;
use crate::domain::route::interface::RouteServicePort;
use crate::outbound::cache::fixtures::fake::CacheFake;
use crate::outbound::corpus::fixtures::fake::CorpusFake;
use crate::outbound::corpus::types::CorpusFile;
use crate::outbound::load::interface::LoadOutboundPort;
use crate::outbound::load::types::{LoadGroup, LoadGroups};
use crate::outbound::memory::fixtures::fake::MemoryFake;
use crate::outbound::memory::types::{MemoryBytes, SelectedMemory};
use crate::outbound::path_globs::adapters::globset::factory as globset_globs;
use crate::outbound::query_headings::adapters::empty::factory as empty_headings;
use crate::outbound::query_headings::interface::QueryHeadingsOutboundPort;
use crate::outbound::refusal::fixtures::fake::RefusalFake;
use crate::outbound::refusal::types::Refusal;
use crate::outbound::scheduler::fixtures::fake::SchedulerFake;
use crate::outbound::scheduler::types::{SchedulerFailure, SelectedScheduler, WorkerCount};
use crate::outbound::session_report::fixtures::fake::SessionReportFake;
use core::marker::PhantomData;
use instrumentation::recording::Recorder;
use instrumentation::{Instruments, Off};
use ryo_engine::answers::types::{AnswerWords, RowKeeping};
use ryo_engine::cross_file::interface::CrossFileServicePort;
use ryo_engine::host_tables::interface::HostTablesServicePort;
use ryo_engine::missing::interface::MissingServicePort;
use ryo_engine::project_tables::interface::ProjectTablesServicePort;
use ryo_engine::scan::concepts::catalog_snapshot::interface::CatalogSnapshotServicePort as _;
use ryo_engine::scan::errors::PartialCause;
use ryo_engine::scan::interface::{
    CrossFileSinkServicePort, ScanPreparationServicePort, ScanServicePort, ScanSessionServicePort,
    ScanWorkersServicePort, WorkerStateServicePort,
};
use ryo_engine::scan::types::{
    FileAnswers, FileRead, JobRules, OpenCounters, PartialRead, PartialRelation, RuleAnswer,
    RuleCount, RuleOutcome, ScanCounters, ScanFile, ScanInputs, ScanResult,
};
use ryo_language::author::types::{FilePath, RootPath, ToolMessage};
use ryo_language::connection::concepts::file_project::interface::FileProjectServicePort;
use ryo_language::connection::concepts::source_words::interface::SourceWordsServicePort;
use ryo_operators::operator_catalog::types::OperatorCall;
use ryo_operators::prepare::interface::PrepareServicePort;
use ryo_operators::prepare::types::{PreparedProgram, RuleOrdinal, StepScope};
use ryo_operators::steps::types::{RelationInput, StepNumber};
use ryo_plan::expansion::types::{EmitSubject, PlanEmit, PlanRelation, RelationSource, RuleEmit};
use ryo_plan::lower::errors::WrittenText;
use ryo_plan::lower::interface::LowerServicePort;
use ryo_plan::lower::schema::RuleId;
use ryo_plan::lower::types::{
    BindingNumber, BindingSlice, LogicalInputs, Plan, PlannedRule, WorkerRule,
};
use ryo_plan::partition::types::{RuleCut, RuleSlice};
use ryo_programs::load::errors::RuleRefusal;
use ryo_programs::load::types::LoadedRuleGroups;
use ryo_programs::load::types::{
    Admission, AdmittedRule, HostFiles, HostSlicing, InventoryNeed, LayoutUse, LoadEntry,
    LoadedRules, ProgramParts, Programs, RefusedRule, RuleCoverage,
};
use ryo_relations::catalog::interface::CatalogServicePort;
use ryo_relations::catalog::types::Relation;
use ryo_relations::description::types::{HostedRelation, RelationName};
use ryo_relations::row_writer::types::Missing;
use ryo_ryoql::parse::types::RuleText;
use ryo_ryoql::query_tokens::types::QueryView;
use ryo_ryoql::ryo_ql_syntax::schema::RyoQlQuery;
use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_symbols::lookup::types::{FrozenDictionary, TextBytes};
use ryo_table::table::schema::{ColumnNumber, Shape};
use ryo_table::table::types::{CellKind, CellWord, ColumnName, Count, ShapeColumn};
use ryo_table::tables::types::WorkerShare;
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

pub(crate) mod contract;

/// Scripted per-file scan behavior for [`FakeScan`].
#[derive(Clone, Debug)]
pub(crate) enum ScanBehavior {
    /// Emit one row per scanned file carrying the file's byte length as a number at `(1, 1)`.
    EmitByteLength,
    /// Emit `count` rows per scanned file numbered `1..=count`.
    EmitFixedCount(usize),
    /// Emit rows, syntax skips (len % 7 == 0), and partial reads (len % 5 == 0).
    Rich,
}

/// Worker scratch handle for [`FakeScan`].
#[derive(Debug)]
pub(crate) struct FakeScratch;

impl WorkerStateServicePort for FakeScratch {
    fn open_counters(&self) -> OpenCounters {
        OpenCounters::default()
    }
    fn close(self) {}
}

/// Preparation reader bound to [`FakeScan`].
pub(crate) struct FakeScanPrep;

impl<'p, P, H, W> From<(&FakeScan<P, H>, &'p [H], &'p [W], &'p W)> for FakeScanPrep
where
    H: HostTablesServicePort + 'p,
    W: SourceWordsServicePort + 'p,
{
    fn from(_: (&FakeScan<P, H>, &'p [H], &'p [W], &'p W)) -> Self {
        Self
    }
}

impl<'p> ScanPreparationServicePort<'p> for FakeScanPrep {
    type Shared = ();
    fn share(self, _inputs: ScanInputs<'p>) -> Self::Shared {}
}

/// Per-file scan session bound to [`FakeScan`].
pub(crate) struct FakeScanSession<'a, P, H> {
    scan: &'a FakeScan<P, H>,
}

impl<'a, P, H, O, X>
    From<(
        &'a FakeScan<P, H>,
        &'a [P],
        &'a O,
        &'a mut X,
        &'a mut FakeScratch,
    )> for FakeScanSession<'a, P, H>
where
    P: ProjectTablesServicePort<Recorder> + 'a,
    H: HostTablesServicePort,
    O: FileProjectServicePort + 'a,
    X: CrossFileSinkServicePort<FakeStore, Recorder> + 'a,
{
    fn from(
        parts: (
            &'a FakeScan<P, H>,
            &'a [P],
            &'a O,
            &'a mut X,
            &'a mut FakeScratch,
        ),
    ) -> Self {
        Self { scan: parts.0 }
    }
}

impl<P, H> ScanSessionServicePort<FakeAnswers> for FakeScanSession<'_, P, H> {
    fn scan(self, file: ScanFile<'_>, findings: &mut FileAnswers<FakeAnswers>) -> ScanResult {
        let _prev = self.scan.scans.fetch_add(1_usize, Ordering::SeqCst);
        let len = match file.read {
            FileRead::Available { bytes, .. } => {
                let slice: &[u8] = bytes.into();
                u64::try_from(slice.len()).unwrap_or(u64::MAX)
            }
            FileRead::Missing(_) | FileRead::Unreadable(_) => 0_u64,
        };
        for enabled in file.rules.rules {
            let answer = match self.scan.behavior {
                ScanBehavior::EmitByteLength => RuleAnswer::Rows {
                    rows: FakeAnswers::from_rows(
                        vec![CellKind::Number],
                        vec![(vec![CellWord::from(len)], 1_u32, 1_u32)],
                    ),
                    words: AnswerWords::default(),
                    partial: Vec::new(),
                },
                ScanBehavior::EmitFixedCount(count) => {
                    let rows = (1_u64..=u64::try_from(count).unwrap_or(u64::MAX))
                        .map(|num| {
                            (
                                vec![CellWord::from(num)],
                                u32::try_from(num).unwrap_or(1_u32),
                                1_u32,
                            )
                        })
                        .collect();
                    RuleAnswer::Rows {
                        rows: FakeAnswers::from_rows(vec![CellKind::Number], rows),
                        words: AnswerWords::default(),
                        partial: Vec::new(),
                    }
                }
                ScanBehavior::Rich => {
                    if len.is_multiple_of(7_u64) && len > 0_u64 {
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
                            words: AnswerWords::default(),
                            partial,
                        }
                    }
                }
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

/// Self-contained fake [`ScanServicePort`] counting scan invocations and emitting deterministic rows.
#[derive(Clone, Debug)]
pub(crate) struct FakeScan<P, H> {
    marker: PhantomData<fn() -> (P, H)>,
    /// Total file scans observed.
    pub(crate) scans: Arc<AtomicUsize>,
    /// Scripted answer behavior.
    pub(crate) behavior: ScanBehavior,
    instruments: Recorder,
}

impl<P, H> FakeScan<P, H> {
    /// Builds a scan fake bound to `cross_file`'s population and `route`'s host-table type.
    pub(crate) fn for_ports<Cf, Rt>(
        _cross_file: &Cf,
        _route: &Rt,
        behavior: ScanBehavior,
        instruments: Recorder,
    ) -> Self
    where
        Cf: CrossFileServicePort<Instruments = Recorder, Store = FakeStore, Population = P>,
        Rt: RouteServicePort<Host = H>,
    {
        Self {
            marker: PhantomData,
            scans: Arc::new(AtomicUsize::new(0_usize)),
            behavior,
            instruments,
        }
    }
}

impl<P, H> ScanWorkersServicePort for FakeScan<P, H>
where
    P: ProjectTablesServicePort<Recorder>,
    H: HostTablesServicePort,
{
    type Instruments = Recorder;
    type Store = FakeStore;
    type Host = H;
    type Project = P;
    type Shared<'p> = ();
    type Scratch<'s>
        = FakeScratch
    where
        Self: 's;
    type Preparation<'a, 'p, W>
        = FakeScanPrep
    where
        Self: 'a,
        Self::Host: 'p,
        W: SourceWordsServicePort + 'p;

    fn open<'s, 'p>(
        &'s self,
        _shared: &'s Self::Shared<'p>,
        _share: WorkerShare,
        _rules: JobRules<'s>,
    ) -> Self::Scratch<'s>
    where
        'p: 's,
    {
        FakeScratch
    }
}

impl<P, H> ScanServicePort for FakeScan<P, H>
where
    P: ProjectTablesServicePort<Recorder>,
    H: HostTablesServicePort,
{
    type Session<'a, 's, O, X>
        = FakeScanSession<'a, P, H>
    where
        Self: 's,
        's: 'a,
        O: FileProjectServicePort + 'a,
        X: CrossFileSinkServicePort<Self::Store, Self::Instruments> + 'a,
        Self::Project: 'a;

    fn instruments(&self) -> &Self::Instruments {
        &self.instruments
    }
}

/// Minimal [`MissingServicePort`] helper for empty population construction.
#[derive(Clone, Debug, Default)]
pub(crate) struct DummyMissing;

impl MissingServicePort for DummyMissing {
    fn missing_contribution(&self, _root: &RootPath, _path: &FilePath) -> ToolMessage {
        ToolMessage::from(FIXTURE_MISSING_REASON.to_owned())
    }
}

/// Assembles a minimal cross-file service over [`FakeStore`] and [`EmptyLanguage`].
pub(crate) fn fake_cross_file(
    rec: Recorder,
) -> impl CrossFileServicePort<Store = FakeStore, Stores = FakeStore, Instruments = Recorder> {
    engine_factory::cross_file(
        Arc::new(FakeStore),
        Arc::new(EmptyLanguage::default()),
        DummyMissing,
        engine_factory::budget(rec.clone()),
        engine_factory::serial_spread(rec.clone()),
        rec,
    )
}

/// Self-contained [`LoadOutboundPort`] test double building valid prepared `Programs` and refusing
/// broken rules.
#[derive(Clone, Debug)]
pub(crate) struct CountingKernelLoad {
    /// Total `LoadOutboundPort::load` calls observed.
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

fn fixture_admitted_entry(rule: RuleOrdinal, plan: PreparedProgram) -> LoadEntry {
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

fn load_one_fixture_group(
    group: &LoadGroup<'_>,
    lower: &impl LowerServicePort,
    prepare: &impl PrepareServicePort,
) -> LoadedRules {
    let dictionary_service = catalog_factory::dictionaries(Off);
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
        let graph = lower.logical(&plan, &worker);
        let inputs = LogicalInputs::from(&graph);
        let logical = lower.program(&inputs);
        let prepared = prepare
            .prepare(&logical, &[], &mut dictionary)
            .expect(FIXTURE_PREPARE_EXPECT);
        entries.push(fixture_admitted_entry(planned.rule, prepared));
    }

    let frozen = dictionary_service.freeze(dictionary);
    LoadedRules {
        programs: Programs::from(ProgramParts {
            symbols: frozen,
            absent,
            catalogs: vec![plan],
            rules: entries,
        }),
        refused,
    }
}

impl LoadOutboundPort for CountingKernelLoad {
    fn load(&self, groups: LoadGroups<'_>) -> LoadedRuleGroups {
        let _prev = self.calls.fetch_add(1_usize, Ordering::SeqCst);
        let rec = Recorder::default();
        let lower = plan_factory::lower(rec.clone());
        let prepare = plan_factory::prepare(catalog_factory::dictionaries(rec.clone()), rec);
        LoadedRuleGroups(
            groups
                .groups
                .iter()
                .map(|group| load_one_fixture_group(group, &lower, &prepare))
                .collect(),
        )
    }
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

/// Builds a [`BatchQueryRequest`] over in-memory given sources.
pub(crate) fn given_request(
    rules: BTreeMap<RuleId, QueryRule>,
    sources: Vec<InlineSource>,
) -> BatchQueryRequest {
    BatchQueryRequest {
        root: PathBuf::from(FIXTURE_REPO_ROOT),
        corpus: QueryCorpus::Given(sources),
        overlay: Vec::new(),
        rules,
        file_globs: Vec::new(),
        host_tables: Vec::new(),
        language: QueryLanguage::Recognized,
        project: QueryProjectScope::default(),
    }
}

/// Builds one [`QueryRule`] with default settings.
pub(crate) fn named_query(query: RyoQlQuery) -> QueryRule {
    QueryRule {
        observations: Vec::new(),
        query,
        applicability: RuleApplicability::Always,
        parameters: BTreeMap::new(),
        path_filter: RulePathFilter::default(),
    }
}

/// Builds a deterministic request with one `line_count` rule over `sources`.
pub(crate) fn single_rule_request(sources: Vec<(&str, &str)>) -> BatchQueryRequest {
    let mut rules = BTreeMap::new();
    let _prev = rules.insert(
        rule_id(WrittenText::from("r1".to_owned())),
        named_query(line_count_query()),
    );
    let case_sources = sources
        .into_iter()
        .map(|(path, text)| InlineSource {
            path: FilePath::from(path.to_owned()),
            source: QuerySourceBody(text.to_owned()),
            permission: ExecutableMode::PosixNotExecutable,
        })
        .collect();
    given_request(rules, case_sources)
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

/// Builds a `PipelineDomain` bound to `route` and `kit`.
pub(crate) fn test_domain<Rt, I>(
    route: Rt,
    kit: I,
) -> PipelineDomain<
    ScopeAdmission<
        impl AdmitServicePort,
        ScopeKeys<Arc<impl AnswerCodecServicePort>, impl KeyInputsServicePort>,
    >,
    FixturePlanning<
        Rt,
        impl EnginePlanServicePort,
        impl CatalogServicePort + Send + Sync,
        impl BatchDecodeServicePort<Kit = I>,
    >,
>
where
    Rt: RouteServicePort,
    I: Instruments,
{
    let cat = catalog_factory::catalog(kit.clone());
    let admit = admit_factory::new(kit.clone());
    let answer_codec = Arc::new(answer_codec_factory::new(kit.clone()));
    let key_inputs = key_inputs_factory::new(answer_codec_factory::new(kit.clone()), kit.clone());
    let batch_decode = batch_decode_factory::new(
        decode_factory::new(ryo_engine::answers::factory::new(kit.clone()), kit.clone()),
        kit.clone(),
    );
    let engine_plan = engine_plan_factory::new(
        catalog_factory::catalog(kit.clone()),
        catalog_factory::description(kit.clone()),
        admit_factory::new(kit.clone()),
        route_factory::new(kit.clone()),
        kit.clone(),
    );
    let catalog_snapshot = ryo_engine::scan::concepts::catalog_snapshot::factory::new(
        catalog_factory::catalog(kit.clone()),
        kit,
    )
    .capture();
    PipelineDomain {
        admission: ScopeAdmission {
            admit,
            keys: ScopeKeys {
                answer_codec,
                key_inputs,
            },
        },
        planning: Planning {
            routing: PipelineRouting { route, engine_plan },
            answers: PipelineAnswers {
                catalog: cat,
                batch_decode,
                catalog_snapshot,
            },
        },
    }
}

/// Options configuring [`build_custom_use_case`] for unified `query` and `rows` unit proofs.
pub(crate) struct HarnessOptions {
    /// Findings cache fake shared across runs.
    pub(crate) cache: CacheFake,
    /// In-memory corpus files for `Corpus::Disk` / `rows` calls.
    pub(crate) corpus_files: Vec<CorpusFile>,
    /// Refusal response returned by `RefusalFake`.
    pub(crate) refusal: RefusalAttribution,
    /// Scripted per-file scan behavior.
    pub(crate) behavior: ScanBehavior,
    /// When true, configures an unavailable scheduler.
    pub(crate) fail_scheduler: bool,
    /// Memory probe fake for `rows` and `check_budget`.
    pub(crate) memory: MemoryFake,
    /// Row retention policy.
    pub(crate) row_keeping: RowKeeping,
    /// Unclaimed non-code file policy.
    pub(crate) unclaimed: UnclaimedPolicy,
}

impl Default for HarnessOptions {
    fn default() -> Self {
        Self {
            cache: CacheFake::new(),
            corpus_files: Vec::new(),
            refusal: RefusalAttribution::Unspanned,
            behavior: ScanBehavior::EmitByteLength,
            fail_scheduler: false,
            memory: MemoryFake::with_bytes(MemoryBytes::from(u64::MAX), MemoryBytes::from(0_u64)),
            row_keeping: RowKeeping::OnePerKey,
            unclaimed: UnclaimedPolicy::Ignore,
        }
    }
}

/// Function-pointer type for default empty custom-headings hook in [`UseCaseParts`].
pub(crate) type DefaultHeadingsHook = fn(&RyoQlQuery) -> Result<Vec<ColumnName>, QueryDiagnostic>;

/// Bundle of collaborators ready to pass directly into `super::factory::new`.
pub(super) struct UseCaseParts<E, R> {
    /// Pipeline and its publication guard.
    pub(super) execution: E,
    /// Column selection and row decoding.
    pub(super) rows: R,
    /// Measurement recorder.
    pub(crate) instruments: Recorder,
    /// Shared scan counter.
    pub(crate) scans: Arc<AtomicUsize>,
    /// Shared load counter.
    pub(crate) loads: Arc<AtomicUsize>,
}

/// Builds collaborators for `options` and `headings_fn` ready for `super::factory::new`.
fn build_use_case_parts<H>(
    options: HarnessOptions,
    headings_fn: Option<H>,
) -> UseCaseParts<
    QueryExecution<impl BatchServicePort, impl BudgetServicePort>,
    RowProjection<SelectedHeadings<impl QueryHeadingsOutboundPort, H>, impl DecodeServicePort>,
>
where
    H: Fn(&RyoQlQuery) -> Result<Vec<ColumnName>, QueryDiagnostic> + Send + Sync,
{
    let rec = Recorder::default();
    let route = route_factory::new(rec.clone());
    let cross_file = fake_cross_file(rec.clone());
    let scan = FakeScan::for_ports(&cross_file, &route, options.behavior, rec.clone());
    let scans = Arc::clone(&scan.scans);
    let load = CountingKernelLoad::new();
    let loads = Arc::clone(&load.calls);
    let domain = test_domain(route, rec.clone());
    let core = CorePipelineParts {
        engines: Engines { scan, cross_file },
        rules: RuleSelection {
            language: EmptyLanguage::default(),
            loading: Loading {
                load,
                path_globs: globset_globs::new(rec.clone()),
            },
        },
    };
    let corpus = Arc::new(SelectedCorpus::<CorpusFake, CorpusFake>::Memory(
        CorpusFake::from_files(options.corpus_files),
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
        cache: SelectedCache::<CacheFake, CacheFake, CacheFake>::Memory(options.cache),
    };
    let scheduler = if options.fail_scheduler {
        SelectedScheduler::<Arc<SchedulerFake>, Arc<SchedulerFake>>::Unavailable(
            SchedulerFailure::from("the fake was told to fail".to_owned()),
        )
    } else {
        SelectedScheduler::<Arc<SchedulerFake>, Arc<SchedulerFake>>::Sequential(Arc::new(
            SchedulerFake::with_workers(WorkerCount::from(1_u32)),
        ))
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
                    RefusalFake::answering(Refusal::from(options.refusal)),
                ),
        },
        scheduler,
    };
    let pipeline = pipeline_factory::new(
        core,
        storage,
        runtime,
        domain,
        options.row_keeping,
        options.unclaimed,
        rec.clone(),
    );
    let decode = decode_factory::new(ryo_engine::answers::factory::new(rec.clone()), rec.clone());
    let budget = budget_factory::new(
        SelectedMemory::Port(options.memory),
        BudgetLimit::Probed,
        rec.clone(),
    );
    let headings = match headings_fn {
        Some(func) => SelectedHeadings::Custom(func),
        None => SelectedHeadings::Port(empty_headings::new(rec.clone())),
    };
    UseCaseParts {
        execution: QueryExecution { pipeline, budget },
        rows: RowProjection { headings, decode },
        instruments: rec,
        scans,
        loads,
    }
}

/// Builds default collaborators for direct `super::factory::new` invocation in contract tests.
pub(super) fn default_use_case_parts() -> UseCaseParts<
    QueryExecution<impl BatchServicePort, impl BudgetServicePort>,
    RowProjection<
        SelectedHeadings<impl QueryHeadingsOutboundPort, DefaultHeadingsHook>,
        impl DecodeServicePort,
    >,
> {
    build_use_case_parts(HarnessOptions::default(), None::<DefaultHeadingsHook>)
}

/// Constructs a `QueryUseCase` wired with `cache`, `refusal`, and `behavior`.
pub(crate) fn build_use_case(
    cache: CacheFake,
    refusal: RefusalAttribution,
    behavior: ScanBehavior,
) -> QueryHarness<impl QueryUseCase> {
    build_custom_use_case(
        HarnessOptions {
            cache,
            refusal,
            behavior,
            ..HarnessOptions::default()
        },
        None::<DefaultHeadingsHook>,
    )
}

/// Constructs a fully customizable `QueryUseCase` harness covering both `query` and `rows` modes.
pub(crate) fn build_custom_use_case<H>(
    options: HarnessOptions,
    headings_fn: Option<H>,
) -> QueryHarness<impl QueryUseCase>
where
    H: Fn(&RyoQlQuery) -> Result<Vec<ColumnName>, QueryDiagnostic> + Send + Sync,
{
    let parts = build_use_case_parts(options, headings_fn);
    let use_case = super::factory::new(
        parts.execution.pipeline,
        parts.rows.headings,
        parts.rows.decode,
        parts.execution.budget,
        parts.instruments,
    );
    QueryHarness {
        use_case,
        scans: parts.scans,
        loads: parts.loads,
    }
}

/// Routing, catalog, and answer services shared across a session.
type FixturePlanning<R, E, C, D> = Planning<PipelineRouting<R, E>, PipelineAnswers<C, D>>;
