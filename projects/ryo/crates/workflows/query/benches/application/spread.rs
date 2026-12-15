//! Replay the `spread` application service across all four corpora with two real closed groups.
use crate::application::pipeline::ReplayMissing;
use crate::fake_store::Store as ReplayStore;
use crate::outbound::corpus::memory;
use crate::outbound::corpus::memory::InnerOff;
use instrumentation::Instruments;
use ryo_engine::completeness::types::CompletenessInputs;
use ryo_engine::cross_file::interface::RuleBudgetServicePort;
use ryo_engine::selection::interface::SelectionServicePort as _;
use ryo_engine::{
    AbsentWord, BindingLayout, BindingPlace, ClosedPopulations, ClosedRule, CompletenessParts,
    CrossFileAnswers, CrossFileEnv, CrossFileParts, CrossFileRequest, CrossFileRun,
    CrossFileServicePort as _, CrossFileSource, CrossFileSpread, FileBytes, Handovers,
    PopulationParts, ProjectAuthority, ProjectInputs, ProjectRoot, ProjectSource,
    ProjectSourceParts, RequestFile, RequestPlace, RowKeeping, ScanBinding,
};
use ryo_language::{
    Dictionaries, FilePath, FileProject, FileTrees, GivenProjectInventory, LanguagePortService,
    Languages, ObservedEntries, ObservedEntryState, ProjectSearchScope, RootPath, SourcePath,
    SymbolTableService,
};
use ryo_operators::prefix::interface::PrefixServicePort;
use ryo_operators::worker::interface::WorkerServicePort as _;
use ryo_operators::{
    CompareService, FunctionItems, KernelsService, OperatorCall, OperatorCatalogService,
    OperatorItems, PlanNodeId, Prepare as _, PrepareService, RelationInput, RuleOrdinal,
    RunService, StepNumber, StepScope, StopsService,
};
use ryo_plan::KindCheckService;
use ryo_plan::lower::interface::{LowerServicePort, MergeServicePort, MergeSessionsServicePort};
use ryo_plan::lower::types::{
    BindingNumber, BindingSlice, EmitSubject, LowerParts, Plan, PlanEmit, PlanRelation,
    PlannedRule, RelationSource, RuleEmit, WorkerRule,
};
use ryo_plan::partition::types::{RuleCut, RuleSlice};
use ryo_programs::{
    Admission, AdmittedRule, HostFiles, HostSlicing, InventoryNeed, LayoutUse, LoadEntry,
    ProgramBase, Programs, RuleCoverage,
};
use ryo_query::SortedPaths;
use ryo_query::domain::route::types::RequestHosts;
use ryo_query::inbound::use_cases::query::interface::QueryFactoryServicePort as _;
use ryo_query::outbound::scheduler::factory as scheduler_factory;
use ryo_query::outbound::scheduler::types::WorkersAsked;
use ryo_relations::catalog::interface::Catalog as _;
use ryo_relations::catalog::types::Relation;
use ryo_relations::cells::service::RowEncoder;
use ryo_relations::cells::types::FileId;
use ryo_relations::description::types::RelationName;
use ryo_relations::form::service::FormService;
use ryo_relations::row_writer::service::RowWriterService;
use ryo_relations::{CatalogService, DescriptionService};
use ryo_replay::{Capture, OperationId, OracleChecks, Preparation, ReplayCase, ReplayError};
use ryo_symbols::lookup::types::{FrozenDictionary, TextBytes};
use ryo_table::table::schema::{ColumnNumber, Shape};
use ryo_table::table::types::{ColumnName, Count, ShapeColumn};
use std::marker::PhantomData;
use std::path::Path;
use std::sync::Arc;

/// Lowering environment for `SpreadReplay`.
struct SpreadLowerEnv {
    /// Source of relation descriptions.
    catalog: CatalogService,
    /// Operators available for logical merging.
    operators: OperatorCatalogService<InnerOff>,
    /// Recorder for merge and normalization.
    instruments: InnerOff,
}

