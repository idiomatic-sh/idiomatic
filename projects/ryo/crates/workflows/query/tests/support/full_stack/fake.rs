//! Full-stack `*.ext` test language, binder, loader, scan, and cross-file fixtures for workflow tests.
use super::{catalog, engine, plan, scan_engine, tables::Store as FakeStore};
use core::marker::PhantomData;
use instrumentation::{Instruments, Off};
use ryo_engine::cross_file::interface::CrossFileServicePort;
use ryo_engine::host_tables::interface::HostTablesServicePort;
use ryo_engine::missing::interface::MissingServicePort as MissingContribution;
use ryo_engine::project_tables::interface::ProjectTablesServicePort;
use ryo_engine::scan::interface::ScanServicePort;
use ryo_engine::whole_file_openers::interface::WholeFileOpenersServicePort as WholeFileOpeners;
use ryo_language::author::concepts::symbol_table::types::Symbols;
use ryo_language::author::types::{
    Bytes, FilePath, FixedNames, ManifestName, ObservedEntries, PrimaryFileRole, ProjectEntries,
    RootPath, SourcePath, SyntaxCompleteness, ToolMessage,
};
use ryo_language::connection::concepts::fill_dispatch::interface::FillDispatchServicePort as FillDispatch;
use ryo_language::connection::concepts::fillers::interface::{
    FileNotes, FillersServicePort as Fillers, NamedFills,
};
use ryo_language::connection::concepts::fillers::types::NoSyntaxRenderer;
use ryo_language::connection::concepts::language_port::errors::LanguageError;
use ryo_language::connection::concepts::language_port::interface::LanguagePortServicePort as LanguagePort;
use ryo_language::connection::concepts::language_port::types::{
    LanguageNumber, ManifestReading, ProjectAnswer, ProjectToRead,
};
use ryo_language::connection::concepts::manifest::types::{
    PerFileSupport, ProjectRequest, Resolved,
};
use ryo_language::connection::concepts::parsed_file_visit::interface::ParsedVisitServicePort;
use ryo_language::connection::concepts::parsed_file_visit::types::ParsedFile;
use ryo_language::connection::concepts::project_rows::types::ProjectFileRows;
use ryo_language::connection::concepts::source_words::types::SourceWords;
use ryo_language::connection::concepts::vocabulary::types::{
    FieldNames, LinkedName, LinkedNames, ParseConfigurationIdentity, SkippedDirectory,
    UnknownReasons, WalkKinds, WalkVocabulary, WordForm,
};
use ryo_language::connection::errors::{ProjectError, WalkError};
use ryo_language::connection::interface::ConnectionServicePort as _;
use ryo_language::connection::types::{
    Coverage, FileCompleteness, FileRelation, Fill, FillCompleteness, LanguageBuild,
    LanguageConnection, ProjectUse, Recognition, WalkRequest,
};
use ryo_language::project::concepts::linked::interface::LinkedServicePort as ProjectEngine;
use ryo_language::walk::concepts::numbered::interface::NumberedServicePort;
use ryo_language::walk::concepts::numbered::schema::{CheckedVocabulary, ReaderParts};
use ryo_language::walk::concepts::walk_factory::interface::WalkFactoryServicePort;
use ryo_language::walk::concepts::walk_provider::interface::{
    WalkProviderServicePort, WalkServicePort as WalkUseCase,
};
use ryo_language::walk::concepts::walk_provider::types::EmptyScratchReader;
use ryo_language::{Function, FunctionRow};
use ryo_operators::operator_catalog::types::OperatorCall;
use ryo_operators::prepare::concepts::logical_program::interface::LogicalProgramServicePort as _;
use ryo_operators::prepare::interface::PrepareServicePort;
use ryo_operators::prepare::types::{
    ColumnSet, Demand, LogicalNode, LogicalProgram, PlanInput, PlanInputList, PreparedProgram,
    StepScope,
};
use ryo_operators::run::types::TextCarriage;
use ryo_operators::steps::types::{PlanNodeId, RelationInput, StepNumber};
use ryo_plan::expansion::types::{EmitSubject, PlanEmit, PlanRelation, RelationSource, RuleEmit};
use ryo_plan::lower::interface::LowerServicePort as _;
use ryo_plan::lower::types::{
    BindingNumber, BindingSlice, LogicalInputs, Plan, PlannedRule, StepNodes, WorkerRule,
};
use ryo_plan::partition::types::{RuleCut, RuleSlice};
use ryo_programs::bind::interface::BindServicePort;
use ryo_programs::bind::types::{
    BindEntry, BindRequest, BoundEmit, BoundParts, BoundPrograms, BoundRule, FilledRead,
    InputSource, RuleReads,
};
use ryo_programs::load::interface::LoadServicePort;
use ryo_programs::load::types::{
    Admission, AdmittedRule, HostFiles, HostSlicing, InventoryNeed, LayoutUse, LoadEntry,
    LoadRequest, LoadedRules, ProgramBase, ProgramCutView, ProgramEmitView, ProgramParts, Programs,
    RuleCoverage,
};
use ryo_relations::catalog::interface::CatalogServicePort as _;
use ryo_relations::catalog::types::{
    Expansions, OptionalCapability, Provenance, Relation, RowScope,
};
use ryo_relations::cells::interface::CellsServicePort as _;
use ryo_relations::cells::types::FileId;
use ryo_relations::description::interface::DescriptionServicePort as _;
use ryo_relations::description::types::{KindVocabularies, LanguageName, RelationName};
use ryo_relations::row_writer::types::{Missing, ReportText};
use ryo_relations::rows::interface::RowsServicePort as Rows;
use ryo_relations::terms::types::{AbsenceCause, Symbol, UnknownName};
use ryo_ryoql::parse::types::RuleText;
use ryo_symbols::intern::interface::InternServicePort as Dictionaries;
use ryo_symbols::intern::types::Dictionary;
use ryo_symbols::lookup::types::{FrozenDictionary, TextBytes};
use ryo_table::table::schema::{ColumnNumber, Shape};
use ryo_table::table::types::{ColumnName, Count, NameText, Offset, ShapeColumn};
use ryo_table::table_fill::interface::TableFillServicePort as TableFill;
use ryo_tree::tree_read::interface::TreeReadServicePort as TreeRead;
use ryo_tree::tree_read::types::{Element, FieldCode, FileColumns, KindBits};
use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;

