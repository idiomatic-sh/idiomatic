//! `ScanService` wiring, `WholeFileOpeners`, `HostTables`, `ProjectTables`, `RecordingSink`, and scan helpers.
use crate::fake_store::{CrossingCounter, NoCount, Store, TestTable};
use crate::subject::completeness::types::CompletenessInputs;
use crate::subject::selection::interface::SelectionServicePort as _;
use crate::subject::{
    BindingLayout, BindingPlace, CarrySource, CarryTable, CompletenessParts, CrossFileSink,
    CutFrontier, EnabledRules, ExecutablePermission, FileLanguage, FileRead, FileRefusal,
    FileTablesRequest, HostTables, InputReadFailure, ProjectFileRead, ProjectNotes, ProjectTables,
    RequestPlace, RuleAnswer, ScanBinding, ScanEnv, ScanFile, ScanParts, ScanServicePort,
    ScreenServicePort, ScreeningPassInputs, WholeFileOpeners, WitnessAvailability,
};
use crate::walk_fixture::DemoWalkFactory;
use crate::{program_builder, screen_fixture};
use core::fmt::Debug;
use instrumentation::{Instruments, Off};
use ryo_engine::HostValue;
use ryo_language::{
    Bytes, Dictionary, FileProject, LanguageNaming, LanguageNumber, ManifestText, NoteRequest,
    NumberedWalk, Relation, RootPath, SourcePath, SymbolTableService, TableFill, TypedWalkReader,
};
use ryo_operators::prefix::interface::PrefixServicePort;
use ryo_operators::worker::interface::WorkerServicePort as _;
use ryo_operators::{
    CompareService, FileBuffers, FunctionItems, HostedNumber, KernelsService,
    OperatorCatalogService, OperatorItems, RuleOrdinal, RunService, StopsService,
};
use ryo_plan::lower::types::BindingSlice;
use ryo_programs::bind::interface::BindServicePort;
use ryo_relations::cells::types::FileId;
use ryo_relations::{CatalogService, TermsService};
use ryo_symbols::intern::interface::InternServicePort;
use ryo_table::stored_read::interface::StoredReadServicePort as _;
use ryo_table::table::errors::TableError;
use ryo_table::table::interface::TableServicePort;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{Count, RowCount};
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;
use ryo_tree::trees::interface::TreesServicePort;
use std::iter::Empty;
use std::marker::PhantomData;
use std::sync::Arc;

type EngineRun<Prefix, O> =
    RunService<KernelsService<CompareService<Off>, Off, O>, StopsService<Off, Prefix>, Off>;

/// Static host-table double returning no extra caller-hosted tables.
#[derive(Clone, Copy, Default)]
pub(crate) struct DemoHost;

impl HostTables for DemoHost {
    fn shapes(&self) -> &[Shape] {
        &[]
    }
    fn columns(
        &self,
        _: HostedNumber,
    ) -> Result<impl Iterator<Item = impl ExactSizeIterator<Item = HostValue<'_>>>, FileRefusal>
    {
        Ok(std::iter::empty::<Empty<HostValue<'_>>>())
    }
}

/// Static `ProjectTables` double for file-local and split scans.
#[derive(Clone, Copy, Default)]
pub(crate) struct DemoProjectTables;

impl<K: Instruments> ProjectTables<K> for DemoProjectTables {
    fn reads_in_visit(&self) -> NoteRequest {
        NoteRequest::Unwanted
    }
    fn witness<W>(
        &self,
        _relation: Relation,
        _path: SourcePath<'_>,
        _file: FileId,
        _words: &mut Dictionary,
        _fill: &mut W,
    ) -> WitnessAvailability
    where
        W: TableFill,
    {
        WitnessAvailability::Unavailable
    }
    fn file_tables<O, W>(
        &self,
        _request: FileTablesRequest<'_, O, W>,
    ) -> Result<ProjectFileRead, FileRefusal>
    where
        O: FileProject,
        W: TableFill,
    {
        Ok(ProjectFileRead::default())
    }
}

/// Numbered walk selected by the fixture's composition root.
type DemoNumberedWalk<I, D, T> = NumberedWalk<DemoWalkFactory<I, D>, I, D, SymbolTableService, T>;

/// Open the demo walk once for each scan worker.
pub(crate) struct DemoOpeners<
    T: TreesServicePort,
    I: Instruments,
    D: InternServicePort<Instruments = I>,
> {
    walk: Arc<DemoNumberedWalk<I, D, T>>,
}

impl<T: TreesServicePort, I: Instruments, D: InternServicePort<Instruments = I>>
    DemoOpeners<T, I, D>
{
    /// Creates a `DemoOpeners` backed by `DemoWalkFactory`.
    pub(crate) fn new(kit: I, dictionaries: D, trees: T) -> Self {
        Self {
            walk: Arc::new(
                NumberedWalk::try_from((
                    DemoWalkFactory(kit.clone(), dictionaries.clone()),
                    dictionaries,
                    || SymbolTableService,
                    kit,
                    trees,
                ))
                .expect("demo walk links"),
            ),
        }
    }
}

impl<T: TreesServicePort, I: Instruments, D: InternServicePort<Instruments = I>> WholeFileOpeners
    for DemoOpeners<T, I, D>
{
    type Instruments = I;
    type Reader<'s>
        = TypedWalkReader<'s, DemoWalkFactory<I, D>, I, D, SymbolTableService, T>
    where
        Self: 's;

    fn open(&self, _: LanguageNumber) -> Self::Reader<'_> {
        self.walk.open_typed()
    }
}

