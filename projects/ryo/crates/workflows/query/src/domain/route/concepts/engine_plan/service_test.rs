//! Unit tests for `engine_plan::service` verifying `RuleCut::ProjectOnly` routing behavior, plus
//! shared real-engine test helpers used across `pipeline`, `query`, and `rows` regression proofs.

use super::service::{build_routed_shards, build_slot_plan};
use super::types::{RouteFileLength, SelectedRuleFiles};
use crate::domain::admit::types::{AdmittedRuleSpec, QueryApplicability};
use crate::domain::route::service_test::fake_store::Store as FakeStore;
use crate::domain::route::types::{ByteLength, FileIndex, RequestHosts, ShardBudget};
use instrumentation::Off;
use ryo_engine::{
    BindingPlace, ClausesService, CrossFileEnv, CrossFileParts, CrossFileService, ExactService,
    MissingContribution, PriceService, ProjectPopulation, ScanEnv, ScanParts, ScanService,
    ScreenEnv, ScreenParts, ScreenService, ScreeningPassEnv, ScreeningPassService, SerialSpread,
    UnboundedBudget, WholeFileOpeners, WitnessRunService,
};
use ryo_language::FileTrees;
use ryo_language::walk::interface::{WalkProviderServicePort, WalkUseCase};
use ryo_language::{
    AbsenceCause, Bytes, Cells as _, CellsService, Coverage, Demand, Dictionary, Expansions,
    FieldNames, FileCompleteness, FilePath, FileRelation, Fill, FillCompleteness, Fillers,
    FixedNames, Function, FunctionRow, KindBits, LanguageBuild, LanguageConnection, LanguageError,
    LanguageNumber, LanguagePort, LinkedName, LinkedNames, ManifestName, ManifestReading, NameText,
    NumberedWalk, ObservedEntries, Offset, OptionalCapability, ParseConfigurationIdentity,
    PrimaryFileRole, ProjectAnswer, ProjectEngine, ProjectEntries, ProjectError, ProjectFileRows,
    ProjectRequest, ProjectToRead, ProjectUse, Recognition, Resolved, RootPath, Rows,
    SkippedDirectory, SourcePath, SourceWords, Symbol, SymbolTableService, SyntaxCompleteness,
    TextBytes, TextCarriage, ToolMessage, TreeRead, UnknownName, UnknownReasons, WalkError,
    WalkKinds, WalkRequest, WalkVocabulary,
};
use ryo_operators::{
    ColumnSet, CompareService, KernelsService, LogicalNode, LogicalProgram, OperatorCall,
    OperatorCatalogService, PlanInput, PlanInputList, PlanNodeId, Prepare as _, PrepareService,
    RelationInput, RuleOrdinal, RunService, StepNumber, StepScope, StopsService,
};
use ryo_plan::lower::service::{LowerEnv, LowerParts};
use ryo_plan::partition::service::PartitionService;
use ryo_plan::passes::service::PassesService;
use ryo_plan::{ArgumentsService, OperatorsService, ParsersService, TextOpsService};
use ryo_plan::{
    LowerService,
    lower::interface::Lower as _,
    lower::types::{
        BindingNumber, BindingSlice, EmitSubject, Plan, PlanEmit, PlanRelation, PlannedRule,
        RelationSource, RuleEmit, RuleId, WorkerRule, WrittenText,
    },
    partition::types::{RuleCut, RuleSlice},
};
use ryo_programs::{
    Admission, AdmittedRule, Bind, BindEntry, BindRequest, BoundEmit, BoundPrograms, BoundRule,
    FilledRead, HostFiles, HostSlicing, InputSource, InventoryNeed, LayoutUse, LoadEntry,
    LoadRequest, LoadedRules, ProgramBase, Programs, RuleCoverage, RuleReads, bound_programs,
    load::interface::LoadServicePort, program_cut, program_emit, programs,
};
use ryo_relations::{
    CatalogService, DescriptionService, TermsService,
    catalog::interface::Catalog as _,
    catalog::types::{Provenance, Relation},
    cells::types::FileId,
    description::interface::Description as _,
    description::types::{KindVocabularies, LanguageName, RelationName},
};
use ryo_ryoql::{QueryView, RuleText, RyoQlQuery};
use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_symbols::lookup::types::{FrozenDictionary, TextId};
use ryo_table::table::interface::TableServicePort;
use ryo_table::table::{
    schema::{ColumnNumber, Shape},
    types::{ColumnName, Count, ShapeColumn},
};
use ryo_tree::tree_read::types::{Element, FieldCode, FileColumns};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::Path;
use std::sync::Arc;

const FULL_KIND_ROOT: u16 = 1;
const FULL_KIND_FUNC: u16 = 2;
const FULL_FIELD_NAME: u16 = 1;

fn catalog_shape(relation: Relation) -> Shape {
    Shape::from(
        CatalogService
            .columns(relation)
            .iter()
            .map(|&column| ShapeColumn {
                name: ColumnName::from(<&str>::from(CatalogService.column_name(column)).to_owned()),
                kind: CatalogService.kind(column),
            })
            .collect::<Vec<_>>(),
    )
}

fn make_spec(name: &str, query_text: &str) -> AdmittedRuleSpec {
    AdmittedRuleSpec {
        id: RuleId::try_from(WrittenText::from(name.to_owned())).expect("valid rule id"),
        query: RyoQlQuery::try_from(QueryView::from(query_text)).expect("valid query"),
        applicability: QueryApplicability::Always,
        parameters: BTreeMap::new(),
        include_patterns: Vec::new(),
        exclude_patterns: Vec::new(),
        observations: Vec::new(),
    }
}