/// Root node kind ID for [`ExtWalk`].
const FULL_KIND_ROOT: u16 = 1_u16;
/// Function token kind ID for [`ExtWalk`].
const FULL_KIND_FUNC: u16 = 2_u16;
/// Function name field code for [`ExtWalk`].
const FULL_FIELD_NAME: u16 = 1_u16;

/// Builds a catalog table [`Shape`] for `relation`.
fn catalog_shape(relation: Relation) -> Shape {
    let cat = catalog::catalog(Off);
    let cols: Vec<ShapeColumn> = cat
        .columns(relation)
        .iter()
        .map(|&column| ShapeColumn {
            name: ColumnName::from(<&str>::from(cat.column_name(column)).to_owned()),
            kind: cat.kind(column),
        })
        .collect();
    Shape::from(cols)
}

/// Minimal test language recognizing `*.ext` files and declining unclaimed files.
#[derive(Clone)]
pub(crate) struct ExtWalk<D> {
    /// Function relation filler.
    function: ExtFunctionItem<Off, D>,
}

/// Builds a new extension walk for each reader.
pub(crate) struct ExtWalkFactory<D>(D);

impl<D: Dictionaries<Instruments = Off>> WalkFactoryServicePort for ExtWalkFactory<D> {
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

/// Per-file state lent during `ExtWalk` relation fills.
pub(crate) struct ExtFileState<'f> {
    /// Finished syntax tree columns for the file.
    tree: &'f FileColumns,
    /// Call-local file identifier.
    file: FileId,
    /// Raw file bytes.
    source: &'f [u8],
}

/// Relation filler emitting `function` rows for whitespace-separated tokens in `*.ext` files.
#[derive(Clone)]
struct ExtFunctionItem<I, D> {
    /// Symbol dictionary service.
    dictionaries: D,
    /// Measuring kit.
    instruments: I,
}