/// Concrete `ScanEnv` wiring every real `ryo_engine` and kernel service.
struct DemoScanEnv<S, Prefix, I, D, O, T, A, B, C = NoCount>(
    PhantomData<(I, D, O, T, A)>,
    PhantomData<(S, Prefix, B, C)>,
);

impl<
    T: TreesServicePort,
    A: TableServicePort + 'static,
    I,
    C,
    D: InternServicePort<Instruments = I>,
    O: InternServicePort<Instruments = Off>,
    Prefix: PrefixServicePort,
    B: BindServicePort,
    S: ScreenServicePort + 'static,
> ScanEnv for DemoScanEnv<S, Prefix, I, D, O, T, A, B, C>
where
    I: Instruments + Clone + 'static,
    C: CrossingCounter + 'static,
{
    type Dictionaries = D;
    type Table = A;
    type Host = DemoHost;
    type Project = DemoProjectTables;
    type Stores = Store<C>;
    type Locate = T::Locate;
    type Openers = DemoOpeners<T, I, D>;
    type Run = EngineRun<Prefix, O>;
    type Bind = B;
    type PrepareScreens = S;
    type Catalog = CatalogService;
    type Terms = TermsService;
    type Operators = OperatorCatalogService<Off>;
    type Symbols = SymbolTableService;
    type Instruments = I;
    type Trees = T;
}

/// Builds a full real `ScanService` wired to `instruments` and `stores`.
pub(crate) fn scan_service_with<I, C>(
    instruments: I,
    stores: Store<C>,
) -> impl ScanServicePort<Instruments = I, Host = DemoHost, Project = DemoProjectTables, Store = Store<C>>
where
    I: Instruments + Clone + 'static,
    C: CrossingCounter + 'static,
{
    let table = crate::fake_store::table(instruments.clone());
    let trees = ryo_tree::factory::new(instruments.clone(), table.clone().row_lookup());
    let pass = crate::subject::factory::new(ScreeningPassInputs {
        screen: screen_fixture::screen_with(
            instruments.clone(),
            ryo_symbols::factory::new(instruments.clone()),
        ),
        symbols: SymbolTableService,
        dictionaries: ryo_symbols::factory::new(instruments.clone()),
        table: table.clone(),
        lookup: trees.lookup().clone(),
        instruments: instruments.clone(),
    })
    .screening_pass();
    let run = RunService::new(
        KernelsService::new(
            &OperatorCatalogService::new(OperatorItems::all(), Off),
            CompareService::new(FunctionItems::all(), Off),
            ryo_symbols::factory::new(Off),
            Off,
        ),
        StopsService::new(
            FunctionItems::all(),
            ryo_operators::factory::new(instruments.clone(), trees.lookup().clone()).prefix(),
            Off,
        ),
        Off,
    );
    crate::subject::factory::new(ScanParts::<DemoScanEnv<_, _, I, _, _, _, _, _, C>, _, _> {
        pass,
        completeness: CompletenessParts {
            runner: run,
            classifier: crate::subject::factory::new(CompletenessInputs {
                operators: OperatorCatalogService::new(OperatorItems::all(), Off),
                instruments: Off,
            })
            .completeness(),
        },
        stores,
        bind: program_builder::bind_with(
            instruments.clone(),
            ryo_symbols::factory::new(instruments.clone()),
            ryo_symbols::factory::new(Off),
        ),
        prepare_screens: screen_fixture::screen_with(
            instruments.clone(),
            ryo_symbols::factory::new(instruments.clone()),
        ),
        locate: trees.locate(),
        catalog: CatalogService,
        terms: TermsService,
        symbols: SymbolTableService,
        openers: DemoOpeners::new(
            instruments.clone(),
            ryo_symbols::factory::new(instruments.clone()),
            trees.clone(),
        ),
        trees,
        table,
        dictionaries: ryo_symbols::factory::new(instruments.clone()),
        instruments,
    })
    .scan()
}