impl MergeSessionsServicePort for SpreadLowerEnv {
    fn merge(&self) -> impl MergeServicePort {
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

/// Use the replay's chosen scalar and operator collections for each worker.
fn build_spread_kernels<D>(dictionaries: D) -> KernelsService<CompareService<InnerOff>, InnerOff, D>
where
    D: Dictionaries<Instruments = InnerOff>,
{
    let functions = FunctionItems::all();
    let compare = CompareService::new(functions.clone(), InnerOff);
    KernelsService::new(
        &OperatorCatalogService::new(OperatorItems::all(), InnerOff),
        compare,
        dictionaries,
        InnerOff,
    )
}

/// Builds the concrete lowerer used to construct the spread replay fixtures.
fn build_spread_lower() -> impl LowerServicePort {
    ryo_plan::factory::new(LowerParts {
        sessions: SpreadLowerEnv {
            catalog: CatalogService,
            operators: OperatorCatalogService::new(OperatorItems::all(), InnerOff),
            instruments: InnerOff,
        },
        expand: {
            let arguments = ryo_plan::factory::new(InnerOff).arguments();
            let parsers = ryo_plan::factory::new((arguments.clone(), InnerOff)).parsers();
            let text =
                ryo_plan::factory::new((arguments.clone(), parsers.clone(), InnerOff)).text_ops();
            let calls = ryo_plan::factory::new((arguments.clone(), parsers, text, InnerOff))
                .operator_calls();
            ryo_plan::factory::new((
                CatalogService,
                OperatorCatalogService::new(OperatorItems::all(), InnerOff),
                arguments,
                calls,
                InnerOff,
            ))
            .expansion()
        },
        kind_check: KindCheckService::new(
            CatalogService,
            CompareService::new(FunctionItems::all(), InnerOff),
            InnerOff,
        ),
        typing: ryo_plan::factory::new((
            ryo_relations::factory::new(InnerOff),
            ryo_plan::factory::new(InnerOff).sessions(),
        ))
        .typing(),
        passes: ryo_plan::factory::new(InnerOff).passes(),
        partition: ryo_plan::factory::new(InnerOff).partition(),
        instruments: InnerOff,
    })
    .lower()
}

/// Resolve the relation through the same catalog used to shape the prepared base.
fn file_package_name() -> RelationName {
    RelationName::from(<&str>::from(CatalogService.name(Relation::FilePackage)).to_owned())
}

/// Builds a two-rule project-only `Programs` so `SpreadReplay` exercises real multi-shard fan-out.
fn build_replay_spread_programs() -> Programs {
    let lower = build_spread_lower();
    let prepare = PrepareService::new(
        build_spread_kernels(ryo_symbols::factory::new(InnerOff)),
        ryo_symbols::factory::new(InnerOff),
        InnerOff,
    );
    let dict_service = ryo_symbols::factory::new(InnerOff);
    let mut dict = dict_service.layer(&FrozenDictionary::default());
    let _empty = dict_service.intern(&mut dict, TextBytes::from(&[][..]));
    let absent = dict_service.reserve(&mut dict, TextBytes::from(&[][..]));
    let cols: Vec<ShapeColumn> = CatalogService
        .columns(Relation::FilePackage)
        .iter()
        .map(|&column| ShapeColumn {
            name: ColumnName::from(<&str>::from(CatalogService.column_name(column)).to_owned()),
            kind: CatalogService.kind(column),
        })
        .collect();
    let relations = vec![PlanRelation {
        name: file_package_name(),
        source: RelationSource::Catalog(Relation::FilePackage),
        shape: Shape::from(cols),
    }];
    let make_rule = |ord: u32| PlannedRule {
        rule: RuleOrdinal::from(ord),
        steps: vec![OperatorCall::Base(RelationInput::from(0_u32))],
        emit: RuleEmit::Written(PlanEmit {
            step: StepNumber::from(0_usize),
            subject: EmitSubject::from("path".to_owned()),
            key: vec![ColumnName::from("path".to_owned())],
            subject_column: ColumnNumber::from(0_u32),
        }),
        cut: RuleCut::ProjectOnly,
        slice: RuleSlice::Unsliced,
        scopes: vec![StepScope::CrossFile],
    };
    let rules = vec![make_rule(0_u32), make_rule(1_u32)];
    let plan = Plan {
        indices: [
            (RuleOrdinal::from(0_u32), Count::from(0_usize)),
            (RuleOrdinal::from(1_u32), Count::from(1_usize)),
        ]
        .into_iter()
        .collect(),
        relations: relations.clone(),
        rules: rules.clone(),
        unplanned: Vec::new(),
    };
    let mut entries = Vec::with_capacity(rules.len());
    for (idx, planned) in rules.iter().enumerate() {
        let worker = [WorkerRule {
            rule: planned.rule,
            binding: BindingNumber(Count::from(idx)),
            slice: BindingSlice::Ordinary,
            given: Vec::new(),
        }];
        let prepared = lower.logical(&plan, &worker, |logical, _| {
            prepare
                .prepare(logical, &[], &mut dict)
                .expect("prepare spread replay rule")
        });
        entries.push(LoadEntry {
            rule: planned.rule,
            result: Ok(AdmittedRule {
                plan: prepared,
                bases: Box::from([ProgramBase {
                    name: file_package_name(),
                    input: RelationInput::from(0_u32),
                    node: PlanNodeId::from(0_u32),
                }]),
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
                        emit: StepScope::CrossFile,
                        frontiers: Box::new([]),
                        reads: Box::from([file_package_name()]),
                        negative_file: Box::new([]),
                        negative_project: Box::new([]),
                    },
                )],
            }),
        });
    }
    let frozen = dict_service.freeze(dict);
    ryo_programs::programs(frozen, absent, vec![plan], entries)
}