ryo_language::fills! {
    ExtFunctionItem<I, D: Dictionaries> => Function, file<'f>(ExtFileState<'f>) |file, words, rows, _kit, worker| {
        for &at in &file.tree[KindBits::from(FULL_KIND_FUNC)] {
            let span = Element::from((file.tree, at)).span;
            let start = usize::try_from(u32::from(span.start)).unwrap_or(0_usize);
            let end = usize::try_from(u32::from(span.end)).unwrap_or(start);
            let text = file.source.get(start..end).unwrap_or(&[]);
            if text == b"..." {
                rows.partial(ReportText::from("incomplete function list"), Missing::Any);
                continue;
            }
            let sym = Symbol::from(u32::from(worker.dictionaries.intern(words, TextBytes::from(text))));
            rows.write(FunctionRow {
                id: ryo_relations::cells::factory::new(Off).node_id(file.file, at),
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

impl<D: Dictionaries<Instruments = Off>> Fillers for ExtWalk<D> {
    type Instruments = Off;
    fn instruments(&self) -> &Self::Instruments {
        &Off
    }
    type File<'f> = ExtFileState<'f>;
    type Renderer = NoSyntaxRenderer;
    ryo_relations::each_relation!(all_but_function);

    fn function(
        &self,
        file: &mut Self::File<'_>,
        words: &mut Dictionary,
        demand: &Demand,
        rows: &mut impl Rows<FunctionRow>,
    ) -> Fill {
        FillDispatch::filled(
            &mut ryo_language::fills!(@bind &self.function, rows),
            file,
            words,
            demand,
        )
    }

    fn completeness(&self, file: &Self::File<'_>) -> FileCompleteness {
        FileCompleteness {
            syntax: if file.source.ends_with(b"(") {
                SyntaxCompleteness::Incomplete
            } else {
                SyntaxCompleteness::Complete
            },
            lexical: SyntaxCompleteness::Complete,
        }
    }

    fn coverage(&self, relation: Relation) -> Coverage {
        if relation == Relation::Function
            || catalog::description(Off).provenance_of(relation) == Provenance::Engine
        {
            Coverage::Answers
        } else if catalog::catalog(Off).scope_of(relation) == RowScope::Project {
            Coverage::Elsewhere
        } else {
            Coverage::Absent(AbsenceCause::NoSuchConstruct)
        }
    }

    fn fills_are_complete(&self, _file: &Self::File<'_>) -> FillCompleteness {
        FillCompleteness::Complete
    }

    fn named<Sink>(&self) -> NamedFills<Self, Sink>
    where
        Sink: TableFill + ?Sized,
    {
        NamedFills::Unsupported
    }

    fn notes(&self) -> FileNotes<Self> {
        FileNotes::Absent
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
            grammar: Vec::new(),
            roots: Vec::new(),
            node_kinds: 0_usize.into(),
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

impl<D: Dictionaries<Instruments = Off>> WalkProviderServicePort for ExtWalk<D> {
    type Scratch = EmptyScratchReader;
    fn parser_scratch(&self) -> Self::Scratch {
        EmptyScratchReader
    }
    type UseCase<'a, Tree: TreeRead, V: ParsedVisitServicePort<Self> + 'a> =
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

    fn classify_source_words(&self, texts: &[NameText<'_>], out: &mut [WordForm]) {
        for (_, slot) in texts.iter().zip(out) {
            *slot = WordForm::NotIdentifier;
        }
    }

    fn unknown_reasons(&self) -> &'static [UnknownName] {
        &[]
    }

    fn uses_project(&self) -> ProjectUse {
        ProjectUse::Ignores
    }
}

impl<D: Dictionaries<Instruments = Off>, Tree: TreeRead, V: ParsedVisitServicePort<ExtWalk<D>>>
    WalkUseCase for WalkUseCaseImpl<(&ExtWalk<D>, &mut Tree, &mut EmptyScratchReader, &mut V)>
{
    fn walk(&mut self, request: WalkRequest<'_>) -> Result<(), WalkError> {
        let (_, tree, _, visit) = &mut self.0;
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
        visit.visit(ParsedFile {
            tree: finished,
            request,
            model: &mut state,
        });
        Ok(())
    }
}

/// No-op project engine paired with [`ExtWalk`].
pub(crate) struct NoopProjectEngine;

impl ProjectEngine for NoopProjectEngine {
    fn coverage(&self, _relation: Relation) -> Coverage {
        Coverage::Absent(AbsenceCause::NoSuchConstruct)
    }

    fn per_file_support(&self) -> PerFileSupport {
        PerFileSupport::Unsupported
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
        _symbols: &mut Symbols,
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
        _symbols: &mut Symbols,
        _out: &mut ProjectFileRows,
    ) -> Result<Resolved, ProjectError> {
        Ok(Resolved::default())
    }

    fn project_entries(&self, _request: &ProjectRequest<'_>, _entries: &mut ProjectEntries) {}
}

/// Constructs a numbered walk service for [`ExtWalk`].
fn ext_numbered() -> impl NumberedServicePort {
    let dictionaries = catalog::dictionaries(Off);
    let trees = catalog::trees(Off);
    let cells = ryo_relations::cells::factory::new(Off);
    let table = catalog::symbol_table(Off);
    let tokens = ryo_language::author::concepts::token_words::factory::new(table, Off);
    let writers = ryo_language::connection::concepts::filler_writer::factory::new(cells, Off);
    let visits = ryo_language::connection::concepts::parsed_file_visit::factory::new(
        ryo_language::connection::concepts::facts::factory::new(writers, Off),
        Off,
    );
    let checked = CheckedVocabulary::try_from((
        ExtWalkFactory(dictionaries.clone()),
        ryo_language::author::factory::new(dictionaries, Off),
        &Off,
    ))
    .expect("ext walk links");
    ryo_language::walk::concepts::numbered::factory::new(
        checked,
        ReaderParts {
            tokens,
            trees,
            visits,
        },
        Off,
        catalog::catalog(Off),
        catalog::description(Off),
    )
}

/// Language port exposing the `*.ext` test language.
pub(crate) struct ExtLanguagePort<W, I = Off> {
    /// Linked connection slice.
    connections: Vec<LanguageConnection<W, NoopProjectEngine>>,
    /// Instrument type marker.
    instruments: PhantomData<fn() -> I>,
}

/// Constructs an [`ExtLanguagePort`] backed by [`ExtWalk`] with [`Off`] instruments.
pub(crate) fn ext_language_port() -> ExtLanguagePort<impl NumberedServicePort, Off> {
    ext_language_port_with(Off)
}

/// Constructs an [`ExtLanguagePort`] backed by [`ExtWalk`] with caller-selected instruments.
pub(crate) fn ext_language_port_with<I>(kit: I) -> ExtLanguagePort<impl NumberedServicePort, I>
where
    I: Instruments,
{
    let walk = ext_numbered();
    let conn = ryo_language::connection::factory::new(walk, NoopProjectEngine, kit).connect(
        LanguageName::from("ext".to_owned()),
        LanguageBuild::from("ext-test-1".to_owned()),
    );
    ExtLanguagePort {
        connections: vec![conn],
        instruments: PhantomData,
    }
}

impl<W: NumberedServicePort, I: Instruments> LanguagePort for ExtLanguagePort<W, I> {
    type Walk = W;
    type Project = NoopProjectEngine;
    type Instruments = I;

    fn connections(&self) -> &[LanguageConnection<Self::Walk, Self::Project>] {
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
        _symbols: &mut Symbols,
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

/// No-op missing-contribution formatter for full-stack tests.
#[derive(Clone, Copy, Default)]
pub(crate) struct NoopMissing;

impl MissingContribution for NoopMissing {
    fn missing_contribution(&self, _root: &RootPath, path: &FilePath) -> ToolMessage {
        ToolMessage::from(format!("missing: {}", path.as_ref()))
    }
}

/// Binder constructing minimal local `function` and project `filesystem.file` bound plans.
pub(crate) struct FullBind<P>(P);

impl<P: PrepareServicePort + Send + Sync> BindServicePort for FullBind<P> {
    fn bind(
        &self,
        programs: &Programs,
        request: BindRequest<'_>,
        words: &mut Dictionary,
    ) -> BoundPrograms {
        let logical_builder = ryo_operators::prepare::concepts::logical_program::factory::new(Off);
        let mut entries = Vec::with_capacity(request.bindings.len());
        let mut logical = LogicalProgram::default();
        let mut steps = BTreeMap::new();
        let mut has_local = false;
        let rel_in = RelationInput::from(1_u32);
        let base_call = OperatorCall::Base(rel_in);
        let base_inputs = [PlanInput::Relation(rel_in)];
        let inputs = vec![InputSource::Absent, InputSource::Filled(Relation::Function)];
        for worker in request.bindings {
            let cut = ProgramCutView::from((programs, worker.rule))
                .0
                .expect("admitted cut")
                .clone();
            let emit = ProgramEmitView::from((programs, worker.rule))
                .0
                .expect("admitted emit");
            let is_project = matches!(cut, RuleCut::ProjectOnly);
            let (node, filled): (PlanNodeId, Box<[FilledRead]>) = if is_project {
                (PlanNodeId::from(0_u32), Box::new([]))
            } else {
                if !has_local {
                    logical_builder.input(
                        &mut logical,
                        PlanInput::Relation(rel_in),
                        catalog_shape(Relation::Function),
                    );
                    has_local = true;
                }
                let node_id = logical_builder.node(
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
            PreparedProgram::default()
        };
        BoundPrograms::from(BoundParts {
            plan: prepared,
            nodes: StepNodes::from(steps),
            inputs,
            bindings: entries,
        })
    }
}

/// Whole-file opener adapter returning typed `*.ext` readers.
pub(crate) struct FullOpeners<W> {
    /// Underlying numbered walk service.
    walk: W,
}

impl<W: NumberedServicePort> WholeFileOpeners for FullOpeners<W> {
    type Instruments = Off;
    type Reader<'s>
        = W::Typed<'s>
    where
        W: 's;

    fn open(&self, _: LanguageNumber) -> Self::Reader<'_> {
        self.walk.open_typed()
    }
}

/// Constructs a production-compatible `WholeFileOpenersServicePort` for `*.ext` full-stack tests.
pub(crate) fn full_openers() -> impl WholeFileOpeners<Instruments = Off> + Send + Sync {
    FullOpeners {
        walk: ext_numbered(),
    }
}

/// Assembles a production scan service wired to `*.ext` for any host-tables implementation `H`.
pub(crate) fn build_scan_service<P, H>()
-> impl ScanServicePort<Instruments = Off, Store = FakeStore, Host = H, Project = P>
where
    P: ProjectTablesServicePort<Off> + 'static,
    H: HostTablesServicePort + 'static,
{
    let binder = FullBind(plan::prepare(catalog::dictionaries(Off), Off));
    scan_engine::scan_with_bind(
        FakeStore,
        FullOpeners {
            walk: ext_numbered(),
        },
        binder,
        Off,
    )
}

/// Assembles a production cross-file service wired to `*.ext`.
pub(crate) fn build_cross_file_service()
-> impl CrossFileServicePort<Instruments = Off, Stores = FakeStore, Store = FakeStore> {
    engine::cross_file(
        Arc::new(FakeStore),
        Arc::new(ext_language_port()),
        NoopMissing,
        engine::budget(Off),
        engine::serial_spread(Off),
        Off,
    )
}

/// Admits all planned rules into [`LoadEntry`] values.
fn admit_full_planned_rules(plan_obj: &Plan, dict: &mut Dictionary) -> Vec<LoadEntry> {
    let lower = plan::lower(Off);
    let prepare = plan::prepare(catalog::dictionaries(Off), Off);
    let mut entries = Vec::with_capacity(plan_obj.rules.len());
    for planned in &plan_obj.rules {
        let is_project = matches!(planned.cut, RuleCut::ProjectOnly);
        let worker = [WorkerRule {
            rule: planned.rule,
            binding: BindingNumber(Count::from(0_usize)),
            slice: BindingSlice::Ordinary,
            given: Vec::new(),
        }];
        let graph = lower.logical(plan_obj, &worker);
        let inputs = LogicalInputs::from(&graph);
        let logical = lower.program(&inputs);
        let prepared = prepare
            .prepare(&logical, &[], dict)
            .expect("prepare rule ok");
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

/// Loader producing admitted `function` or `filesystem.file` rules without full RyoQL parsing.
#[derive(Clone, Copy, Default)]
pub(crate) struct FullProgramsLoad;

impl LoadServicePort for FullProgramsLoad {
    fn load(&self, request: LoadRequest<'_>) -> LoadedRules {
        let dict_service = catalog::dictionaries(Off);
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
        let plan_obj = Plan {
            indices: planned_rules
                .iter()
                .enumerate()
                .map(|(ix, item)| (item.rule, Count::from(ix)))
                .collect(),
            relations,
            rules: planned_rules,
            unplanned: Vec::new(),
        };
        let entries = admit_full_planned_rules(&plan_obj, &mut dict);
        let frozen = dict_service.freeze(dict);
        LoadedRules {
            programs: Programs::from(ProgramParts {
                symbols: frozen,
                absent,
                catalogs: vec![plan_obj],
                rules: entries,
            }),
            refused: Vec::new(),
        }
    }
}