fn make_entry(ord: u32, emit: StepScope) -> LoadEntry {
    LoadEntry {
        rule: RuleOrdinal::from(ord),
        result: Ok(AdmittedRule {
            plan: ryo_operators::PreparedProgram::default(),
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
                    emit,
                    frontiers: Box::new([]),
                    reads: Box::new([]),
                    negative_file: Box::new([]),
                    negative_project: Box::new([]),
                },
            )],
        }),
    }
}

fn build_mixed_cut_programs() -> Programs {
    let local_rule = PlannedRule {
        rule: RuleOrdinal::from(0_u32),
        steps: vec![OperatorCall::Base(RelationInput::from(0_u32))],
        emit: RuleEmit::Written(PlanEmit {
            step: StepNumber::from(0_usize),
            subject: EmitSubject::from("file".to_owned()),
            key: vec![ColumnName::from("span".to_owned())],
            subject_column: ColumnNumber::from(0_u32),
        }),
        cut: RuleCut::FileLocal,
        slice: RuleSlice::Unsliced,
        scopes: vec![StepScope::PerFile],
    };
    let project_rule = PlannedRule {
        rule: RuleOrdinal::from(1_u32),
        steps: vec![OperatorCall::Base(RelationInput::from(1_u32))],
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
    let plan = Plan {
        indices: HashMap::from([
            (RuleOrdinal::from(0_u32), Count::from(0_usize)),
            (RuleOrdinal::from(1_u32), Count::from(1_usize)),
        ]),
        relations: vec![
            PlanRelation {
                name: RelationName::from("filesystem.line".to_owned()),
                source: RelationSource::Catalog(Relation::FilesystemLine),
                shape: catalog_shape(Relation::FilesystemLine),
            },
            PlanRelation {
                name: RelationName::from("filesystem.file".to_owned()),
                source: RelationSource::Catalog(Relation::FilesystemFile),
                shape: catalog_shape(Relation::FilesystemFile),
            },
        ],
        rules: vec![local_rule, project_rule],
        unplanned: Vec::new(),
    };
    programs(
        FrozenDictionary::default(),
        TextId::from(0_u32),
        vec![plan],
        vec![
            make_entry(0_u32, StepScope::PerFile),
            make_entry(1_u32, StepScope::CrossFile),
        ],
    )
}

#[test]
fn build_routed_shards_omits_project_only_rules_while_keeping_them_in_closed_rules() {
    let loaded = build_mixed_cut_programs();
    let paths = [
        FilePath::from("README.md".to_owned()),
        FilePath::from("src/lib.ext".to_owned()),
    ];
    let slot_plan = build_slot_plan(&paths, Vec::new(), Count::from(2_usize), &loaded, &[]);
    assert_eq!(
        slot_plan.closed_rules.len(),
        1_usize,
        "ProjectOnly rule must be scheduled in closed_rules for CrossFileService"
    );
    assert_eq!(slot_plan.closed_rules[0].rule, RuleOrdinal::from(1_u32));

    let specs = [
        make_spec(
            "local_lines",
            "let rows = select * from \"filesystem.line\";\nemit rows subject file key(span);",
        ),
        make_spec(
            "project_files",
            "let rows = select path from \"filesystem.file\";\nemit rows subject path key(path);",
        ),
    ];
    let selected = [
        SelectedRuleFiles {
            files: BTreeSet::from([FileIndex::from(0_usize), FileIndex::from(1_usize)]),
        },
        SelectedRuleFiles {
            files: BTreeSet::from([FileIndex::from(0_usize), FileIndex::from(1_usize)]),
        },
    ];
    let routed = build_routed_shards(
        &[
            RouteFileLength(ByteLength::from(10_u64)),
            RouteFileLength(ByteLength::from(20_u64)),
        ],
        &specs,
        &selected,
        &loaded,
        slot_plan.scan_bindings.as_slice(),
        ShardBudget::from(2_usize),
    );
    assert_eq!(routed.selection_per_file.len(), 2_usize);
    assert_eq!(
        routed.selections.len(),
        1_usize,
        "identical per-file rule sets must deduplicate into one interned selection"
    );
    for &sel in &routed.selection_per_file {
        let enabled = routed
            .selections
            .get(usize::try_from(u32::from(sel)).unwrap_or(usize::MAX))
            .map_or(&[][..], Vec::as_slice);
        let bindings: Vec<BindingPlace> = enabled.iter().map(|rule| rule.binding).collect();
        assert_eq!(
            bindings,
            vec![BindingPlace(Count::from(0_usize))],
            "interned selection must contain only FileLocal bindings, never RuleCut::ProjectOnly"
        );
    }
}

/// Minimal test language recognizing `*.ext` files and declining unclaimed files (`README.md`).
#[derive(Clone)]
pub(crate) struct ExtWalk<D> {
    function: ExtFunctionItem<Off, D>,
}

/// Builds a new extension walk for each reader.
pub(crate) struct ExtWalkFactory<D>(D);

impl<D: ryo_language::Dictionaries<Instruments = Off>> ryo_language::WalkFactoryServicePort
    for ExtWalkFactory<D>
{
    type Worker = ExtWalk<D>;

    fn worker(&self) -> Self::Worker {
        ExtWalk {
            function: ExtFunctionItem {
                instruments: Off,
                dictionaries: self.0.clone(),
            },
        }
    }
}

pub(crate) struct ExtFileState<'f> {
    tree: &'f FileColumns,
    file: FileId,
    source: &'f [u8],
}