/// Minimal `FileProject` double for `SpreadReplay`.
struct ReplayEmptyProject(ProjectSearchScope);

impl FileProject for ReplayEmptyProject {
    fn entry(&self, _path: &Path) -> ObservedEntryState {
        ObservedEntryState::Missing
    }
    fn entries(&self, _paths: &[FilePath]) -> ObservedEntries {
        ObservedEntries::new(Vec::new())
    }
    fn search_scope(&self) -> &ProjectSearchScope {
        &self.0
    }
}

impl CrossFileSource for ReplayEmptyProject {
    fn read_bytes(&self, _path: SourcePath<'_>) -> ProjectSource {
        ProjectSource::Unavailable
    }
}

/// `CrossFileEnv` wiring the scheduler-backed spread.
struct ReplaySpreadEnv<Prefix, B, S, D, Trees>(PhantomData<(Prefix, B, S, D, Trees)>);

impl<
    Prefix: PrefixServicePort + 'static,
    B: RuleBudgetServicePort + 'static,
    S,
    Trees: FileTrees,
    D: Dictionaries<Instruments = InnerOff>,
> CrossFileEnv for ReplaySpreadEnv<Prefix, B, S, D, Trees>
where
    S: CrossFileSpread<ReplayStore> + 'static,
{
    type Trees = Trees;
    type Dictionaries = D;
    type Language = LanguagePortService<InnerOff>;
    type Stores = ReplayStore;
    type Host = RequestHosts;
    type Catalog = CatalogService;
    type Operators = OperatorCatalogService<InnerOff>;
    type Symbols = SymbolTableService;
    type Projector = FormService<
        RowEncoder<Self::Instruments>,
        RowWriterService<Self::Instruments>,
        Self::Instruments,
    >;
    type Run = RunService<
        KernelsService<CompareService<InnerOff>, InnerOff, D>,
        StopsService<InnerOff, Prefix>,
        InnerOff,
    >;
    type Locate = Trees::Locate;
    type Spread = S;
    type Budget = B;
    type Missing = ReplayMissing;
    type Instruments = InnerOff;
}

/// Prepared state for [`SpreadReplay`].
pub(crate) struct SpreadState<I> {
    /// Corpus file paths.
    file_paths: SortedPaths,
    /// Pre-built two-group closed `Programs`.
    programs: Programs,
    /// Recording measurement kit.
    kit: I,
}

/// Replay case for the scheduler-backed spread.
pub(crate) struct SpreadReplay<I>(PhantomData<I>);

