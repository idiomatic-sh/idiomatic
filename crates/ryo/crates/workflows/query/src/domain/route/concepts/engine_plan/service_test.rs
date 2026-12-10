//! Unit tests for `engine_plan::service` verifying `RuleCut::ProjectOnly` routing behavior, plus
//! shared real-engine test helpers used across `pipeline`, `query`, and `rows` regression proofs.

use super::service::{build_routed_shards, build_slot_plan, slice_candidate_ordinals};
use super::types::{RouteFileLength, SelectedRuleFiles};
use crate::domain::admit::types::{AdmittedRuleSpec, QueryApplicability};
use crate::domain::route::service_test::fake_store::{
    Store as FakeStore, TestTable as FakeAnswers,
};
use crate::domain::route::types::{ByteLength, FileIndex, RequestHosts, ShardBudget};
use instrumentation::Off;
use ryo_engine::{
    BindingLayout, BindingPlace, ClausesService, CrossFileEnv, CrossFileParts, CrossFileService,
    MissingContribution, PriceService, ProjectPopulation, ProjectReach, Scan as _, ScanEnv,
    ScanParts, ScanResult, ScanService, ScreenEnv, ScreenParts, ScreenService, ScreeningPassEnv,
    ScreeningPassService, SerialSpread, UnboundedBudget, WholeFileOpeners, WholeFileWorker,
    WitnessRunService, WorkerFile,
};
use ryo_language::walk::interface::WalkUseCase;
use ryo_language::{
    AbsenceCause, ByteSlice, Bytes, Cells as _, CellsService, Connection as _, ConnectionService,
    Coverage, Demand, Dictionary, ElementForm, Expansions, FieldNames, FileCompleteness, FileFacts,
    FilePath, FileProject, FileRelation, FileRows, FileTree, FileTreeWriter, FileVisit, Fill,
    FillCompleteness, Fillers, FixedNames, Function, FunctionRow, Intern as _, KindBits,
    LanguageBuild, LanguageConnection, LanguageError, LanguageNaming, LanguageNumber, LanguagePort,
    LinkedName, LinkedNames, ManifestName, ManifestReading, NO_FIELD, NameText, NamedRequest,
    NumberedWalk, ObservedEntries, Offset, OptionalCapability, ParseConfigurationIdentity,
    Position, PrimaryFileRole, ProjectAnswer, ProjectEngine, ProjectEntries, ProjectError,
    ProjectFileRows, ProjectRequest, ProjectToRead, ProjectUse, Recognition, RelationNeeds,
    RenderOutcome, RenderRequest, Resolved, RootPath, Rows, SkippedDirectory, SourcePath,
    SourceWords, Symbol, SymbolTableService, SyntaxCompleteness, TableFill, TextBytes,
    TextCarriage, ToolMessage, TreeRead as _, TreeWrite as _, UnknownName, UnknownReasons,
    WalkError, WalkKinds, WalkRequest, WalkVocabulary,
};
use ryo_operators::{
    ColumnSet, CompareService, KernelsService, LogicalNode, LogicalProgram, OperatorCall,
    OperatorCatalogService, PlanInput, PlanInputList, PlanNodeId, Prepare as _, PrepareService,
    RelationInput, RuleOrdinal, RunService, StepNumber, StepScope, StopsService,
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
    Admission, AdmittedRule, Bind, BindEntry, BindRequest, BoundEmit, BoundPrograms, BoundRule,
    FilledRead, HostFiles, HostSlicing, InputSource, InventoryNeed, LayoutUse, Load, LoadEntry,
    LoadRequest, LoadedRules, ProgramBase, Programs, RuleCoverage, RuleReads, bound_programs,
    program_cut, program_emit, programs,
};
use ryo_relations::{
    Catalog as _, CatalogService, Description as _, DescriptionService, FileId, KindVocabularies,
    LanguageName, Provenance, Relation, RelationName, RowWriter, TermsService,
};
use ryo_ryoql::{QueryView, RuleText, RyoQlQuery};
use ryo_symbols::{FrozenDictionary, TextId};
use ryo_table::{ColumnName, ColumnNumber, Count, Shape, ShapeColumn};
use ryo_tree::{FieldCode, LocateService};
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
#[derive(Clone, Copy, Debug)]
pub(crate) struct ExtWalk;

pub(crate) struct ExtFileState<'f> {
    tree: &'f FileTree,
    file: FileId,
    source: &'f [u8],
}

struct ExtFunctionItem;

