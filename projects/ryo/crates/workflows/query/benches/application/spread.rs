//! Replay the `spread` application service across all four corpora with two real closed groups.

use crate::application::pipeline::ReplayMissing;
use crate::fake_store::Store as ReplayStore;
use crate::outbound::corpus::memory::{InnerOff, expected_lines, load_corpus, matches_rows};
use instrumentation::Instruments;
use ryo_engine::{
    AbsentWord, BindingLayout, BindingPlace, ClosedPopulations, ClosedRule, CrossFile as _,
    CrossFileEnv, CrossFileParts, CrossFileRequest, CrossFileRun, CrossFileService, FileBytes,
    Handovers, ProjectAuthority, ProjectInputs, ProjectRoot, RequestFile, RequestPlace, RowKeeping,
    ScanBinding, UnboundedBudget,
};
use ryo_language::FileTrees;
use ryo_language::{
    FilePath, FileProject, GivenProjectInventory, ObservedEntries, ObservedEntryState,
    ProjectSearchScope, RootPath, SourcePath, SymbolTableService,
};
use ryo_operators::{
    CompareService, KernelsService, OperatorCall, OperatorCatalogService, Prepare as _,
    PrepareService, RelationInput, RuleOrdinal, RunService, StepNumber, StepScope, StopsService,
};
use ryo_plan::lower::service::{LowerEnv, LowerParts, LowerService};
use ryo_plan::partition::service::PartitionService;
use ryo_plan::passes::service::PassesService;
use ryo_plan::{ArgumentsService, OperatorsService, ParsersService, TextOpsService};
use ryo_plan::{
    lower::interface::Lower as _,
    lower::types::{
        BindingNumber, BindingSlice, EmitSubject, Plan, PlanEmit, PlanRelation, PlannedRule,
        RelationSource, RuleEmit, WorkerRule,
    },
    partition::types::{RuleCut, RuleSlice},
};
use ryo_programs::{
    Admission, AdmittedRule, HostFiles, HostSlicing, InventoryNeed, LayoutUse, LoadEntry, Programs,
    RuleCoverage, programs,
};
use ryo_query::domain::route::types::RequestHosts;
use ryo_query::inbound::use_cases::query::interface::QueryFactoryServicePort as _;
use ryo_query::outbound::scheduler::factory::rayon as rayon_scheduler;
use ryo_query::outbound::scheduler::types::WorkersAsked;
use ryo_relations::{
    CatalogService, DescriptionService, TermsService, catalog::interface::Catalog as _,
    catalog::types::Relation, cells::types::FileId, description::types::RelationName,
};
use ryo_replay::{Capture, OperationId, OracleChecks, Preparation, ReplayCase, ReplayError};
use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_symbols::lookup::types::{FrozenDictionary, TextBytes};
use ryo_table::table::{
    schema::{ColumnNumber, Shape},
    types::{ColumnName, Count, ShapeColumn},
};
use std::marker::PhantomData;
use std::path::Path;

/// Lowering environment for `SpreadReplay`.
struct SpreadLowerEnv {
    /// Source of relation descriptions.
    catalog: CatalogService,
    /// Operators available for logical merging.
    operators: OperatorCatalogService<InnerOff>,
    /// Recorder for merge and normalization.
    instruments: InnerOff,
}
impl LowerEnv for SpreadLowerEnv {
    type Expand = ryo_plan::ExpansionService<
        CatalogService,
        OperatorCatalogService<InnerOff>,
        ArgumentsService<InnerOff>,
        OperatorsService<
            ArgumentsService<InnerOff>,
            ParsersService<ArgumentsService<InnerOff>, InnerOff>,
            TextOpsService<
                ArgumentsService<InnerOff>,
                ParsersService<ArgumentsService<InnerOff>, InnerOff>,
                InnerOff,
            >,
            InnerOff,
        >,
        InnerOff,
    >;
    type KindCheck = ryo_plan::KindCheckService<CatalogService, CompareService<InnerOff>, InnerOff>;
    type Typing = ryo_plan::TypingService<
        CatalogService,
        DescriptionService,
        TermsService,
        ryo_plan::factory::QuerySessions<InnerOff>,
    >;
    type Passes = PassesService<InnerOff>;
    type Partition = PartitionService<InnerOff>;
    type Instruments = InnerOff;
}