/// Builds the two scan bindings used by the replay cross-file spread case.
fn replay_spread_bindings() -> [ScanBinding; 2] {
    [
        ScanBinding {
            load: Count::from(0_usize),
            rule: RuleOrdinal::from(0_u32),
            slice: BindingSlice::Ordinary,
            hosted: Box::new([]),
            layout: BindingLayout::NoneNeeded,
            given: Box::new([]),
        },
        ScanBinding {
            load: Count::from(0_usize),
            rule: RuleOrdinal::from(1_u32),
            slice: BindingSlice::Ordinary,
            hosted: Box::new([]),
            layout: BindingLayout::NoneNeeded,
            given: Box::new([]),
        },
    ]
}

/// Builds one replay [`RequestFile`] per fixture path.
fn replay_request_files(paths: &[FilePath]) -> Vec<RequestFile<'_>> {
    paths
        .iter()
        .enumerate()
        .map(|(idx, path)| RequestFile::Read {
            file: FileId::from(u32::try_from(idx).unwrap_or(u32::MAX)),
            path: SourcePath::from(path.as_ref()),
            bytes: FileBytes::from(&b"hello"[..]),
        })
        .collect()
}

/// Check the shard evidence before reporting ordered rule results.
fn spread_summary(
    answers: &CrossFileAnswers<ReplayStore>,
    file_count: usize,
) -> Result<Vec<String>, ReplayError> {
    verify_spread(answers)?;
    let order: Vec<String> = answers
        .rules
        .iter()
        .map(|entry| format!("{}:{}", u32::from(entry.request), u32::from(entry.rule)))
        .collect();
    Ok(vec![format!(
        "query.spread\tfiles={}\tanswers={}\torder={}",
        file_count,
        answers.rules.len(),
        order.join(",")
    )])
}

/// Verify evidence and the answer of every scheduled shard, including empty results.
fn verify_spread(answers: &CrossFileAnswers<ReplayStore>) -> Result<(), ReplayError> {
    if !answers.unread.is_empty()
        || answers.dependencies.len() != answers.rules.len()
        || answers
            .dependencies
            .iter()
            .zip(&answers.rules)
            .any(|(dep, rule)| {
                dep.request != rule.request || !dep.observed.is_empty() || !dep.consulted.is_empty()
            })
    {
        return Err(ReplayError::new(format!(
            "unexpected spread evidence: {answers:?}"
        )));
    }
    for entry in &answers.rules {
        if !matches!(&entry.answer, ryo_engine::RuleAnswer::Empty { partial } if partial.is_empty())
            || !entry.skipped.is_empty()
            || !entry.partial.is_empty()
        {
            return Err(ReplayError::new(format!(
                "expected complete empty spread answer, observed {entry:?}"
            )));
        }
    }
    Ok(())
}