/// Builds a full real `ScanService` wired to `instruments`.
pub(crate) fn scan_service<I>(
    instruments: I,
) -> impl ScanServicePort<Instruments = I, Host = DemoHost, Project = DemoProjectTables, Store = Store>
where
    I: Instruments + Clone + 'static,
{
    scan_service_with(instruments, Store::default())
}

/// Builds an ordinary `ScanBinding` for `rule` in load 0.
pub(crate) fn make_scan_binding(rule: u32) -> ScanBinding {
    ScanBinding {
        load: Count::from(0_usize),
        rule: RuleOrdinal::from(rule),
        slice: BindingSlice::Ordinary,
        hosted: Box::new([]),
        layout: BindingLayout::NoneNeeded,
        given: Box::new([]),
    }
}

/// Builds a standard claimed `ScanFile` over available bytes.
#[expect(
    clippy::too_many_arguments,
    reason = "Test helper builds a complete ScanFile without repeating boilerplate across scan tests."
)]
pub(crate) fn make_scan_file<'f, O>(
    file: FileId,
    path: SourcePath<'f>,
    language: FileLanguage,
    read: FileRead<'f>,
    rules: EnabledRules<'f>,
    observe: &'f O,
    projects: &'f [DemoProjectTables],
    project: ProjectNotes,
    executable: Result<ExecutablePermission, &'f InputReadFailure>,
    root: &'f RootPath,
) -> ScanFile<'f, DemoProjectTables, O> {
    ScanFile {
        file,
        path,
        language,
        read,
        rules,
        naming: LanguageNaming::Detected,
        observe,
        project_tables: projects,
        project,
        executable,
        root,
    }
}

/// Asserts that `answer` is `RuleAnswer::Rows` with `expected` rows.
pub(crate) fn assert_rows<S>(answer: &RuleAnswer<S>, expected: usize, label: &str)
where
    S: Tables,
    S::Packed: Debug,
{
    let RuleAnswer::Rows { rows, .. } = answer else {
        panic!("{label}: expected Rows({expected}), got {answer:?}");
    };
    assert_eq!(rows.rows(), RowCount::from(expected), "{label}");
}

/// Recording `CrossFileSink` counting carried tables, carried rows, frontiers, notes, and manifests.
#[derive(Default)]
pub(crate) struct RecordingSink {
    pub carried_blocks: usize,
    pub carried_rows: usize,
    pub frontiers: usize,
    pub notes: usize,
    pub manifests: usize,
}

impl<C, K: Instruments> CrossFileSink<Store<C>, K> for RecordingSink
where
    C: CrossingCounter + 'static,
{
    fn carry<'t>(
        &mut self,
        _source: CarrySource<'_>,
        buffers: &mut FileBuffers<Store<C>>,
        _file: FileId,
        tables: impl IntoIterator<Item = CarryTable<'t, TestTable<C>>>,
    ) -> Result<(), TableError> {
        for item in tables {
            self.carried_blocks += 1_usize;
            let reader = buffers.as_ref().read(item.table);
            self.carried_rows += usize::from(reader.rows());
        }
        Ok(())
    }
    fn frontier(
        &mut self,
        _file: FileId,
        _binding: BindingPlace,
        _request: RequestPlace,
        _part: CutFrontier<'_>,
    ) {
        self.frontiers += 1_usize;
    }
    fn notes(&mut self, _file: FileId, _language: LanguageNumber, _notes: Bytes) {
        self.notes += 1_usize;
    }
    fn manifest(&mut self, _file: FileId, _text: ManifestText) {
        self.manifests += 1_usize;
    }
}