impl ryo_plan::lower::interface::MergeSessionsServicePort for SpreadLowerEnv {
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

/// Use the replay's chosen scalar and operator collections for each worker.
fn build_spread_kernels<D>(dictionaries: D) -> KernelsService<CompareService<InnerOff>, InnerOff, D>
where
    D: ryo_language::Dictionaries<Instruments = InnerOff>,
{
    let functions = ryo_operators::FunctionItems::all();
    let compare = CompareService::new(functions.clone(), InnerOff);
    KernelsService::new(
        &OperatorCatalogService::new(ryo_operators::OperatorItems::all(), InnerOff),
        compare,
        dictionaries,
        InnerOff,
    )
}

/// Builds the concrete [`LowerService`] used to construct the spread replay fixtures.
fn build_spread_lower() -> LowerService<SpreadLowerEnv> {
    ryo_plan::factory::new(LowerParts {
        sessions: SpreadLowerEnv {
            catalog: CatalogService,
            operators: OperatorCatalogService::new(ryo_operators::OperatorItems::all(), InnerOff),
            instruments: InnerOff,
        },
        expand: {
            let arguments = ArgumentsService::new(InnerOff);
            let parsers = ParsersService::new(arguments.clone(), InnerOff);
            let text = TextOpsService::new(arguments.clone(), parsers.clone(), InnerOff);
            let calls = OperatorsService::new(arguments.clone(), parsers, text, InnerOff);
            ryo_plan::ExpansionService::new(
                CatalogService,
                OperatorCatalogService::new(ryo_operators::OperatorItems::all(), InnerOff),
                arguments,
                calls,
                InnerOff,
            )
        },
        kind_check: ryo_plan::KindCheckService::new(
            CatalogService,
            CompareService::new(ryo_operators::FunctionItems::all(), InnerOff),
            InnerOff,
        ),
        typing: ryo_plan::factory::new((
            CatalogService,
            DescriptionService,
            TermsService,
            ryo_plan::factory::QuerySessions(InnerOff),
        ))
        .typing(),
        passes: PassesService::new(InnerOff),
        partition: PartitionService::new(InnerOff),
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
                bases: Box::from([ryo_programs::ProgramBase {
                    name: file_package_name(),
                    input: RelationInput::from(0_u32),
                    node: ryo_operators::PlanNodeId::from(0_u32),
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
    programs(frozen, absent, vec![plan], entries)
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

impl ryo_engine::CrossFileSource for ReplayEmptyProject {
    fn read_bytes(&self, _path: SourcePath<'_>) -> ryo_engine::ProjectSource {
        ryo_engine::ProjectSource::Unavailable
    }
}

/// `CrossFileEnv` wiring the scheduler-backed spread.
struct ReplaySpreadEnv<S, D, Trees>(PhantomData<(S, D, Trees)>);

impl<S, Trees: FileTrees, D: ryo_language::Dictionaries<Instruments = InnerOff>> CrossFileEnv
    for ReplaySpreadEnv<S, D, Trees>
where
    S: ryo_engine::CrossFileSpread<ReplayStore> + 'static,
{
    type Trees = Trees;
    type Dictionaries = D;
    type Language = ryo_language::LanguagePortService<InnerOff>;
    type Stores = ReplayStore;
    type Host = RequestHosts;
    type Catalog = CatalogService;
    type Description = DescriptionService;
    type Operators = OperatorCatalogService<InnerOff>;
    type Populations = ryo_engine::ProjectPopulationFactory<
        ryo_engine::ProjectPopulationService<
            Self::Language,
            Self::Stores,
            Self::Catalog,
            Self::Description,
            Self::Symbols,
            Self::Instruments,
            Self::Projector,
            Self::Dictionaries,
        >,
    >;
    type Symbols = SymbolTableService;
    type Projector = ryo_relations::form::service::FormService<
        ryo_relations::cells::service::RowEncoder<Self::Instruments>,
        ryo_relations::row_writer::service::RowWriterService<Self::Instruments>,
        Self::Instruments,
    >;
    type Run = RunService<
        KernelsService<CompareService<InnerOff>, InnerOff, D>,
        StopsService<InnerOff>,
        InnerOff,
    >;
    type Locate = Trees::Locate;
    type Spread = S;
    type Budget = UnboundedBudget<InnerOff>;
    type Missing = ReplayMissing;
    type Instruments = InnerOff;
}

/// Prepared state for [`SpreadReplay`].
pub(crate) struct SpreadState<I> {
    /// Corpus file paths.
    file_paths: ryo_query::SortedPaths,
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

/// Verify evidence and the answer of every scheduled shard, including empty results.
fn verify_spread(answers: &ryo_engine::CrossFileAnswers<ReplayStore>) -> Result<(), ReplayError> {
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
        let fixture = load_corpus(capture)?;
        let expected = expected_lines(capture, "query.spread\t")?;
        let file_paths: Vec<FilePath> = fixture
            .files
            .iter()
            .map(|file| FilePath::from(file.path.clone()))
            .collect();
        // ProjectInputs numbers its inventory in path order before assigning file IDs.
        let file_paths = ryo_query::SortedPaths::from(file_paths);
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
        let sched = rayon_scheduler(WorkersAsked::from(2_u32), state.kit.clone());
        let trees = ryo_language::testing::trees::factory::new(InnerOff);
        let service = CrossFileService::new(CrossFileParts::<ReplaySpreadEnv<_, _, _>> {
            language: ryo_language::LanguagePortService::new(
                ryo_language::Languages::default(),
                InnerOff,
            ),
            dictionaries: ryo_symbols::factory::new(InnerOff),
            trees: trees.clone(),
            stores: ReplayStore,
            catalog: CatalogService,
            description: DescriptionService,
            operators: OperatorCatalogService::new(ryo_operators::OperatorItems::all(), InnerOff),
            populations: ryo_engine::ProjectPopulationFactory::default(),
            symbols: SymbolTableService,
            run: RunService::new(
                build_spread_kernels(ryo_symbols::factory::new(InnerOff)),
                StopsService::new(ryo_operators::FunctionItems::all(), InnerOff),
                InnerOff,
            ),
            locate: trees.locate(),
            spread: ryo_query::factory::new((sched, state.kit.clone())).spread(),
            budget: UnboundedBudget::new(InnerOff),
            missing: ReplayMissing,
            projector: ryo_relations::form::service::FormService::new(
                ryo_relations::cells::service::RowEncoder::new(InnerOff),
                ryo_relations::row_writer::service::RowWriterService::new(InnerOff),
                InnerOff,
            ),
            instruments: InnerOff,
        });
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
        verify_spread(&answers)?;
        let order: Vec<String> = answers
            .rules
            .iter()
            .map(|entry| format!("{}:{}", u32::from(entry.request), u32::from(entry.rule)))
            .collect();
        Ok(vec![format!(
            "query.spread\tfiles={}\tanswers={}\torder={}",
            state.file_paths.as_ref().len(),
            answers.rules.len(),
            order.join(",")
        )])
    }

    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        match actual {
            Ok(rows) => matches_rows(checks, "query.spread summary", expected, &rows),
            Err(err) => checks.check("query.spread summary", Err(err)),
        }
    }
}