impl<I> ReplayCase<I> for SpreadReplay<I>
where
    I: Instruments + 'static,
{
    const OPERATION: OperationId = OperationId::new("query.spread");
    type Prepared = SpreadState<I>;
    type Expected = Vec<String>;
    type Output<'a>
        = Result<Vec<String>, ReplayError>
    where
        Self::Prepared: 'a;

    fn prepare(
        capture: &Capture,
        kit: I,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let fixture = memory::load_corpus(capture)?;
        let expected = memory::expected_lines(capture, "query.spread\t")?;
        let file_paths: Vec<FilePath> = fixture
            .files
            .iter()
            .map(|file| FilePath::from(file.path.clone()))
            .collect();
        // ProjectInputs numbers its inventory in path order before assigning file IDs.
        let file_paths = SortedPaths::from(file_paths);
        Ok(Preparation {
            prepared: SpreadState {
                file_paths,
                programs: build_replay_spread_programs(),
                kit,
            },
            expected,
        })
    }

    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        // This replay owns the scheduler spread, not its engine caller. The enclosing engine
        // starts receive before spread and finishes cross_file after it. Keep both outside
        // the component clock. The workflow points test covers the shared recorder path.
        let sched = scheduler_factory::rayon(WorkersAsked::from(2_u32), state.kit.clone());
        let trees = ryo_language::testing::trees::factory::new(InnerOff);
        let prefix = ryo_operators::factory::new(InnerOff, trees.lookup().clone()).prefix();
        let sources = ProjectSourceParts {
            language: Arc::new(LanguagePortService::new(Languages::default(), InnerOff)),
            stores: Arc::new(ReplayStore),
            catalog: Arc::new(CatalogService),
            symbols: Arc::new(SymbolTableService),
            dictionaries: ryo_symbols::factory::new(InnerOff),
            instruments: InnerOff,
        };
        let coordinator = CrossFileParts::<ReplaySpreadEnv<_, _, _, _, _>, _, _> {
            trees: trees.clone(),
            completeness: CompletenessParts {
                runner: RunService::new(
                    build_spread_kernels(ryo_symbols::factory::new(InnerOff)),
                    StopsService::new(FunctionItems::all(), prefix, InnerOff),
                    InnerOff,
                ),
                operators: OperatorCatalogService::new(OperatorItems::all(), InnerOff),
                classifier: ryo_engine::factory::new(CompletenessInputs {
                    instruments: InnerOff,
                })
                .completeness(),
            },
            locate: trees.locate(),
            spread: ryo_query::factory::new((sched, state.kit.clone())).spread(),
            budget: ryo_engine::factory::new(InnerOff).budget(),
            missing: ReplayMissing,
            population: ryo_engine::factory::new(PopulationParts {
                description: DescriptionService,
                projector: FormService::new(
                    RowEncoder::new(InnerOff),
                    RowWriterService::new(InnerOff),
                    InnerOff,
                ),
                sources,
            })
            .population(),
        };
        let service = ryo_engine::factory::new(coordinator).cross_file();
        let root = RootPath::from("/repo".to_owned());
        let scope = ProjectSearchScope::Undeclared;
        let given = GivenProjectInventory::default();
        let observe = ReplayEmptyProject(scope.clone());
        let inv_files = replay_request_files(state.file_paths.as_ref());
        let bindings = replay_spread_bindings();
        let closed_a = [ClosedRule {
            binding: BindingPlace(Count::from(0_usize)),
            rule: RuleOrdinal::from(0_u32),
            rows: RowKeeping::EveryRow,
        }];
        let closed_b = [ClosedRule {
            binding: BindingPlace(Count::from(1_usize)),
            rule: RuleOrdinal::from(1_u32),
            rows: RowKeeping::EveryRow,
        }];
        let req_pair: [(u32, &[ClosedRule]); 2] = [(0_u32, &closed_a), (1_u32, &closed_b)];
        let requests: Vec<CrossFileRequest<'_, RequestHosts, ReplayEmptyProject>> = req_pair
            .into_iter()
            .map(|(req_idx, rules)| CrossFileRequest {
                programs: &state.programs,
                request: RequestPlace::from(req_idx),
                inputs: ProjectInputs {
                    root: &root,
                    authority: ProjectAuthority::Given,
                    root_check: ProjectRoot::Usable,
                    inventory: state.file_paths.as_ref(),
                    scope: &scope,
                    given_inventory: &given,
                    observe: &observe,
                },
                rules,
                inventory_files: &inv_files,
                files: &inv_files,
                hosted: &[],
            })
            .collect();
        let mut handover = service.handover(
            ryo_programs::symbols(&state.programs),
            AbsentWord::Known(ryo_programs::absent_word(&state.programs)),
            &[],
        );
        service.receive(&mut handover);
        let mut retained = ClosedPopulations::new();
        let answers = service
            .cross_file(
                CrossFileRun {
                    requests: &requests,
                    bindings: &bindings,
                    registered_work: Count::from(requests.len()),
                },
                Handovers(vec![handover]),
                &mut retained,
            )
            .map_err(|err| ReplayError::new(format!("{err:?}")))?;
        spread_summary(&answers, state.file_paths.as_ref().len())
    }

    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        match actual {
            Ok(rows) => memory::matches_rows(checks, "query.spread summary", expected, &rows),
            Err(err) => checks.check("query.spread summary", Err(err)),
        }
    }
}