ryo_language::fills! {
    ExtFunctionItem => Function, walk(ExtWalk) |file, words, rows| {
        for idx in 0_usize..usize::from(file.tree.element_count()) {
            let at = Position::from(u32::try_from(idx).unwrap_or(u32::MAX));
            if file.tree.form_of(at) == ElementForm::Token
                && file.tree.kind_of(at) == KindBits::from(FULL_KIND_FUNC)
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

impl Fillers for ExtWalk {
    type File<'f> = ExtFileState<'f>;
    ryo_language::each_relation!(all_but_function);

    fn function(
        file: &mut Self::File<'_>,
        words: &mut Dictionary,
        demand: &Demand,
        rows: &mut impl Rows<FunctionRow>,
    ) -> Fill {
        ConnectionService.filled::<ExtFunctionItem>(file, words, demand, rows)
    }

    fn completeness(_file: &Self::File<'_>) -> FileCompleteness {
        FileCompleteness {
            syntax: SyntaxCompleteness::Complete,
            lexical: SyntaxCompleteness::Complete,
        }
    }

    fn coverage(relation: Relation) -> Coverage {
        if relation == Relation::Function
            || DescriptionService.provenance_of(relation) == Provenance::Engine
        {
            Coverage::Answers
        } else if CatalogService.scope_of(relation) == ryo_relations::RowScope::Project {
            Coverage::Elsewhere
        } else {
            Coverage::Absent(AbsenceCause::NoSuchConstruct)
        }
    }

    fn fills_are_complete(_file: &mut Self::File<'_>) -> FillCompleteness {
        FillCompleteness::Complete
    }

    fn named(
        _file: &mut Self::File<'_>,
        request: NamedRequest<'_, '_>,
        _out: &mut [&mut dyn TableFill],
    ) -> Vec<Result<FileRows, WalkError>> {
        request
            .relations
            .iter()
            .map(|_| Err(WalkError::Unsupported))
            .collect()
    }

    fn notes(
        _file: &mut Self::File<'_>,
        _tree: &FileTree,
        _source: ByteSlice<'_>,
        _out: &mut Bytes,
    ) {
    }

    fn render(
        _file: &mut Self::File<'_>,
        _request: RenderRequest<'_>,
        _words: &mut Dictionary,
    ) -> Result<RenderOutcome, WalkError> {
        Ok(RenderOutcome::NotApplicable)
    }

    fn spells(kind: KindBits) -> TextCarriage {
        if kind == KindBits::from(FULL_KIND_FUNC) {
            TextCarriage::Carries
        } else {
            TextCarriage::Omitted
        }
    }

    fn vocabulary() -> WalkVocabulary {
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

impl WalkUseCase for ExtWalk {
    type Scratch = ();
    const KIND_COUNT: Count = ryo_table::table::service::count_from_le_bytes(3_usize.to_le_bytes());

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

    fn recognizes(&self, path: SourcePath<'_>, _naming: LanguageNaming) -> Recognition {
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

    fn walk(
        &self,
        request: WalkRequest<'_>,
        _needs: RelationNeeds<'_>,
        tree: &mut FileTreeWriter<'_>,
        _scratch: &mut Self::Scratch,
        visit: &mut impl FileVisit,
    ) -> Result<(), WalkError> {
        let raw: &[u8] = request.source.into();
        let end = Offset::from(u32::try_from(raw.len()).unwrap_or(u32::MAX));
        tree.enter_node(
            KindBits::from(FULL_KIND_ROOT),
            NO_FIELD,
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
        let finished = ryo_tree::tree_write::service::finished(tree);
        let mut state = ExtFileState {
            tree: finished,
            file: request.file,
            source: raw,
        };
        let mut facts = ConnectionService.file_source::<Self, Off>(&mut state, &Off);
        visit.visit(FileFacts {
            file: request.file,
            path: request.path,
            tree: finished,
            source: request.source,
            facts: &mut facts,
        });
        Ok(())
    }
}

struct NoopProjectEngine;

impl ProjectEngine for NoopProjectEngine {
    fn coverage(&self, _relation: Relation) -> Coverage {
        Coverage::Absent(AbsenceCause::NoSuchConstruct)
    }

    fn file_entries(
        &self,
        _request: &ProjectRequest,
        _file: FileId,
        _bytes: &Bytes,
        _entries: &mut ProjectEntries,
    ) {
    }

    fn file_rows(
        &self,
        _request: &ProjectRequest,
        _file: FileId,
        _bytes: &Bytes,
        _observed: &ObservedEntries,
        _symbols: &mut ryo_language::Symbols,
        _rows: &mut ProjectFileRows,
    ) -> Result<Resolved, ProjectError> {
        Ok(Resolved::default())
    }

    fn manifest_names(&self) -> &'static [ManifestName] {
        &[]
    }

    fn primary_role(&self, _path: SourcePath<'_>) -> PrimaryFileRole {
        PrimaryFileRole::Source
    }

    fn project(
        &self,
        _request: &ProjectRequest,
        _symbols: &mut ryo_language::Symbols,
        _out: &mut dyn RowWriter,
    ) -> Result<Resolved, ProjectError> {
        Ok(Resolved::default())
    }

    fn project_entries(&self, _request: &ProjectRequest, _entries: &mut ProjectEntries) {}
}

pub(crate) struct ExtLanguagePort {
    connections: Vec<LanguageConnection>,
}

impl ExtLanguagePort {
    pub(crate) fn new() -> Self {
        let walk = NumberedWalk::new(ExtWalk, Off).expect("ext walk links");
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

#[derive(Clone, Copy, Default)]
pub(crate) struct NoopMissing;

impl MissingContribution for NoopMissing {
    fn missing_contribution(&self, _root: &RootPath, path: &FilePath) -> ToolMessage {
        ToolMessage::from(format!("missing: {}", path.as_ref()))
    }
}

pub(crate) struct FullLowerEnv;

impl LowerEnv for FullLowerEnv {
    type Compare = CompareService<Off>;
    type Catalog = CatalogService;
    type Description = DescriptionService;
    type Terms = TermsService;
    type Operators = OperatorCatalogService<Off>;
    type Passes = PassesService<Off>;
    type Partition = PartitionService<Off>;
    type Instruments = Off;
}

#[derive(Clone, Copy, Default)]
pub(crate) struct FullBind;

impl Bind for FullBind {
    fn bind(
        &self,
        programs: &Programs,
        request: BindRequest<'_>,
        words: &mut impl ryo_symbols::Intern,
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
        let prepare = PrepareService::new(KernelsService::new(CompareService::new(Off), Off), Off);
        let prepared = if has_local {
            prepare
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

pub(crate) struct FullScreenEnv;

impl ScreenEnv for FullScreenEnv {
    type Price = PriceService<Off>;
    type Clauses = ClausesService<Off>;
    type WitnessRun = WitnessRunService<Off>;
    type Compare = CompareService<Off>;
    type Catalog = CatalogService;
    type Description = DescriptionService;
    type Operators = OperatorCatalogService<Off>;
    type Instruments = Off;
}

pub(crate) struct FullPassEnv;

impl ScreeningPassEnv for FullPassEnv {
    type Screen = ScreenService<FullScreenEnv>;
    type Symbols = SymbolTableService;
    type Instruments = Off;
}

type FullProjectPopulation = ProjectPopulation<FakeAnswers, Off, SymbolTableService>;
type FullRun = RunService<KernelsService<CompareService<Off>, Off>, StopsService<Off>, Off>;

pub(crate) struct FullWorker<'s> {
    scan: &'s ScanService<FullScanEnv>,
    walk: &'s NumberedWalk<ExtWalk, Off>,
}

impl WholeFileWorker<FakeStore, LocateService<Off>, RequestHosts, FullProjectPopulation>
    for FullWorker<'_>
{
    fn scan<O>(
        &mut self,
        file: WorkerFile<
            '_,
            '_,
            FakeStore,
            LocateService<Off>,
            RequestHosts,
            FullProjectPopulation,
            O,
        >,
    ) -> ScanResult
    where
        O: FileProject,
    {
        let mut reader = self.walk.open_typed();
        self.scan.visit_file(file, &mut reader)
    }
}

pub(crate) struct FullOpeners {
    walk: Arc<NumberedWalk<ExtWalk, Off>>,
}

impl FullOpeners {
    fn new() -> Self {
        Self {
            walk: Arc::new(NumberedWalk::new(ExtWalk, Off).expect("ext walk links")),
        }
    }
}

impl
    WholeFileOpeners<
        FakeStore,
        LocateService<Off>,
        RequestHosts,
        FullProjectPopulation,
        ScanService<FullScanEnv>,
    > for FullOpeners
{
    type Worker<'s> = FullWorker<'s>;

    fn open<'s>(
        &'s self,
        _language: LanguageNumber,
        scan: &'s ScanService<FullScanEnv>,
    ) -> Self::Worker<'s> {
        FullWorker {
            scan,
            walk: &self.walk,
        }
    }
}

pub(crate) struct FullScanEnv;

impl ScanEnv for FullScanEnv {
    type Host = RequestHosts;
    type Project = FullProjectPopulation;
    type Stores = FakeStore;
    type Locate = LocateService<Off>;
    type Openers = FullOpeners;
    type ScreeningPass = ScreeningPassService<FullPassEnv>;
    type Run = FullRun;
    type Bind = FullBind;
    type PrepareScreens = ScreenService<FullScreenEnv>;
    type Catalog = CatalogService;
    type Terms = TermsService;
    type Operators = OperatorCatalogService<Off>;
    type Symbols = SymbolTableService;
    type Instruments = Off;
}

pub(crate) struct FullCfEnv;

impl CrossFileEnv for FullCfEnv {
    type Language = ExtLanguagePort;
    type Stores = FakeStore;
    type Host = RequestHosts;
    type Catalog = CatalogService;
    type Description = DescriptionService;
    type Operators = OperatorCatalogService<Off>;
    type Symbols = SymbolTableService;
    type Run = FullRun;
    type Locate = LocateService<Off>;
    type Spread = SerialSpread<Off>;
    type Budget = UnboundedBudget<Off>;
    type Missing = NoopMissing;
    type Instruments = Off;
}

fn build_screen_service() -> ScreenService<FullScreenEnv> {
    ScreenService::new(ScreenParts {
        price: PriceService::new(Off),
        clauses: ClausesService::new(Off),
        witness_run: WitnessRunService::new(Off),
        compare: CompareService::new(Off),
        catalog: CatalogService,
        description: DescriptionService,
        operators: OperatorCatalogService::new(Off),
        instruments: Off,
    })
}

fn build_lower_service() -> LowerService<FullLowerEnv> {
    LowerService::new(LowerParts {
        compare: CompareService::new(Off),
        catalog: CatalogService,
        description: DescriptionService,
        terms: TermsService,
        operators: OperatorCatalogService::new(Off),
        passes: PassesService::new(Off),
        partition: PartitionService::new(Off),
        instruments: Off,
    })
}

pub(crate) fn build_scan_service() -> ScanService<FullScanEnv> {
    let run = RunService::new(
        KernelsService::new(CompareService::new(Off), Off),
        StopsService::new(Off),
        Off,
    );
    ScanService::new(ScanParts {
        pass: ScreeningPassService::new(build_screen_service(), SymbolTableService, Off),
        run,
        stores: FakeStore,
        bind: FullBind,
        prepare_screens: build_screen_service(),
        locate: LocateService::new(Off),
        catalog: CatalogService,
        terms: TermsService,
        operators: OperatorCatalogService::new(Off),
        symbols: SymbolTableService,
        openers: FullOpeners::new(),
        instruments: Off,
    })
}

pub(crate) fn build_cross_file_service() -> CrossFileService<FullCfEnv> {
    CrossFileService::new(CrossFileParts {
        language: ExtLanguagePort::new(),
        stores: FakeStore,
        catalog: CatalogService,
        description: DescriptionService,
        operators: OperatorCatalogService::new(Off),
        symbols: SymbolTableService,
        run: RunService::new(
            KernelsService::new(CompareService::new(Off), Off),
            StopsService::new(Off),
            Off,
        ),
        locate: LocateService::new(Off),
        spread: SerialSpread::new(Off),
        budget: UnboundedBudget::new(Off),
        missing: NoopMissing,
        instruments: Off,
    })
}

fn admit_full_planned_rules(plan: &Plan, dict: &mut Dictionary) -> Vec<LoadEntry> {
    let lower = build_lower_service();
    let prepare = PrepareService::new(KernelsService::new(CompareService::new(Off), Off), Off);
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

impl Load for FullProgramsLoad {
    fn load(&self, request: LoadRequest<'_>) -> LoadedRules {
        let mut dict = ryo_symbols::intern::service::layer(&FrozenDictionary::default());
        let absent = dict.reserve(TextBytes::from(&b""[..]));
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
        let frozen = ryo_symbols::intern::service::freeze(dict);
        LoadedRules {
            programs: programs(frozen, absent, vec![plan], entries),
            refused: Vec::new(),
        }
    }
}

#[test]
fn build_scan_targets_only_binds_present_languages_in_deterministic_order() {
    use super::service::build_scan_targets;
    use ryo_engine::FileLanguage;
    use ryo_language::LanguageNumber;

    let places = [BindingPlace(Count::from(0_usize))];

    let empty = build_scan_targets(&[], &places);
    assert!(empty.is_empty(), "empty slot must bind zero scan targets");

    let pure_lang_one = [
        FileLanguage::Claimed(LanguageNumber::from(1_u32)),
        FileLanguage::Claimed(LanguageNumber::from(1_u32)),
        FileLanguage::Claimed(LanguageNumber::from(1_u32)),
    ];
    let single_targets = build_scan_targets(&pure_lang_one, &places);
    let single_langs: Vec<FileLanguage> = single_targets
        .iter()
        .map(|target| target.language)
        .collect();
    assert_eq!(
        single_langs,
        vec![FileLanguage::Claimed(LanguageNumber::from(1_u32))],
        "slot with only Claimed(1) files must NOT bind absent Claimed(0) or Unclaimed targets"
    );

    let mixed = [
        FileLanguage::Unclaimed,
        FileLanguage::Claimed(LanguageNumber::from(2_u32)),
        FileLanguage::Claimed(LanguageNumber::from(0_u32)),
        FileLanguage::Unclaimed,
        FileLanguage::Claimed(LanguageNumber::from(2_u32)),
    ];
    let mixed_targets = build_scan_targets(&mixed, &places);
    let mixed_langs: Vec<FileLanguage> =
        mixed_targets.iter().map(|target| target.language).collect();
    assert_eq!(
        mixed_langs,
        vec![
            FileLanguage::Claimed(LanguageNumber::from(0_u32)),
            FileLanguage::Claimed(LanguageNumber::from(2_u32)),
            FileLanguage::Unclaimed,
        ],
        "present targets must be deduplicated in deterministic order without absent Claimed(1)"
    );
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

fn build_proved_sliceable_programs() -> Programs {
    use ryo_plan::{Cut, FileSlice};

    let split_rule = PlannedRule {
        rule: RuleOrdinal::from(0_u32),
        steps: vec![OperatorCall::Base(RelationInput::from(0_u32))],
        emit: RuleEmit::Written(PlanEmit {
            step: StepNumber::from(0_usize),
            subject: EmitSubject::from("file".to_owned()),
            key: vec![ColumnName::from("file".to_owned())],
            subject_column: ColumnNumber::from(0_u32),
        }),
        cut: RuleCut::Split(Cut {
            crossing: Vec::new(),
            steps: vec![StepScope::CrossFile],
            emit: StepScope::CrossFile,
        }),
        slice: RuleSlice::Sliced(FileSlice {
            relations: vec![Relation::ModuleIdentity],
            steps: vec![StepScope::PerFile],
        }),
        scopes: vec![StepScope::CrossFile],
    };
    let plan = Plan {
        indices: HashMap::from([(RuleOrdinal::from(0_u32), Count::from(0_usize))]),
        relations: vec![PlanRelation {
            name: RelationName::from("module-identity".to_owned()),
            source: RelationSource::Catalog(Relation::ModuleIdentity),
            shape: catalog_shape(Relation::ModuleIdentity),
        }],
        rules: vec![split_rule],
        unplanned: Vec::new(),
    };
    let entry = LoadEntry {
        rule: RuleOrdinal::from(0_u32),
        result: Ok(AdmittedRule {
            plan: ryo_operators::PreparedProgram::default(),
            bases: Box::new([ProgramBase {
                name: RelationName::from("module-identity".to_owned()),
                input: RelationInput::from(0_u32),
                node: PlanNodeId::from(0_u32),
            }]),
            hosted: Box::new([]),
            admission: Admission {
                file_cells: HostFiles::Unkeyed,
                sliced_host: HostSlicing::Unsliced,
                file_inventory: InventoryNeed::Unneeded,
                layout: LayoutUse::Proved,
            },
            coverage: vec![
                (
                    BindingSlice::Ordinary,
                    RuleCoverage {
                        emit: StepScope::CrossFile,
                        frontiers: Box::new([]),
                        reads: Box::new([]),
                        negative_file: Box::new([]),
                        negative_project: Box::new([]),
                    },
                ),
                (
                    BindingSlice::FileSlice,
                    RuleCoverage {
                        emit: StepScope::PerFile,
                        frontiers: Box::new([]),
                        reads: Box::new([]),
                        negative_file: Box::new([]),
                        negative_project: Box::new([]),
                    },
                ),
            ],
        }),
    };
    programs(
        FrozenDictionary::default(),
        TextId::from(0_u32),
        vec![plan],
        vec![entry],
    )
}

#[test]
fn build_slot_plan_binds_proved_per_file_rule_as_file_slice_with_zero_closed_rules() {
    let loaded = build_proved_sliceable_programs();
    let paths = [FilePath::from("pkg/mod.ext".to_owned())];
    assert_eq!(
        slice_candidate_ordinals(Count::from(1_usize), &loaded),
        vec![RuleOrdinal::from(0_u32)],
        "LayoutUse::Proved cross-file rule with PerFile FileSlice coverage must be a slice candidate"
    );

    let per_file_plan = build_slot_plan(
        &paths,
        Vec::new(),
        Count::from(1_usize),
        &loaded,
        &[ProjectReach::PerFile],
    );
    assert!(
        per_file_plan.closed_rules.is_empty(),
        "Proved + PerFile rule must run 100% during Scan with zero closed_rules"
    );
    assert_eq!(
        per_file_plan.scan_bindings[0].slice,
        BindingSlice::FileSlice
    );
    assert_eq!(
        per_file_plan.scan_bindings[0].layout,
        BindingLayout::Selected(Count::from(0_usize))
    );

    let whole_plan = build_slot_plan(
        &paths,
        Vec::new(),
        Count::from(1_usize),
        &loaded,
        &[ProjectReach::WholeProject],
    );
    assert_eq!(
        whole_plan.closed_rules.len(),
        1_usize,
        "WholeProject reach must safely fall back to CrossFile closed_rules"
    );
    assert_eq!(whole_plan.scan_bindings[0].slice, BindingSlice::Ordinary);
    assert_eq!(
        whole_plan.scan_bindings[0].layout,
        BindingLayout::NoneNeeded
    );
}

struct ModuleIdProjectEngine;

impl ProjectEngine for ModuleIdProjectEngine {
    fn coverage(&self, relation: Relation) -> Coverage {
        if relation == Relation::ModuleIdentity {
            Coverage::Answers
        } else {
            Coverage::Absent(AbsenceCause::NoSuchConstruct)
        }
    }
    fn file_entries(
        &self,
        _request: &ProjectRequest,
        _file: FileId,
        _bytes: &Bytes,
        _entries: &mut ProjectEntries,
    ) {
    }
    fn file_rows(
        &self,
        _request: &ProjectRequest,
        _file: FileId,
        _bytes: &Bytes,
        _observed: &ObservedEntries,
        _symbols: &mut ryo_language::Symbols,
        _rows: &mut ProjectFileRows,
    ) -> Result<Resolved, ProjectError> {
        Ok(Resolved::default())
    }
    fn manifest_names(&self) -> &'static [ManifestName] {
        &[]
    }
    fn primary_role(&self, _path: SourcePath<'_>) -> PrimaryFileRole {
        PrimaryFileRole::Source
    }
    fn project(
        &self,
        _request: &ProjectRequest,
        _symbols: &mut ryo_language::Symbols,
        _out: &mut dyn RowWriter,
    ) -> Result<Resolved, ProjectError> {
        Ok(Resolved::default())
    }
    fn project_entries(&self, _request: &ProjectRequest, _entries: &mut ProjectEntries) {}
}

struct ModuleIdLanguagePort {
    connections: Vec<LanguageConnection>,
}

impl ModuleIdLanguagePort {
    fn new() -> Self {
        let walk = NumberedWalk::new(ExtWalk, Off).expect("ext walk links");
        let conn = LanguageConnection::new(
            LanguageName::from("ext".to_owned()),
            LanguageBuild::from("ext-mod-id-1".to_owned()),
            walk,
            ModuleIdProjectEngine,
        );
        Self {
            connections: vec![conn],
        }
    }
}

impl LanguagePort for ModuleIdLanguagePort {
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
        project: &ProjectToRead<'_>,
        symbols: &mut ryo_language::Symbols,
        rows: &mut dyn RowWriter,
    ) -> Result<ProjectAnswer, LanguageError> {
        use ryo_language::{ModuleIdentityRow, SymbolTable as _};

        if project.wanted.contains(&Relation::ModuleIdentity) {
            for (idx, path) in project.files.iter().enumerate() {
                let mod_name = if path.as_ref().contains("bad") {
                    "BadMod"
                } else {
                    "good_mod"
                };
                let sym = |sym_tbl: &mut ryo_language::Symbols, text: &str| {
                    SymbolTableService.intern_derived(
                        sym_tbl,
                        ByteSlice::from(&[][..]),
                        NameText::from(text),
                    )
                };
                let row = ModuleIdentityRow {
                    file: FileId::from(u32::try_from(idx).unwrap_or(u32::MAX)),
                    path: sym(symbols, path.as_ref()),
                    module_name: sym(symbols, mod_name),
                    package_name: sym(symbols, "pkg"),
                    package_root_name: sym(symbols, "pkg"),
                };
                <dyn RowWriter as Rows<ModuleIdentityRow>>::write(rows, row);
            }
        }
        Ok(ProjectAnswer::default())
    }
    fn project_entries(&self, _project: &ProjectToRead<'_>) -> ProjectEntries {
        ProjectEntries::default()
    }
    fn reads_manifest(&self, _path: &FilePath) -> ManifestReading {
        ManifestReading::NotRead
    }
    fn unknown_reasons(&self) -> UnknownReasons {
        UnknownReasons(Vec::new())
    }
}

struct StaticFileProject {
    scope: ryo_language::ProjectSearchScope,
}

impl FileProject for StaticFileProject {
    fn entry(&self, _path: &Path) -> ryo_language::ObservedEntryState {
        ryo_language::ObservedEntryState::Missing
    }
    fn entries(&self, _paths: &[FilePath]) -> ObservedEntries {
        ObservedEntries::default()
    }
    fn search_scope(&self) -> &ryo_language::ProjectSearchScope {
        &self.scope
    }
}

struct SliceSyntaxEnv;
impl ryo_ryoql::syntax::service::SyntaxEnv for SliceSyntaxEnv {
    type Instruments = Off;
}

struct SliceLoadEnv;
impl ryo_programs::load::service::LoadEnv for SliceLoadEnv {
    type Parse = ryo_ryoql::ParseService<ryo_ryoql::SyntaxService<SliceSyntaxEnv>, Off>;
    type Lower = LowerService<FullLowerEnv>;
    type Prepare = PrepareService<KernelsService<CompareService<Off>, Off>, Off>;
    type Terms = TermsService;
    type Instruments = Off;
}

struct SliceBindEnv;
impl ryo_programs::bind::service::BindEnv for SliceBindEnv {
    type Lower = LowerService<FullLowerEnv>;
    type Prepare = PrepareService<KernelsService<CompareService<Off>, Off>, Off>;
    type Catalog = CatalogService;
    type Instruments = Off;
}

struct SliceWorker<'s> {
    scan: &'s ScanService<SliceScanEnv>,
    walk: &'s NumberedWalk<ExtWalk, Off>,
}

impl WholeFileWorker<FakeStore, LocateService<Off>, RequestHosts, FullProjectPopulation>
    for SliceWorker<'_>
{
    fn scan<O>(
        &mut self,
        file: WorkerFile<
            '_,
            '_,
            FakeStore,
            LocateService<Off>,
            RequestHosts,
            FullProjectPopulation,
            O,
        >,
    ) -> ScanResult
    where
        O: FileProject,
    {
        let mut reader = self.walk.open_typed();
        self.scan.visit_file(file, &mut reader)
    }
}

struct SliceOpeners {
    walk: Arc<NumberedWalk<ExtWalk, Off>>,
}

impl
    WholeFileOpeners<
        FakeStore,
        LocateService<Off>,
        RequestHosts,
        FullProjectPopulation,
        ScanService<SliceScanEnv>,
    > for SliceOpeners
{
    type Worker<'s> = SliceWorker<'s>;
    fn open<'s>(
        &'s self,
        _language: LanguageNumber,
        scan: &'s ScanService<SliceScanEnv>,
    ) -> Self::Worker<'s> {
        SliceWorker {
            scan,
            walk: &self.walk,
        }
    }
}

struct SliceScanEnv;
impl ScanEnv for SliceScanEnv {
    type Host = RequestHosts;
    type Project = FullProjectPopulation;
    type Stores = FakeStore;
    type Locate = LocateService<Off>;
    type Openers = SliceOpeners;
    type ScreeningPass = ScreeningPassService<FullPassEnv>;
    type Run = FullRun;
    type Bind = ryo_programs::BindService<SliceBindEnv>;
    type PrepareScreens = ScreenService<FullScreenEnv>;
    type Catalog = CatalogService;
    type Terms = TermsService;
    type Operators = OperatorCatalogService<Off>;
    type Symbols = SymbolTableService;
    type Instruments = Off;
}

struct SliceCfEnv;
impl CrossFileEnv for SliceCfEnv {
    type Language = ModuleIdLanguagePort;
    type Stores = FakeStore;
    type Host = RequestHosts;
    type Catalog = CatalogService;
    type Description = DescriptionService;
    type Operators = OperatorCatalogService<Off>;
    type Symbols = SymbolTableService;
    type Run = FullRun;
    type Locate = LocateService<Off>;
    type Spread = SerialSpread<Off>;
    type Budget = UnboundedBudget<Off>;
    type Missing = NoopMissing;
    type Instruments = Off;
}

fn load_module_id_rule(
    prepared: &[super::types::PreparedLanguage],
    spec: &AdmittedRuleSpec,
    query_text: &str,
) -> Programs {
    use crate::outbound::load::interface::LoadPort as _;
    use crate::outbound::load::types::{LoadGroup, LoadGroups, LoadPack, LoadRule};
    use ryo_plan::RuleRole;

    let linked: Vec<_> = prepared.iter().map(|item| item.linked.clone()).collect();
    let rule_text = RuleText::Written(ryo_ryoql::QueryText::from(query_text.to_owned()));
    let catalog =
        ryo_ryoql::syntax::service::query_module_catalog_try_new([]).expect("empty module catalog");
    let rule = LoadRule {
        rule: &spec.id,
        role: RuleRole::Emits,
        text: &rule_text,
        parameters: &[],
        observes: &[],
        ordinal: RuleOrdinal::from(0_u32),
        tables: &[],
    };
    let pack = LoadPack {
        modules: &catalog,
        rules: std::slice::from_ref(&rule),
    };
    let group = LoadGroup {
        packs: std::slice::from_ref(&pack),
        hosted: &[],
        languages: linked.as_slice(),
    };
    let load_svc = ryo_programs::LoadService::<SliceLoadEnv>::new(
        ryo_ryoql::ParseService::new(ryo_ryoql::SyntaxService::<SliceSyntaxEnv>::new(Off), Off),
        build_lower_service(),
        PrepareService::new(KernelsService::new(CompareService::new(Off), Off), Off),
        TermsService,
        Off,
    );
    let load_port = crate::outbound::load::factory::programs(load_svc, Off);
    load_port
        .load(LoadGroups {
            groups: std::slice::from_ref(&group),
        })
        .remove(0_usize)
        .programs
}

fn build_slice_scan_and_cross_file() -> (ScanService<SliceScanEnv>, CrossFileService<SliceCfEnv>) {
    let cross_file = CrossFileService::<SliceCfEnv>::new(CrossFileParts {
        language: ModuleIdLanguagePort::new(),
        stores: FakeStore,
        catalog: CatalogService,
        description: DescriptionService,
        operators: OperatorCatalogService::new(Off),
        symbols: SymbolTableService,
        run: RunService::new(
            KernelsService::new(CompareService::new(Off), Off),
            StopsService::new(Off),
            Off,
        ),
        locate: LocateService::new(Off),
        spread: SerialSpread::new(Off),
        budget: UnboundedBudget::new(Off),
        missing: NoopMissing,
        instruments: Off,
    });
    let scan = ScanService::<SliceScanEnv>::new(ScanParts {
        pass: ScreeningPassService::new(build_screen_service(), SymbolTableService, Off),
        run: RunService::new(
            KernelsService::new(CompareService::new(Off), Off),
            StopsService::new(Off),
            Off,
        ),
        stores: FakeStore,
        bind: ryo_programs::BindService::<SliceBindEnv>::new(
            build_lower_service(),
            PrepareService::new(KernelsService::new(CompareService::new(Off), Off), Off),
            CatalogService,
            Off,
        ),
        prepare_screens: build_screen_service(),
        locate: LocateService::new(Off),
        catalog: CatalogService,
        terms: TermsService,
        operators: OperatorCatalogService::new(Off),
        symbols: SymbolTableService,
        openers: SliceOpeners {
            walk: Arc::new(NumberedWalk::new(ExtWalk, Off).expect("ext walk links")),
        },
        instruments: Off,
    });
    (scan, cross_file)
}

fn scan_slice_files_loop<'a>(
    scan: &'a ScanService<SliceScanEnv>,
    scratch: &mut <ScanService<SliceScanEnv> as ryo_engine::ScanWorkers>::Scratch<'a>,
    handover: &mut ryo_engine::Handover<FakeStore>,
    source_paths: &[SourcePath<'_>],
    file_langs: &[ryo_engine::FileLanguage],
    project_tables: &[FullProjectPopulation],
) -> Vec<crate::domain::decode::concepts::batch_decode::types::FileOutcomes<FakeStore>> {
    use crate::domain::decode::concepts::batch_decode::types::FileOutcomes;
    use ryo_engine::{
        EnabledRule, EnabledRules, ExecutablePermission, FileAnswers, FileBytes, FileRead,
        ProjectNotes, RequestPlace, RowKeeping, ScanFile, SelectionNumber, SyntaxGate,
    };
    use ryo_language::ProjectSearchScope;

    let observe = StaticFileProject {
        scope: ProjectSearchScope::Undeclared,
    };
    let root = RootPath::from("/workspace".to_owned());
    let enabled = [EnabledRule {
        binding: BindingPlace(Count::from(0_usize)),
        syntax: SyntaxGate::AnySyntax,
        rows: RowKeeping::OnePerKey,
        request: RequestPlace::from(0_u32),
    }];
    let sources = [b"alpha".as_slice(), b"beta".as_slice()];
    let mut file_outcomes = Vec::new();
    let mut answers = FileAnswers::default();
    for (idx, (&src_bytes, &src_path)) in sources.iter().zip(source_paths.iter()).enumerate() {
        answers.clear();
        let mut file_handover = handover.file();
        let _res = scan.scan(
            ScanFile {
                file: FileId::from(u32::try_from(idx).unwrap_or(u32::MAX)),
                path: src_path,
                language: file_langs[idx],
                read: FileRead::Available {
                    bytes: FileBytes::from(src_bytes),
                    executable: ExecutablePermission::NotExecutable,
                },
                rules: EnabledRules {
                    selection: SelectionNumber::from(0_u32),
                    rules: &enabled,
                },
                naming: LanguageNaming::Detected,
                observe: &observe,
                project_tables,
                project: ProjectNotes::Unwanted,
                executable: Ok(ExecutablePermission::NotExecutable),
                root: &root,
            },
            scratch,
            &mut answers,
            &mut file_handover,
        );
        drop(file_handover);
        file_outcomes.push(FileOutcomes {
            file_index: Count::from(idx),
            outcomes: core::mem::take(&mut answers.rules),
        });
    }
    file_outcomes
}

fn scan_two_files_with_project_tables(
    scan: &ScanService<SliceScanEnv>,
    lang: &ModuleIdLanguagePort,
    prepared: &[super::types::PreparedLanguage],
    loaded_programs: &Programs,
    plan: &super::types::SlotExecutionPlan,
    population: FullProjectPopulation,
    paths: &[FilePath; 2],
) -> Vec<crate::domain::decode::concepts::batch_decode::types::FileOutcomes<FakeStore>> {
    use super::service::{build_scan_targets, build_screen_languages};
    use ryo_engine::{
        AbsentWord, FileLanguage, Handover, JobRules, ScanInputs, ScanLanguage, ScanLoad,
        ScanWorkers as _, ScreenRequirements, TransferVocabulary, WorkerState as _,
    };
    use ryo_programs::{absent_word, symbols as program_symbols};
    use ryo_table::WorkerShare;

    let reqs = ScreenRequirements::for_programs(loaded_programs);
    let loads = [ScanLoad {
        programs: loaded_programs,
        requirements: &reqs,
    }];
    let screen_langs = build_screen_languages(lang.connections(), prepared);
    let scan_langs: Vec<ScanLanguage<'_>> = lang
        .connections()
        .iter()
        .zip(prepared.iter())
        .zip(screen_langs.iter())
        .map(|((connection, prep), screen_lang)| ScanLanguage {
            connection,
            linked: &prep.linked,
            screen: screen_lang,
        })
        .collect();
    let file_langs = [
        FileLanguage::Claimed(LanguageNumber::from(0_u32)),
        FileLanguage::Claimed(LanguageNumber::from(0_u32)),
    ];
    let targets = build_scan_targets(&file_langs, &plan.all_places);
    let source_paths: Vec<SourcePath<'_>> = paths
        .iter()
        .map(|path| SourcePath::from(path.as_ref()))
        .collect();
    let shared = scan.share(ScanInputs {
        loads: &loads,
        bindings: plan.scan_bindings.as_slice(),
        languages: scan_langs.as_slice(),
        targets: targets.as_slice(),
        paths: source_paths.as_slice(),
        hosted: &plan.hosts,
    });
    let mut scratch = scan.open(
        &shared,
        WorkerShare(Count::from(1_usize)),
        JobRules(plan.all_places.as_slice()),
    );
    let vocab = [TransferVocabulary {
        language: LanguageNumber::from(0_u32),
        reasons: lang.connections()[0].walk().unknown_reasons(),
    }];
    let mut handover: Handover<FakeStore> = Handover::new(
        program_symbols(loaded_programs),
        AbsentWord::Known(absent_word(loaded_programs)),
        &vocab,
    );
    let project_tables = [population];
    let file_outcomes = scan_slice_files_loop(
        scan,
        &mut scratch,
        &mut handover,
        &source_paths,
        &file_langs,
        &project_tables,
    );
    scratch.close();
    file_outcomes
}

#[test]
fn proved_per_file_project_rule_executes_in_scan_with_zero_handover_and_exact_findings() {
    use super::service::prepare_languages;
    use crate::domain::decode::concepts::batch_decode::service::decode_slot_answers;
    use crate::domain::decode::types::{Cell, Slot};
    use ryo_engine::{CrossFile as _, ProjectAuthority, ProjectInputs, ProjectRoot};
    use ryo_language::{GivenProjectInventory, ProjectSearchScope};

    let lang = ModuleIdLanguagePort::new();
    let prepared = prepare_languages(lang.connections());
    let query_text = "let raw_ids = select file, \"module-name\" as name from \"module-identity\";\nlet ids = select file from raw_ids where name = \"BadMod\";\nlet nodes = select id, file, span from \"function\";\nlet hits = select l.id as id, l.file as file, l.span as span from nodes as l join ids as r on l.file = r.file;\nemit hits subject file key(id);";
    let spec = make_spec("bad_mod_fn", query_text);
    let loaded_programs = load_module_id_rule(&prepared, &spec, query_text);
    let candidates = slice_candidate_ordinals(Count::from(1_usize), &loaded_programs);
    assert_eq!(candidates, vec![RuleOrdinal::from(0_u32)]);

    let (scan, cross_file) = build_slice_scan_and_cross_file();
    let paths = [
        FilePath::from("pkg/bad.ext".to_owned()),
        FilePath::from("pkg/good.ext".to_owned()),
    ];
    let root = RootPath::from("/workspace".to_owned());
    let scope = ProjectSearchScope::Undeclared;
    let given_inv = GivenProjectInventory::default();
    let observe = StaticFileProject {
        scope: ProjectSearchScope::Undeclared,
    };
    let population = cross_file.project_population(
        &loaded_programs,
        candidates.as_slice(),
        ProjectInputs {
            root: &root,
            authority: ProjectAuthority::Given,
            root_check: ProjectRoot::Usable,
            inventory: &paths,
            observe: &observe,
            scope: &scope,
            given_inventory: &given_inv,
        },
    );
    assert_eq!(
        population.per_file(RuleOrdinal::from(0_u32)),
        ProjectReach::PerFile
    );
    let plan = build_slot_plan(
        &paths,
        Vec::new(),
        Count::from(1_usize),
        &loaded_programs,
        &[population.per_file(RuleOrdinal::from(0_u32))],
    );
    assert_eq!(plan.closed_rules.len(), 0_usize);
    assert_eq!(plan.scan_bindings[0].slice, BindingSlice::FileSlice);
    assert_eq!(
        plan.scan_bindings[0].layout,
        BindingLayout::Selected(Count::from(0_usize))
    );

    let file_outcomes = scan_two_files_with_project_tables(
        &scan,
        &lang,
        &prepared,
        &loaded_programs,
        &plan,
        population,
        &paths,
    );
    let decoded = decode_slot_answers(
        &paths,
        std::slice::from_ref(&spec),
        &loaded_programs,
        &file_outcomes,
        &[],
    )
    .expect("decode succeeds");
    assert_eq!(decoded.rows.len(), 1_usize);
    assert_eq!(
        decoded.rows[0].subject,
        Slot::Value(Cell::File(FilePath::from("pkg/bad.ext".to_owned())))
    );
}