#[derive(Clone)]
struct ExtFunctionItem<I, D> {
    dictionaries: D,
    instruments: I,
}

ryo_language::fills! {
    ExtFunctionItem<I, D: ryo_language::Dictionaries> => Function, file<'f>(ExtFileState<'f>) |file, words, rows, _kit, worker| {
        for &at in &file.tree[KindBits::from(FULL_KIND_FUNC)] {
            let span = Element::from((file.tree, at)).span;
            let start = usize::try_from(u32::from(span.start)).unwrap_or(0_usize);
            let end = usize::try_from(u32::from(span.end)).unwrap_or(start);
            let text = file.source.get(start..end).unwrap_or(&[]);
            let sym = Symbol::from(u32::from(worker.dictionaries.intern(words, TextBytes::from(text))));
            rows.write(FunctionRow {
                id: CellsService.node_id(file.file, at),
                name: sym,
                file: file.file,
                span,
            });
        }
    }
}

macro_rules! all_but_function_entry {
    (function $row:ident) => {};
    ($module:ident $row:ident) => {
        ryo_language::no_fillers!(@entry $module $row);
    };
}
macro_rules! all_but_function {
    ( $( $group:ident { $( $variant:ident $module:ident $row:ident $column:ident ; )* } )* ) => {
        $( $( all_but_function_entry!($module $row); )* )*
    };
}

impl<D: ryo_language::Dictionaries<Instruments = Off>> Fillers for ExtWalk<D> {
    type Instruments = Off;
    fn instruments(&self) -> &Self::Instruments {
        &Off
    }
    type File<'f> = ExtFileState<'f>;
    type Renderer = ryo_language::NoSyntaxRenderer;
    ryo_language::each_relation!(all_but_function);

    fn function(
        &self,
        file: &mut Self::File<'_>,
        words: &mut Dictionary,
        demand: &Demand,
        rows: &mut impl Rows<FunctionRow>,
    ) -> Fill {
        ryo_language::FillDispatch::filled(&self.function, file, words, demand, rows)
    }

    fn completeness(_file: &Self::File<'_>) -> FileCompleteness {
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
        } else if CatalogService.scope_of(relation)
            == ryo_relations::catalog::types::RowScope::Project
        {
            Coverage::Elsewhere
        } else {
            Coverage::Absent(AbsenceCause::NoSuchConstruct)
        }
    }

    fn fills_are_complete(_file: &Self::File<'_>) -> FillCompleteness {
        FillCompleteness::Complete
    }

    fn named<Sink>() -> ryo_language::NamedFills<Self, Sink>
    where
        Sink: ryo_language::TableFill + ?Sized,
    {
        ryo_language::NamedFills::Unsupported
    }

    fn notes() -> ryo_language::FileNotes<Self> {
        ryo_language::FileNotes::Absent
    }

    fn spells(&self, kind: KindBits) -> TextCarriage {
        if kind == KindBits::from(FULL_KIND_FUNC) {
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

/// Borrows the provider, tree writer, scratch and visitor for one file.
pub(crate) struct WalkUseCaseImpl<T>(
    /// Dependencies supplied by the walk factory.
    T,
);

impl<T> From<T> for WalkUseCaseImpl<T> {
    fn from(dependencies: T) -> Self {
        Self(dependencies)
    }
}

impl<D: ryo_language::Dictionaries<Instruments = Off>> WalkProviderServicePort for ExtWalk<D> {
    type Scratch = ();
    type UseCase<'a, Tree: TreeRead, V: ryo_language::ParsedVisitServicePort<Self> + 'a> =
        WalkUseCaseImpl<(&'a Self, &'a mut Tree, &'a mut Self::Scratch, &'a mut V)>;
    const KIND_COUNT: Count = Count(3);

    fn capabilities(&self) -> &'static [OptionalCapability] {
        &[]
    }

    fn configuration_identity(&self) -> ParseConfigurationIdentity<'_> {
        ParseConfigurationIdentity::literal(b"ext-walk-v1")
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
            .is_some_and(|ext| ext.eq_ignore_ascii_case("ext"))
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
}

impl<
    D: ryo_language::Dictionaries<Instruments = Off>,
    Tree: TreeRead,
    V: ryo_language::ParsedVisitServicePort<ExtWalk<D>>,
> WalkUseCase for WalkUseCaseImpl<(&ExtWalk<D>, &mut Tree, &mut (), &mut V)>
{
    fn walk(&mut self, request: WalkRequest<'_>) -> Result<(), WalkError> {
        let (_, tree, (), visit) = &mut self.0;
        let raw: &[u8] = request.source.into();
        let end = Offset::from(u32::try_from(raw.len()).unwrap_or(u32::MAX));
        tree.enter_node(
            KindBits::from(FULL_KIND_ROOT),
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
            if start < idx {
                tree.token(
                    KindBits::from(FULL_KIND_FUNC),
                    FieldCode::from(FULL_FIELD_NAME),
                    Offset::from(u32::try_from(start).unwrap_or(u32::MAX)),
                    Offset::from(u32::try_from(idx).unwrap_or(u32::MAX)),
                );
            }
        }
        tree.leave_node(end);
        let finished = tree.finished().as_ref();
        let mut state = ExtFileState {
            tree: finished,
            file: request.file,
            source: raw,
        };
        visit.visit(ryo_language::ParsedFile {
            tree: finished,
            request,
            model: &mut state,
        });
        Ok(())
    }
}

struct NoopProjectEngine;

impl ProjectEngine for NoopProjectEngine {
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
        _out: &mut ProjectFileRows,
    ) -> Result<Resolved, ProjectError> {
        Ok(Resolved::default())
    }

    fn project_entries(&self, _request: &ProjectRequest<'_>, _entries: &mut ProjectEntries) {}
}

pub(crate) struct ExtLanguagePort {
    connections: Vec<LanguageConnection>,
}

impl ExtLanguagePort {
    pub(crate) fn new() -> Self {
        let dictionaries = ryo_symbols::factory::new(Off);
        let walk = NumberedWalk::try_from((
            ExtWalkFactory(dictionaries.clone()),
            dictionaries,
            || SymbolTableService,
            Off,
            ryo_language::testing::trees::factory::new(Off),
        ))
        .expect("ext walk links");
        let conn = LanguageConnection::new(
            LanguageName::from("ext".to_owned()),
            LanguageBuild::from("ext-test-1".to_owned()),
            walk,
            NoopProjectEngine,
        );
        Self {
            connections: vec![conn],
        }
    }
}

impl LanguagePort for ExtLanguagePort {
    type Instruments = Off;
    fn connections(&self) -> &[LanguageConnection] {
        &self.connections
    }

    fn kind_vocabularies(&self) -> KindVocabularies {
        KindVocabularies(Vec::new())
    }

    fn linked(&self) -> LinkedNames {
        LinkedNames(vec![LinkedName::from("ext".to_owned())])
    }

    fn project(
        &self,
        _project: &ProjectToRead<'_>,
        _symbols: &mut ryo_language::Symbols,
        _rows: &mut ProjectFileRows,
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

#[derive(Clone, Copy, Default)]
pub(crate) struct NoopMissing;

impl MissingContribution for NoopMissing {
    fn missing_contribution(&self, _root: &RootPath, path: &FilePath) -> ToolMessage {
        ToolMessage::from(format!("missing: {}", path.as_ref()))
    }
}

pub(crate) struct FullLowerEnv {
    /// Source of relation descriptions.
    catalog: CatalogService,
    /// Operators available for logical merging.
    operators: OperatorCatalogService<Off>,
    /// Recorder for merge and normalization.
    instruments: Off,
}

impl LowerEnv for FullLowerEnv {
    type Expand = ryo_plan::ExpansionService<
        CatalogService,
        OperatorCatalogService<Off>,
        ArgumentsService<Off>,
        OperatorsService<
            ArgumentsService<Off>,
            ParsersService<ArgumentsService<Off>, Off>,
            TextOpsService<ArgumentsService<Off>, ParsersService<ArgumentsService<Off>, Off>, Off>,
            Off,
        >,
        Off,
    >;
    type KindCheck = ryo_plan::KindCheckService<CatalogService, CompareService<Off>, Off>;
    type Typing = ryo_plan::TypingService<
        CatalogService,
        DescriptionService,
        TermsService,
        ryo_plan::factory::QuerySessions<Off>,
    >;
    type Passes = PassesService<Off>;
    type Partition = PartitionService<Off>;
    type Instruments = Off;
}

impl ryo_plan::lower::interface::MergeSessionsServicePort for FullLowerEnv {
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

pub(crate) struct FullBind<D>(PrepareService<KernelsService<CompareService<Off>, Off, D>, Off, D>);

impl<D: ryo_language::Dictionaries<Instruments = Off>> Bind for FullBind<D> {
    fn bind(
        &self,
        programs: &Programs,
        request: BindRequest<'_>,
        words: &mut Dictionary,
    ) -> BoundPrograms {
        let mut entries = Vec::with_capacity(request.bindings.len());
        let mut logical = LogicalProgram::default();
        let mut steps = BTreeMap::new();
        let mut has_local = false;
        let rel_in = RelationInput::from(1_u32);
        let base_call = OperatorCall::Base(rel_in);
        let base_inputs = [PlanInput::Relation(rel_in)];
        let inputs = vec![InputSource::Absent, InputSource::Filled(Relation::Function)];
        for worker in request.bindings {
            let cut = program_cut(programs, worker.rule).clone();
            let emit = program_emit(programs, worker.rule);
            let is_project = matches!(cut, RuleCut::ProjectOnly);
            let (node, filled): (PlanNodeId, Box<[FilledRead]>) = if is_project {
                (PlanNodeId::from(0_u32), Box::new([]))
            } else {
                if !has_local {
                    ryo_operators::prepare::service::input(
                        &mut logical,
                        PlanInput::Relation(rel_in),
                        catalog_shape(Relation::Function),
                    );
                    has_local = true;
                }
                let node_id = ryo_operators::prepare::service::node(
                    &mut logical,
                    LogicalNode {
                        scope: StepScope::PerFile,
                        call: &base_call,
                        inputs: PlanInputList(&base_inputs),
                    },
                );
                let _prev = steps.insert(worker.binding, vec![node_id]);
                let cols = ColumnSet(Box::new([
                    ColumnNumber::from(0_u32),
                    ColumnNumber::from(1_u32),
                    ColumnNumber::from(2_u32),
                    ColumnNumber::from(3_u32),
                ]));
                (
                    node_id,
                    Box::new([FilledRead {
                        relation: Relation::Function,
                        demand: Demand::Columns(cols),
                    }]),
                )
            };
            entries.push(BindEntry {
                rule: worker.rule,
                binding: worker.binding,
                result: Ok(BoundRule {
                    cut,
                    emit: BoundEmit {
                        node,
                        subject: emit.subject_column,
                        key: Box::new([ColumnNumber::from(3_u32)]),
                    },
                    reads: RuleReads {
                        filled,
                        declared: Box::new([]),
                        tree: Box::new([]),
                        hosted: Box::new([]),
                    },
                    crossings: Box::new([]),
                }),
            });
        }
        let prepared = if has_local {
            self.0
                .prepare(&logical, request.kind_words, words)
                .expect("prepare bound local program")
        } else {
            ryo_operators::PreparedProgram::default()
        };
        bound_programs(
            prepared,
            ryo_plan::lower::service::step_nodes(steps),
            inputs,
            entries,
        )
    }
}

pub(crate) struct FullScreenEnv<D>(std::marker::PhantomData<fn() -> D>);

impl<D: ryo_symbols::intern::interface::InternServicePort<Instruments = Off>> ScreenEnv
    for FullScreenEnv<D>
{
    type Dictionaries = D;
    type Price = PriceService<Off>;
    type Clauses = ClausesService<Off>;
    type WitnessRun = WitnessRunService<Off>;
    type Compare = CompareService<Off>;
    type Exact = ExactService<CatalogService, OperatorCatalogService<Off>, Off>;
    type Description = DescriptionService;
    type Instruments = Off;
}

pub(crate) struct FullPassEnv<D, Trees, Tab>(std::marker::PhantomData<(D, Trees, Tab)>);

impl<Trees: FileTrees, Tab: TableServicePort, D: ryo_language::Dictionaries<Instruments = Off>>
    ScreeningPassEnv for FullPassEnv<D, Trees, Tab>
{
    type Trees = Trees;
    type Table = Tab;
    type Screen = ScreenService<FullScreenEnv<D>>;
    type Dictionaries = D;
    type Symbols = SymbolTableService;
    type Instruments = Off;
}

type FullProjectPopulation<D> = ProjectPopulation<
    FakeStore,
    Off,
    SymbolTableService,
    ryo_relations::form::service::FormService<
        ryo_relations::cells::service::RowEncoder<Off>,
        ryo_relations::row_writer::service::RowWriterService<Off>,
        Off,
    >,
    D,
>;
type FullRun<D> = RunService<KernelsService<CompareService<Off>, Off, D>, StopsService<Off>, Off>;

pub(crate) struct FullOpeners<Trees: FileTrees, D: ryo_language::Dictionaries<Instruments = Off>> {
    walk: Arc<NumberedWalk<ExtWalkFactory<D>, Off, D, SymbolTableService, Trees>>,
}

impl<Trees: FileTrees, D: ryo_language::Dictionaries<Instruments = Off>> FullOpeners<Trees, D> {
    fn new(dictionaries: D, trees: Trees) -> Self {
        Self {
            walk: Arc::new(
                NumberedWalk::try_from((
                    ExtWalkFactory(dictionaries.clone()),
                    dictionaries,
                    || SymbolTableService,
                    Off,
                    trees,
                ))
                .expect("ext walk links"),
            ),
        }
    }
}

impl<Trees: FileTrees, D: ryo_language::Dictionaries<Instruments = Off>> WholeFileOpeners
    for FullOpeners<Trees, D>
{
    type Instruments = Off;
    type Reader<'s> =
        ryo_language::TypedWalkReader<'s, ExtWalkFactory<D>, Off, D, SymbolTableService, Trees>;

    fn open(&self, _: LanguageNumber) -> Self::Reader<'_> {
        self.walk.open_typed()
    }
}

pub(crate) struct FullScanEnv<D, Trees, Tab>(std::marker::PhantomData<(D, Trees, Tab)>);

impl<Trees: FileTrees, Tab: TableServicePort, D: ryo_language::Dictionaries<Instruments = Off>>
    ScanEnv for FullScanEnv<D, Trees, Tab>
{
    type Table = Tab;
    type Host = RequestHosts;
    type Project = FullProjectPopulation<D>;
    type Stores = FakeStore;
    type Locate = Trees::Locate;
    type Openers = FullOpeners<Trees, D>;
    type ScreeningPass = ScreeningPassService<FullPassEnv<D, Trees, Tab>>;
    type Run = FullRun<D>;
    type Bind = FullBind<D>;
    type PrepareScreens = ScreenService<FullScreenEnv<D>>;
    type Catalog = CatalogService;
    type Terms = TermsService;
    type Operators = OperatorCatalogService<Off>;
    type Symbols = SymbolTableService;
    type Dictionaries = D;
    type Trees = Trees;
    type Instruments = Off;
}

pub(crate) struct FullCfEnv<D, Trees>(std::marker::PhantomData<fn() -> (D, Trees)>);

impl<Trees: FileTrees, D: ryo_symbols::intern::interface::InternServicePort<Instruments = Off>>
    CrossFileEnv for FullCfEnv<D, Trees>
{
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
    type Language = ExtLanguagePort;
    type Stores = FakeStore;
    type Host = RequestHosts;
    type Catalog = CatalogService;
    type Description = DescriptionService;
    type Operators = OperatorCatalogService<Off>;
    type Symbols = SymbolTableService;
    type Projector = ryo_relations::form::service::FormService<
        ryo_relations::cells::service::RowEncoder<Self::Instruments>,
        ryo_relations::row_writer::service::RowWriterService<Self::Instruments>,
        Self::Instruments,
    >;
    type Run = FullRun<D>;
    type Locate = Trees::Locate;
    type Spread = SerialSpread<Off>;
    type Budget = UnboundedBudget<Off>;
    type Missing = NoopMissing;
    type Dictionaries = D;
    type Trees = Trees;
    type Instruments = Off;
}

fn build_screen_service<D>(dictionaries: D) -> ScreenService<FullScreenEnv<D>>
where
    D: ryo_language::Dictionaries<Instruments = Off>,
{
    ScreenService::new(ScreenParts {
        dictionaries,
        price: PriceService::new(Off),
        clauses: ClausesService::new(Off),
        witness_run: WitnessRunService::new(Off),
        compare: CompareService::new(ryo_operators::FunctionItems::all(), Off),
        exact: ExactService::new(
            CatalogService,
            OperatorCatalogService::new(ryo_operators::OperatorItems::all(), Off),
            Off,
        ),
        description: DescriptionService,
        instruments: Off,
    })
}

fn build_lower_service() -> LowerService<FullLowerEnv> {
    ryo_plan::factory::new(LowerParts {
        sessions: FullLowerEnv {
            catalog: CatalogService,
            operators: OperatorCatalogService::new(ryo_operators::OperatorItems::all(), Off),
            instruments: Off,
        },
        expand: {
            let arguments = ArgumentsService::new(Off);
            let parsers = ParsersService::new(arguments.clone(), Off);
            let text = TextOpsService::new(arguments.clone(), parsers.clone(), Off);
            let calls = OperatorsService::new(arguments.clone(), parsers, text, Off);
            ryo_plan::ExpansionService::new(
                CatalogService,
                OperatorCatalogService::new(ryo_operators::OperatorItems::all(), Off),
                arguments,
                calls,
                Off,
            )
        },
        kind_check: ryo_plan::KindCheckService::new(
            CatalogService,
            CompareService::new(ryo_operators::FunctionItems::all(), Off),
            Off,
        ),
        typing: ryo_plan::factory::new((
            CatalogService,
            DescriptionService,
            TermsService,
            ryo_plan::factory::QuerySessions(Off),
        ))
        .typing(),
        passes: PassesService::new(Off),
        partition: PartitionService::new(Off),
        instruments: Off,
    })
    .lower()
}

pub(crate) fn build_scan_service<D>(
    dictionaries: D,
) -> ScanService<FullScanEnv<D, impl FileTrees, impl TableServicePort>>
where
    D: ryo_language::Dictionaries<Instruments = Off>,
{
    let run = RunService::new(
        KernelsService::new(
            &OperatorCatalogService::new(ryo_operators::OperatorItems::all(), Off),
            CompareService::new(ryo_operators::FunctionItems::all(), Off),
            dictionaries.clone(),
            Off,
        ),
        StopsService::new(ryo_operators::FunctionItems::all(), Off),
        Off,
    );
    let trees = ryo_language::testing::trees::factory::new(Off);
    let table = ryo_table::factory::new(Off, ryo_table::row_lookup::types::IndexSpare::default());
    ScanService::new(ScanParts {
        table: table.clone(),
        dictionaries: dictionaries.clone(),
        trees: trees.clone(),
        pass: ScreeningPassService::new(
            build_screen_service(dictionaries.clone()),
            SymbolTableService,
            dictionaries.clone(),
            table,
            &trees,
            Off,
        ),
        run,
        stores: FakeStore,
        bind: FullBind(PrepareService::new(
            KernelsService::new(
                &OperatorCatalogService::new(ryo_operators::OperatorItems::all(), Off),
                CompareService::new(ryo_operators::FunctionItems::all(), Off),
                dictionaries.clone(),
                Off,
            ),
            dictionaries.clone(),
            Off,
        )),
        prepare_screens: build_screen_service(dictionaries.clone()),
        locate: trees.locate(),
        catalog: CatalogService,
        terms: TermsService,
        operators: OperatorCatalogService::new(ryo_operators::OperatorItems::all(), Off),
        symbols: SymbolTableService,
        openers: FullOpeners::new(dictionaries, trees),
        instruments: Off,
    })
}

pub(crate) fn build_cross_file_service<D>(
    dictionaries: D,
) -> CrossFileService<FullCfEnv<D, impl FileTrees>>
where
    D: ryo_language::Dictionaries<Instruments = Off>,
{
    let trees = ryo_language::testing::trees::factory::new(Off);
    CrossFileService::new(CrossFileParts {
        populations: ryo_engine::ProjectPopulationFactory::default(),
        dictionaries: dictionaries.clone(),
        trees: trees.clone(),
        language: ExtLanguagePort::new(),
        stores: FakeStore,
        catalog: CatalogService,
        description: DescriptionService,
        operators: OperatorCatalogService::new(ryo_operators::OperatorItems::all(), Off),
        symbols: SymbolTableService,
        run: RunService::new(
            KernelsService::new(
                &OperatorCatalogService::new(ryo_operators::OperatorItems::all(), Off),
                CompareService::new(ryo_operators::FunctionItems::all(), Off),
                dictionaries,
                Off,
            ),
            StopsService::new(ryo_operators::FunctionItems::all(), Off),
            Off,
        ),
        locate: trees.locate(),
        spread: SerialSpread::new(Off),
        budget: UnboundedBudget::new(Off),
        missing: NoopMissing,
        projector: ryo_relations::form::service::FormService::new(
            ryo_relations::cells::service::RowEncoder::new(Off),
            ryo_relations::row_writer::service::RowWriterService::new(Off),
            Off,
        ),
        instruments: Off,
    })
}

fn admit_full_planned_rules(plan: &Plan, dict: &mut Dictionary) -> Vec<LoadEntry> {
    let lower = build_lower_service();
    let prepare = PrepareService::new(
        KernelsService::new(
            &OperatorCatalogService::new(ryo_operators::OperatorItems::all(), Off),
            CompareService::new(ryo_operators::FunctionItems::all(), Off),
            ryo_symbols::factory::new(Off),
            Off,
        ),
        ryo_symbols::factory::new(Off),
        Off,
    );
    let mut entries = Vec::with_capacity(plan.rules.len());
    for planned in &plan.rules {
        let is_project = matches!(planned.cut, RuleCut::ProjectOnly);
        let worker = [WorkerRule {
            rule: planned.rule,
            binding: BindingNumber(Count::from(0_usize)),
            slice: BindingSlice::Ordinary,
            given: Vec::new(),
        }];
        let prepared = lower.logical(plan, &worker, |logical, _| {
            prepare
                .prepare(logical, &[], dict)
                .expect("prepare rule ok")
        });
        let (base_name, emit_scope) = if is_project {
            ("filesystem.file", StepScope::CrossFile)
        } else {
            ("function", StepScope::PerFile)
        };
        let rel_name = RelationName::from(base_name.to_owned());
        let base_input = planned
            .steps
            .iter()
            .find_map(|call| {
                if let OperatorCall::Base(input) = call {
                    Some(*input)
                } else {
                    None
                }
            })
            .unwrap_or_else(|| RelationInput::from(0_u32));
        entries.push(LoadEntry {
            rule: planned.rule,
            result: Ok(AdmittedRule {
                plan: prepared,
                bases: Box::new([ProgramBase {
                    name: rel_name.clone(),
                    input: base_input,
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
                        emit: emit_scope,
                        frontiers: Box::new([]),
                        reads: Box::new([rel_name]),
                        negative_file: Box::new([]),
                        negative_project: Box::new([]),
                    },
                )],
            }),
        });
    }
    entries
}

#[derive(Clone, Copy, Default)]
pub(crate) struct FullProgramsLoad;

impl LoadServicePort for FullProgramsLoad {
    fn load(&self, request: LoadRequest<'_>) -> LoadedRules {
        let dict_service = ryo_symbols::factory::new(Off);
        let mut dict = dict_service.layer(&FrozenDictionary::default());
        let absent = dict_service.reserve(&mut dict, TextBytes::from(&b""[..]));
        let relations = vec![
            PlanRelation {
                name: RelationName::from("filesystem.file".to_owned()),
                source: RelationSource::Catalog(Relation::FilesystemFile),
                shape: catalog_shape(Relation::FilesystemFile),
            },
            PlanRelation {
                name: RelationName::from("function".to_owned()),
                source: RelationSource::Catalog(Relation::Function),
                shape: catalog_shape(Relation::Function),
            },
        ];
        let mut planned_rules = Vec::new();
        for pack in request.packs {
            for rule in pack.rules {
                let text = match rule.text {
                    RuleText::Written(src) => format!("{src:?}"),
                    RuleText::Missing => String::new(),
                };
                if text.contains("filesystem.file") {
                    planned_rules.push(PlannedRule {
                        rule: rule.ordinal,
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
                    });
                } else {
                    planned_rules.push(PlannedRule {
                        rule: rule.ordinal,
                        steps: vec![OperatorCall::Base(RelationInput::from(1_u32))],
                        emit: RuleEmit::Written(PlanEmit {
                            step: StepNumber::from(0_usize),
                            subject: EmitSubject::from("file".to_owned()),
                            key: vec![ColumnName::from("span".to_owned())],
                            subject_column: ColumnNumber::from(2_u32),
                        }),
                        cut: RuleCut::FileLocal,
                        slice: RuleSlice::Unsliced,
                        scopes: vec![StepScope::PerFile],
                    });
                }
            }
        }
        let plan = Plan {
            indices: planned_rules
                .iter()
                .enumerate()
                .map(|(ix, item)| (item.rule, Count::from(ix)))
                .collect(),
            relations,
            rules: planned_rules,
            unplanned: Vec::new(),
        };
        let entries = admit_full_planned_rules(&plan, &mut dict);
        let frozen = dict_service.freeze(dict);
        LoadedRules {
            programs: programs(frozen, absent, vec![plan], entries),
            refused: Vec::new(),
        }
    }
}

#[test]
fn build_scan_targets_prunes_bindings_per_language_in_deterministic_order() {
    use super::service::build_scan_targets;
    use super::types::NotesRequirement;
    use ryo_engine::{
        EnabledRule, FileLanguage, RequestPlace, RowKeeping, SelectionNumber, SyntaxGate,
    };
    use ryo_language::LanguageNumber;

    let enabled = |idx: usize| EnabledRule {
        binding: BindingPlace(Count::from(idx)),
        syntax: SyntaxGate::AcceptedOnly,
        rows: RowKeeping::EveryRow,
        request: RequestPlace::from(0_u32),
    };
    let selections = vec![
        Vec::new(),
        vec![enabled(0_usize), enabled(2_usize)],
        vec![enabled(1_usize)],
        vec![enabled(2_usize), enabled(3_usize)],
    ];

    let empty = build_scan_targets(&[], &[], &selections, NotesRequirement::Unwanted);
    assert!(empty.is_empty(), "empty slot must bind zero scan targets");

    let lang0 = FileLanguage::Claimed(LanguageNumber::from(0_u32));
    let lang1 = FileLanguage::Claimed(LanguageNumber::from(1_u32));
    let lang2 = FileLanguage::Claimed(LanguageNumber::from(2_u32));

    let mixed_langs = [
        FileLanguage::Unclaimed,
        lang2,
        lang0,
        FileLanguage::Unclaimed,
        lang2,
        lang1,
    ];
    let mixed_sels = [
        SelectionNumber::from(2_u32),
        SelectionNumber::from(1_u32),
        SelectionNumber::from(3_u32),
        SelectionNumber::from(2_u32),
        SelectionNumber::from(3_u32),
        SelectionNumber::from(0_u32),
    ];

    // Without cross-file notes, lang1 (selection 0 = empty) is omitted entirely, and each
    // remaining language binds ONLY its own union of enabled bindings.
    let pruned = build_scan_targets(
        &mixed_langs,
        &mixed_sels,
        &selections,
        NotesRequirement::Unwanted,
    );
    assert_eq!(pruned.len(), 3_usize);
    assert_eq!(pruned[0].language, lang0);
    assert_eq!(
        pruned[0].bindings,
        vec![
            BindingPlace(Count::from(2_usize)),
            BindingPlace(Count::from(3_usize))
        ]
    );
    assert_eq!(pruned[1].language, lang2);
    assert_eq!(
        pruned[1].bindings,
        vec![
            BindingPlace(Count::from(0_usize)),
            BindingPlace(Count::from(2_usize)),
            BindingPlace(Count::from(3_usize)),
        ]
    );
    assert_eq!(pruned[2].language, FileLanguage::Unclaimed);
    assert_eq!(pruned[2].bindings, vec![BindingPlace(Count::from(1_usize))]);

    // With cross-file notes wanted, lang1 is preserved with an empty binding list.
    let with_notes = build_scan_targets(
        &mixed_langs,
        &mixed_sels,
        &selections,
        NotesRequirement::Wanted,
    );
    assert_eq!(with_notes.len(), 4_usize);
    assert_eq!(with_notes[1].language, lang1);
    assert_eq!(with_notes[1].bindings.len(), 0_usize);
}

#[test]
fn build_routed_shards_deduplicates_identical_selections_and_separates_distinct_ones() {
    let loaded = build_mixed_cut_programs();
    let specs = [
        make_spec(
            "local_lines",
            "let rows = select * from \"filesystem.line\";\nemit rows subject file key(span);",
        ),
        make_spec(
            "project_files",
            "let rows = select path from \"filesystem.file\";\nemit rows subject path key(path);",
        ),
    ];
    let selected = vec![
        SelectedRuleFiles {
            files: BTreeSet::from([FileIndex::from(0_usize), FileIndex::from(2_usize)]),
        },
        SelectedRuleFiles {
            files: BTreeSet::from([
                FileIndex::from(0_usize),
                FileIndex::from(1_usize),
                FileIndex::from(2_usize),
            ]),
        },
    ];
    let routed = build_routed_shards(
        &[
            RouteFileLength(ByteLength::from(10_u64)),
            RouteFileLength(ByteLength::from(20_u64)),
            RouteFileLength(ByteLength::from(30_u64)),
        ],
        &specs,
        &selected,
        &loaded,
        &[],
        ShardBudget::from(4_usize),
    );
    assert_eq!(
        routed.selections.len(),
        2_usize,
        "two distinct rule sets (files 0&2 vs file 1) must intern into exactly 2 selections"
    );
    assert_eq!(
        routed.selection_per_file[0], routed.selection_per_file[2],
        "files with identical enabled rules must share the same SelectionNumber"
    );
    assert_ne!(
        routed.selection_per_file[0], routed.selection_per_file[1],
        "files with different enabled rules must get distinct SelectionNumbers"
    );
}

#[test]
fn build_routed_shards_with_keeping_assigns_per_rule_request_places() {
    use super::service::{RoutingPolicy, build_routed_shards_with_keeping};
    use ryo_engine::{RequestPlace, RowKeeping};

    let loaded = build_mixed_cut_programs();
    let specs = [
        make_spec(
            "local_lines_a",
            "let rows = select * from \"filesystem.line\";\nemit rows subject file key(span);",
        ),
        make_spec(
            "local_lines_b",
            "let rows = select * from \"filesystem.line\";\nemit rows subject file key(span);",
        ),
    ];
    let selected = vec![
        SelectedRuleFiles {
            files: BTreeSet::from([FileIndex::from(0_usize)]),
        },
        SelectedRuleFiles {
            files: BTreeSet::from([FileIndex::from(0_usize)]),
        },
    ];
    let rule_requests = [RequestPlace::from(3_u32), RequestPlace::from(7_u32)];
    let routed = build_routed_shards_with_keeping(
        &[RouteFileLength(ByteLength::from(10_u64))],
        &specs,
        &selected,
        &loaded,
        &[],
        &RoutingPolicy {
            shard_budget: ShardBudget::from(1_usize),
            rows: RowKeeping::OnePerKey,
            rule_requests: &rule_requests,
        },
    );
    assert_eq!(routed.selections.len(), 1_usize);
    assert_eq!(routed.selections[0].len(), 1_usize);
    assert_eq!(routed.selections[0][0].request, RequestPlace::from(3_u32));
}
